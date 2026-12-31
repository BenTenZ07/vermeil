//! End-to-end proof that what leaves the engine is what was in the file.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use vermeil_audio::output::capture::{Capture, Captured};
use vermeil_audio::output::Sample;
use vermeil_audio::source::{verify_file, Source};
use vermeil_audio::{Event, OutputConfig, Player, Repeat, Verdict};

fn fixture(n: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(n)
}

fn decode(p: &Path) -> (Vec<i32>, vermeil_audio::SourceInfo) {
    let mut s = Source::open(p).unwrap();
    let (mut all, mut b) = (vec![], vec![]);
    while s.next(&mut b).unwrap() {
        all.extend_from_slice(&b);
    }
    (all, s.info.clone())
}

/// Reads PCM straight out of a WAV file, without any decoder of ours.
fn wav_pcm(p: &Path) -> Vec<u8> {
    let d = std::fs::read(p).unwrap();
    let mut at = 12;
    loop {
        let len = u32::from_le_bytes(d[at + 4..at + 8].try_into().unwrap()) as usize;
        if &d[at..at + 4] == b"data" {
            return d[at + 8..at + 8 + len].to_vec();
        }
        at += 8 + len + (len & 1);
    }
}

fn pcm_to_i32(b: &[u8], bytes: usize) -> Vec<i32> {
    b.chunks_exact(bytes)
        .map(|c| match bytes {
            2 => i32::from_le_bytes([0, 0, c[0], c[1]]),
            _ => i32::from_le_bytes([0, c[0], c[1], c[2]]),
        })
        .collect()
}

struct Rig {
    player: Player,
    streams: Arc<Mutex<Vec<Captured>>>,
    events: Arc<Mutex<Vec<Event>>>,
}

fn rig(files: Vec<PathBuf>, realtime: bool, max_bits: Option<u32>) -> Rig {
    let cap = Capture { realtime, max_bits, ..Default::default() };
    let streams = cap.streams.clone();
    let events = Arc::new(Mutex::new(vec![]));
    let ev = events.clone();
    let player = Player::new(
        Box::new(cap),
        OutputConfig::default(),
        Box::new(move |id| files.get(id as usize).cloned()),
        Box::new(move |e| ev.lock().push(e)),
    );
    Rig { player, streams, events }
}

impl Rig {
    fn wait(&self, what: &str, f: impl Fn(&Self) -> bool) {
        let t = Instant::now();
        while !f(self) {
            assert!(t.elapsed() < Duration::from_secs(20), "timed out waiting for {what}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    fn play_all(&self, n: i64) {
        self.player.play_with(|q| q.set_context("t".into(), (0..n).collect(), Some(0)));
        self.wait("start", |r| r.player.state().playing);
        self.wait("end", |r| !r.player.state().playing);
    }
}

#[test]
fn lossless_formats_decode_exactly() {
    let r16 = pcm_to_i32(&wav_pcm(&fixture("ref16.wav")), 2);
    let r24 = pcm_to_i32(&wav_pcm(&fixture("ref24.wav")), 3);
    for (f, want, codec, bits, rate) in [
        ("ref16.wav", &r16, "PCM", 16, 44100),
        ("a16.flac", &r16, "FLAC", 16, 44100),
        ("a16.aiff", &r16, "PCM", 16, 44100),
        ("a16.m4a", &r16, "ALAC", 16, 44100),
        ("ref24.wav", &r24, "PCM", 24, 96000),
        ("a24.flac", &r24, "FLAC", 24, 96000),
        ("a24.aiff", &r24, "PCM", 24, 96000),
        ("a24.m4a", &r24, "ALAC", 24, 96000),
    ] {
        let (got, info) = decode(&fixture(f));
        assert_eq!(info.codec, codec, "{f}");
        assert_eq!((info.bits, info.sample_rate, info.channels), (Some(bits), rate, 2), "{f}");
        assert!(info.lossless);
        assert_eq!(got.len(), want.len(), "{f} length");
        assert!(got == *want, "{f} samples differ");
        assert_eq!(info.frames, Some(want.len() as u64 / 2), "{f} frames");
    }
}

#[test]
fn lossy_formats_decode() {
    for (f, codec, rate) in [
        ("t.mp3", "MP3", 44100),
        ("t_aac.m4a", "AAC", 44100),
        ("t.aac", "AAC", 44100),
        ("t.ogg", "Vorbis", 44100),
        ("t.opus", "Opus", 48000),
    ] {
        let (got, info) = decode(&fixture(f));
        assert_eq!((info.codec.as_str(), info.sample_rate), (codec, rate), "{f}");
        assert!(!info.lossless && info.bits.is_none(), "{f}");
        let secs = got.len() as f64 / 2.0 / rate as f64;
        assert!((secs - 1.5).abs() < 0.08, "{f}: {secs}s");
        assert!(got.iter().any(|s| s.unsigned_abs() > 1 << 26), "{f} is silent");
    }
}

#[test]
fn checksums_verify_and_catch_damage() {
    assert_eq!(verify_file(&fixture("a24.flac")).unwrap().checksum_ok, Some(true));
    let mut d = std::fs::read(fixture("a16.flac")).unwrap();
    let n = d.len();
    d[n / 2] ^= 0x55;
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("bad.flac");
    std::fs::write(&p, d).unwrap();
    let r = verify_file(&p).unwrap();
    assert!(r.checksum_ok != Some(true) || r.decode_errors > 0);
}

#[test]
fn seeking_is_sample_accurate() {
    for f in ["a16.flac", "a24.flac", "ref24.wav", "a16.m4a", "a24.aiff"] {
        let (all, info) = decode(&fixture(f));
        let mut s = Source::open(&fixture(f)).unwrap();
        for frame in [1u64, 12345, 777, 40001, 0, 30000] {
            assert_eq!(s.seek(frame).unwrap(), frame, "{f}");
            let mut b = vec![];
            assert!(s.next(&mut b).unwrap());
            let at = frame as usize * info.channels as usize;
            assert!(b[..] == all[at..at + b.len()], "{f} @ {frame}");
        }
    }
}

#[test]
fn playback_is_bit_exact_and_gapless() {
    let r = rig(vec![fixture("a24.flac"), fixture("a24.m4a"), fixture("ref24.wav")], false, None);
    r.play_all(3);
    let s = r.streams.lock();
    assert_eq!(s.len(), 1, "same-format tracks must share one stream");
    let pcm = wav_pcm(&fixture("ref24.wav"));
    assert_eq!(s[0].sample, Sample::I24);
    assert_eq!(s[0].bytes.len(), pcm.len() * 3);
    assert!(s[0].bytes == [&pcm[..], &pcm, &pcm].concat(), "joined tracks differ from source");
    let heard: Vec<_> = r
        .events
        .lock()
        .iter()
        .filter_map(|e| match e {
            Event::Heard { track_id, seconds, .. } => Some((*track_id, (seconds * 100.0).round())),
            _ => None,
        })
        .collect();
    assert_eq!(heard, [(0, 100.0), (1, 100.0), (2, 100.0)]);
}

#[test]
fn format_changes_reopen_at_the_native_rate() {
    let r = rig(vec![fixture("a16.flac"), fixture("a24.flac")], false, None);
    r.play_all(2);
    let s = r.streams.lock();
    let got: Vec<_> = s.iter().map(|x| (x.rate, x.sample)).collect();
    assert_eq!(got, [(44100, Sample::I16), (96000, Sample::I24)]);
    assert!(s[0].bytes == wav_pcm(&fixture("ref16.wav")));
    assert!(s[1].bytes == wav_pcm(&fixture("ref24.wav")));
}

#[test]
fn verdict_is_honest() {
    let verdict = |file: &str, gain: f32, max: Option<u32>| {
        let r = rig(vec![fixture(file)], true, max);
        r.player.set_gain(gain);
        r.player.play_with(|q| q.set_context("t".into(), vec![0], Some(0)));
        r.wait("path", |r| r.player.state().path.is_some());
        let p = r.player.state().path.unwrap();
        (p.verdict, p.reasons.len())
    };
    assert_eq!(verdict("a24.flac", 1.0, None), (Verdict::BitPerfect, 0));
    assert_eq!(verdict("a24.flac", 0.5, None), (Verdict::Altered, 1));
    assert_eq!(verdict("a24.flac", 1.0, Some(16)), (Verdict::Altered, 1));
    assert_eq!(verdict("a16.flac", 1.0, Some(16)), (Verdict::BitPerfect, 0));
    assert_eq!(verdict("f32.wav", 1.0, None), (Verdict::Altered, 1));
    assert_eq!(verdict("t.mp3", 1.0, None), (Verdict::LossyDirect, 0));
}

#[test]
fn transport_controls() {
    let r = rig(vec![fixture("a16.flac"), fixture("a24.flac")], true, None);
    r.player.play_with(|q| q.set_context("t".into(), vec![0, 1], Some(0)));
    r.wait("start", |r| r.player.state().playing);
    r.player.pause();
    r.wait("pause", |r| !r.player.state().playing);
    r.player.seek(1.0);
    r.wait("seek", |r| (r.player.state().position - 1.0).abs() < 0.02);
    r.player.resume();
    r.wait("moving", |r| r.player.state().position > 1.1);
    r.player.next();
    r.wait("next", |r| r.player.state().track_id == Some(1));
    r.player.previous();
    r.wait("previous", |r| r.player.state().track_id == Some(0));
    r.player.edit_queue(|q| q.repeat = Repeat::One);
    std::thread::sleep(Duration::from_millis(2200));
    assert_eq!(r.player.state().track_id, Some(0));
    assert!(r.player.state().playing);
}

#[test]
fn editing_the_queue_after_read_ahead_still_plays_the_right_track() {
    // Both files fit in the read-ahead, so track 1 is decoded at once.
    let r = rig(vec![fixture("a24.flac"), fixture("a24.m4a"), fixture("a24.aiff")], true, None);
    r.player.play_with(|q| q.set_context("t".into(), vec![0, 1], Some(0)));
    std::thread::sleep(Duration::from_millis(400));
    r.player.edit_queue(|q| q.play_next(&[2]));
    r.wait("inserted track", |r| r.player.state().track_id == Some(2));
    r.wait("end", |r| !r.player.state().playing);
    let s = r.streams.lock();
    let pcm = wav_pcm(&fixture("ref24.wav"));
    // The re-decode happens at the exact audible frame, so nothing is lost.
    assert_eq!(s[0].bytes.len(), pcm.len() * 3);
    assert!(s[0].bytes == [&pcm[..], &pcm, &pcm].concat());
}

#[test]
fn broken_files_are_skipped() {
    let dir = tempfile::tempdir().unwrap();
    let bad = dir.path().join("x.flac");
    std::fs::write(&bad, b"not audio at all").unwrap();
    let r = rig(vec![bad, PathBuf::from("Z:/gone.flac"), fixture("a16.flac")], true, None);
    r.player.play_with(|q| q.set_context("t".into(), vec![0, 1, 2], Some(0)));
    r.wait("good track", |r| r.player.state().track_id == Some(2) && r.player.state().playing);
    let errs = r.events.lock().iter().filter(|e| matches!(e, Event::Error { .. })).count();
    assert_eq!(errs, 2);
}

//! File decoding. Produces interleaved, left-aligned `i32` samples.

use std::fs::File;
use std::path::Path;
use std::sync::OnceLock;

use anyhow::{anyhow, bail, Context, Result};
use symphonia::core::codecs::audio::well_known::*;
use symphonia::core::codecs::audio::{
    AudioCodecId, AudioCodecParameters, AudioDecoder, AudioDecoderOptions,
};
use symphonia::core::codecs::registry::CodecRegistry;
use symphonia::core::codecs::CodecParameters;
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::io::{MediaSourceStream, MediaSourceStreamOptions};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::units::{TimeBase, Timestamp};

use crate::types::SourceInfo;

fn codecs() -> &'static CodecRegistry {
    static REG: OnceLock<CodecRegistry> = OnceLock::new();
    REG.get_or_init(|| {
        let mut r = CodecRegistry::new();
        symphonia::default::register_enabled_codecs(&mut r);
        r.register_audio_decoder::<symphonia_adapter_libopus::OpusDecoder>();
        r
    })
}

fn describe(id: AudioCodecId) -> (&'static str, bool, bool) {
    // (name, lossless, floating point)
    match id {
        CODEC_ID_FLAC => ("FLAC", true, false),
        CODEC_ID_ALAC => ("ALAC", true, false),
        CODEC_ID_MP3 => ("MP3", false, false),
        CODEC_ID_MP2 => ("MP2", false, false),
        CODEC_ID_MP1 => ("MP1", false, false),
        CODEC_ID_AAC => ("AAC", false, false),
        CODEC_ID_VORBIS => ("Vorbis", false, false),
        CODEC_ID_OPUS => ("Opus", false, false),
        CODEC_ID_PCM_F32LE | CODEC_ID_PCM_F32BE | CODEC_ID_PCM_F64LE | CODEC_ID_PCM_F64BE => {
            ("PCM float", true, true)
        }
        CODEC_ID_PCM_ALAW => ("A-law", false, false),
        CODEC_ID_PCM_MULAW => ("mu-law", false, false),
        CODEC_ID_PCM_S32LE | CODEC_ID_PCM_S32BE | CODEC_ID_PCM_S24LE | CODEC_ID_PCM_S24BE
        | CODEC_ID_PCM_S16LE | CODEC_ID_PCM_S16BE | CODEC_ID_PCM_S8 | CODEC_ID_PCM_U8 => {
            ("PCM", true, false)
        }
        _ => ("Other", false, false),
    }
}

fn bit_depth(p: &AudioCodecParameters) -> Option<u32> {
    if p.codec == CODEC_ID_ALAC {
        // Byte 5 of the ALACSpecificConfig cookie is the source bit depth.
        if let Some(b) = p.extra_data.as_ref().and_then(|d| d.get(5)) {
            if matches!(b, 16 | 20 | 24 | 32) {
                return Some(*b as u32);
            }
        }
    }
    p.bits_per_sample.or(p.bits_per_coded_sample)
}

pub struct Source {
    reader: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track_id: u32,
    time_base: TimeBase,
    start_ts: i64,
    pub info: SourceInfo,
    /// Frames still to be dropped after a seek landed early.
    skip: u64,
    first: Option<Vec<i32>>,
    scratch: Vec<i32>,
    decode_errors: u32,
}

impl Source {
    pub fn open(path: &Path) -> Result<Self> {
        Self::open_with(path, false)
    }

    fn open_with(path: &Path, verify: bool) -> Result<Self> {
        let file = File::open(path).with_context(|| format!("Can't open {}", path.display()))?;
        // A generous read-ahead keeps large files and network drives smooth.
        let mss = MediaSourceStream::new(
            Box::new(file),
            MediaSourceStreamOptions { buffer_len: 1 << 20 },
        );
        let mut hint = Hint::new();
        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            hint.with_extension(ext);
        }
        let reader = symphonia::default::get_probe()
            .probe(&hint, mss, FormatOptions::default(), MetadataOptions::default())
            .map_err(|e| anyhow!("Unrecognised audio file: {e}"))?;
        let track = reader
            .default_track(TrackType::Audio)
            .ok_or_else(|| anyhow!("The file has no playable audio track"))?;
        let Some(CodecParameters::Audio(params)) = track.codec_params.clone() else {
            bail!("The file has no playable audio track");
        };
        let opts = AudioDecoderOptions::default().gapless(true).verify(verify);
        let decoder = codecs()
            .make_audio_decoder(&params, &opts)
            .map_err(|e| anyhow!("No decoder for this file: {e}"))?;

        let (codec, lossless, float) = describe(params.codec);
        let rate = params.sample_rate.unwrap_or(0);
        let tb = track
            .time_base
            .or_else(|| TimeBase::try_from_recip(rate))
            .unwrap_or_else(|| TimeBase::try_from_recip(44_100).unwrap());
        let frames = track.num_frames.or_else(|| {
            let d = track.duration?;
            Some((tb.calc_duration(d)?.as_secs_f64() * rate as f64).round() as u64)
        });
        let mut src = Self {
            track_id: track.id,
            time_base: tb,
            start_ts: track.start_ts.get().max(0),
            info: SourceInfo {
                codec: codec.into(),
                container: reader.format_info().short_name.to_uppercase(),
                lossless,
                float,
                sample_rate: rate,
                bits: if lossless { bit_depth(&params) } else { None },
                channels: params.channels.as_ref().map_or(0, |c| c.count() as u32),
                frames,
            },
            reader,
            decoder,
            skip: 0,
            first: None,
            scratch: Vec::new(),
            decode_errors: 0,
        };
        // Some containers only reveal rate and layout once a packet decodes
        // (HE-AAC doubles its rate), so trust the first decoded buffer.
        let mut buf = Vec::new();
        if !src.next(&mut buf)? {
            bail!("The file contains no audio");
        }
        src.first = Some(buf);
        Ok(src)
    }

    /// Decodes the next block into `out` (replacing it). `false` at the end.
    pub fn next(&mut self, out: &mut Vec<i32>) -> Result<bool> {
        out.clear();
        if let Some(f) = self.first.take() {
            *out = f;
            return Ok(true);
        }
        loop {
            let packet = match self.reader.next_packet() {
                Ok(Some(p)) => p,
                Ok(None) => return Ok(false),
                Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                    return Ok(false)
                }
                Err(SymError::ResetRequired) => {
                    self.decoder.reset();
                    continue;
                }
                Err(e) => return Err(anyhow!("Read error: {e}")),
            };
            if packet.track_id != self.track_id {
                continue;
            }
            match self.decoder.decode(&packet) {
                Ok(buf) => {
                    let ch = buf.spec().channels().count();
                    let rate = buf.spec().rate();
                    if buf.frames() == 0 || ch == 0 {
                        continue;
                    }
                    buf.copy_to_vec_interleaved(&mut self.scratch);
                    if self.info.sample_rate != rate {
                        let old = self.info.sample_rate.max(1) as f64;
                        self.info.frames =
                            self.info.frames.map(|f| (f as f64 * rate as f64 / old) as u64);
                        self.info.sample_rate = rate;
                    }
                    self.info.channels = ch as u32;
                    let frames = (self.scratch.len() / ch) as u64;
                    let drop = self.skip.min(frames);
                    self.skip -= drop;
                    if drop == frames {
                        continue;
                    }
                    out.extend_from_slice(&self.scratch[drop as usize * ch..]);
                    return Ok(true);
                }
                // One bad frame shouldn't end the track; a wall of them should.
                Err(SymError::DecodeError(e)) => {
                    self.decode_errors += 1;
                    log::warn!("decode error: {e}");
                    if self.decode_errors > 200 {
                        bail!("The file is too damaged to play");
                    }
                }
                Err(e) => return Err(anyhow!("Decode error: {e}")),
            }
        }
    }

    pub fn decode_errors(&self) -> u32 {
        self.decode_errors
    }

    /// Sample-accurate seek. Returns the frame playback will continue from.
    pub fn seek(&mut self, frame: u64) -> Result<u64> {
        self.first = None;
        let rate = self.info.sample_rate as f64;
        let frame = self.info.frames.map_or(frame, |n| frame.min(n.saturating_sub(1)));
        let tb = self.time_base;
        let secs_per_tick = tb.numer.get() as f64 / tb.denom.get() as f64;
        let ts = self.start_ts + (frame as f64 / rate / secs_per_tick).round() as i64;
        let done = self
            .reader
            .seek(
                SeekMode::Accurate,
                SeekTo::Timestamp { ts: Timestamp::new(ts), track_id: self.track_id },
            )
            .map_err(|e| anyhow!("Seek failed: {e}"))?;
        self.decoder.reset();
        let behind = (ts - done.actual_ts.get()) as f64 * secs_per_tick * rate;
        self.skip = behind.round().max(0.0) as u64;
        Ok(if behind < 0.0 { frame + (-behind).round() as u64 } else { frame })
    }
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Integrity {
    /// `Some(true)` when the audio matches the checksum stored by the encoder.
    pub checksum_ok: Option<bool>,
    pub decode_errors: u32,
    pub frames: u64,
}

/// Decodes a whole file, checking it against its embedded MD5 when it has one.
pub fn verify_file(path: &Path) -> Result<Integrity> {
    let mut src = Source::open_with(path, true)?;
    let mut buf = Vec::new();
    let mut frames = 0u64;
    while src.next(&mut buf)? {
        frames += (buf.len() / src.info.channels.max(1) as usize) as u64;
    }
    let checksum_ok = src.decoder.finalize().verify_ok;
    Ok(Integrity { checksum_ok, decode_errors: src.decode_errors, frames })
}

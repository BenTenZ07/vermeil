use std::path::{Path, PathBuf};
use std::time::Instant;

use lofty::config::WriteOptions;
use lofty::file::TaggedFileExt;
use lofty::picture::{MimeType, Picture, PictureType};
use lofty::prelude::*;
use lofty::tag::{ItemKey, Tag};
use vermeil_library::{Library, View};

fn audio(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../audio/tests/fixtures").join(name)
}

fn png(r: u8, g: u8, b: u8) -> Vec<u8> {
    let img = image::RgbImage::from_pixel(600, 600, image::Rgb([r, g, b]));
    let mut out = std::io::Cursor::new(vec![]);
    img.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

fn put(dir: &Path, rel: &str, from: &str, tags: &[(ItemKey, &str)], art: Option<Vec<u8>>) -> PathBuf {
    let to = dir.join(rel);
    std::fs::create_dir_all(to.parent().unwrap()).unwrap();
    std::fs::copy(audio(from), &to).unwrap();
    let mut f = lofty::read_from_path(&to).unwrap();
    let mut t = Tag::new(f.primary_tag_type());
    for (k, v) in tags {
        t.insert_text(*k, v.to_string());
    }
    if let Some(a) = art {
        t.push_picture(
            Picture::unchecked(a).pic_type(PictureType::CoverFront).mime_type(MimeType::Png).build(),
        );
    }
    if !tags.is_empty() {
        f.insert_tag(t);
        f.save_to_path(&to, WriteOptions::default()).unwrap();
    }
    to
}

use ItemKey::{AlbumArtist, AlbumTitle, DiscNumber, Genre, RecordingDate, TrackArtist, TrackNumber, TrackTitle};

struct Fx {
    _tmp: tempfile::TempDir,
    music: PathBuf,
    lib: Library,
}

fn fx() -> Fx {
    let tmp = tempfile::tempdir().unwrap();
    let music = tmp.path().join("Music");
    std::fs::create_dir_all(&music).unwrap();
    let lib = Library::open(&tmp.path().join("data")).unwrap();
    lib.add_root(&music).unwrap();
    Fx { music, lib, _tmp: tmp }
}

fn all(l: &Library) -> Vec<vermeil_library::Track> {
    l.tracks(&l.track_ids("songs", &View::default()).unwrap()).unwrap()
}

#[test]
fn reads_every_format() {
    let f = fx();
    for (i, (file, codec, lossless, bits, rate)) in [
        ("a24.flac", "FLAC", true, Some(24), 96000),
        ("ref24.wav", "WAV", true, Some(24), 96000),
        ("a24.aiff", "AIFF", true, Some(24), 96000),
        ("a24.m4a", "ALAC", true, Some(24), 96000),
        ("t.mp3", "MP3", false, None, 44100),
        ("t_aac.m4a", "AAC", false, None, 44100),
        ("t.ogg", "Vorbis", false, None, 44100),
        ("t.opus", "Opus", false, None, 48000),
        ("t.aac", "AAC", false, None, 44100),
    ]
    .iter()
    .enumerate()
    {
        let title = format!("Tîtle {i}");
        put(&f.music, &format!("{i}-{file}"), file, &[
            (TrackTitle, &title), (TrackArtist, "Ada Loom"), (AlbumTitle, "Everything"), (TrackNumber, &(i + 1).to_string()),
            (RecordingDate, "2021-04-02"), (Genre, "Ambient"),
        ], None);
        f.lib.scan(None, &|_| {}).unwrap();
        let t = all(&f.lib).into_iter().find(|t| t.title == title).unwrap_or_else(|| panic!("{file} not found"));
        assert_eq!((t.codec.as_str(), t.lossless, t.bits, t.sample_rate, t.channels), (*codec, *lossless, *bits, *rate, 2), "{file}");
        assert_eq!((t.track_no, t.artist.as_str(), t.genre.as_deref()), (Some(i as u32 + 1), "Ada Loom", Some("Ambient")), "{file}");
        assert_eq!(t.year, Some(2021), "{file}");
        let want = if file.contains("24") { 1.0 } else { 1.5 };
        assert!((t.duration - want).abs() < 0.12, "{file}: {}", t.duration);
    }
    let a = f.lib.albums("title", false).unwrap();
    assert_eq!((a.len(), a[0].tracks, a[0].artist.as_str()), (1, 9, "Ada Loom"));
}

#[test]
fn files_are_never_modified_and_rescans_are_incremental() {
    let f = fx();
    let p = put(&f.music, "a.flac", "a16.flac", &[(TrackTitle, "One"), (TrackArtist, "A")], None);
    put(&f.music, "b.mp3", "t.mp3", &[(TrackTitle, "Two"), (TrackArtist, "B")], None);
    std::fs::write(f.music.join("junk.flac"), b"nope").unwrap();
    std::fs::write(f.music.join("notes.txt"), b"nope").unwrap();
    let before = (std::fs::read(&p).unwrap(), p.metadata().unwrap().modified().unwrap());
    let s = f.lib.scan(None, &|_| {}).unwrap();
    assert_eq!((s.found, s.added, s.unreadable), (3, 2, 1));
    let s = f.lib.scan(None, &|_| {}).unwrap();
    assert_eq!((s.to_read, s.added, s.updated, s.removed, s.unreadable), (0, 0, 0, 0, 1));
    assert_eq!(before, (std::fs::read(&p).unwrap(), p.metadata().unwrap().modified().unwrap()));
    assert_eq!(f.lib.problems().unwrap().len(), 1);

    put(&f.music, "a.flac", "a16.flac", &[(TrackTitle, "One again"), (TrackArtist, "A")], None);
    let s = f.lib.scan(None, &|_| {}).unwrap();
    assert_eq!((s.to_read, s.updated), (1, 1));
    assert!(all(&f.lib).iter().any(|t| t.title == "One again"));
    assert_eq!(f.lib.search("one ag").unwrap().tracks.len(), 1);
    assert_eq!(f.lib.search("two").unwrap().tracks.len(), 1);
}

#[test]
fn moved_and_returning_files_keep_their_history() {
    let f = fx();
    let a = put(&f.music, "x/a.flac", "a16.flac", &[(TrackTitle, "Keep"), (TrackArtist, "A")], None);
    let b = put(&f.music, "x/b.mp3", "t.mp3", &[(TrackTitle, "Also"), (TrackArtist, "A")], None);
    f.lib.scan(None, &|_| {}).unwrap();
    let ids: Vec<i64> = all(&f.lib).iter().map(|t| t.id).collect();
    f.lib.set_favorite(&ids, true).unwrap();
    let pl = f.lib.create_playlist("Mine").unwrap();
    f.lib.add_to_playlist(pl, &ids).unwrap();

    std::fs::create_dir_all(f.music.join("y")).unwrap();
    std::fs::rename(&a, f.music.join("y/renamed.flac")).unwrap();
    std::fs::rename(&b, f.music.join("y/renamed.mp3")).unwrap();
    let s = f.lib.scan(None, &|_| {}).unwrap();
    assert_eq!((s.added, s.updated), (0, 2));
    let t = all(&f.lib);
    assert!(t.len() == 2 && t.iter().all(|t| t.favorite && ids.contains(&t.id) && t.path.contains("renamed")));

    let away = f.music.parent().unwrap().join("away.flac");
    std::fs::rename(f.music.join("y/renamed.flac"), &away).unwrap();
    f.lib.scan(None, &|_| {}).unwrap();
    assert_eq!(all(&f.lib).len(), 1);
    let p = f.lib.tracks(&f.lib.track_ids(&format!("playlist:{pl}"), &View::default()).unwrap()).unwrap();
    assert_eq!(p.iter().filter(|t| t.missing).count(), 1, "playlists show missing tracks");
    std::fs::rename(&away, f.music.join("y/renamed.flac")).unwrap();
    f.lib.scan(None, &|_| {}).unwrap();
    assert!(all(&f.lib).len() == 2 && all(&f.lib).iter().all(|t| t.favorite));
}

#[test]
fn albums_group_sensibly() {
    let f = fx();
    let red = png(200, 30, 30);
    // Two discs in subfolders, no album artist, a guest on one track.
    put(&f.music, "Low Tide/CD1/1.flac", "a16.flac", &[(TrackTitle, "A"), (TrackArtist, "Mira"), (AlbumTitle, "Low Tide"), (DiscNumber, "1"), (TrackNumber, "1")], Some(red));
    put(&f.music, "Low Tide/CD2/1.flac", "a16.flac", &[(TrackTitle, "B"), (TrackArtist, "Mira feat. Juno"), (AlbumTitle, "Low Tide"), (DiscNumber, "2"), (TrackNumber, "1")], None);
    // Same title, different artists.
    put(&f.music, "g1/1.flac", "a16.flac", &[(TrackTitle, "C"), (TrackArtist, "X"), (AlbumArtist, "X"), (AlbumTitle, "Greatest Hits")], None);
    put(&f.music, "g2/1.flac", "a24.flac", &[(TrackTitle, "D"), (TrackArtist, "Y"), (AlbumArtist, "Y"), (AlbumTitle, "Greatest Hits")], None);
    // A compilation without an album artist, artwork next to the files.
    for (i, a) in ["P", "Q", "R"].iter().enumerate() {
        put(&f.music, &format!("mix/{i}.mp3"), "t.mp3", &[(TrackTitle, &format!("M{i}")), (TrackArtist, a), (AlbumTitle, "Mixtape")], None);
    }
    std::fs::write(f.music.join("mix/Folder.png"), png(20, 40, 210)).unwrap();
    f.lib.scan(None, &|_| {}).unwrap();
    let a = f.lib.albums("title", false).unwrap();
    let got: Vec<_> = a.iter().map(|a| (a.title.as_str(), a.artist.as_str(), a.tracks, a.quality.as_deref())).collect();
    assert_eq!(got, [
        ("Greatest Hits", "X", 1, Some("lossless")),
        ("Greatest Hits", "Y", 1, Some("24/96000")),
        ("Low Tide", "Mira", 2, Some("lossless")),
        ("Mixtape", "Various Artists", 3, None),
    ]);
    let order: Vec<_> = f.lib.tracks(&f.lib.track_ids(&format!("album:{}", a[2].id), &View::default()).unwrap()).unwrap();
    assert_eq!(order.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), ["A", "B"]);
    for (al, hue) in [(&a[2], 0..10), (&a[3], 225..245)] {
        let art = al.art.as_ref().expect("artwork");
        for s in ["s", "m", "l"] {
            assert!(f.lib.art_dir().join(format!("{art}_{s}.jpg")).exists());
        }
        let h: i32 = al.color.as_ref().unwrap().split(',').next().unwrap().parse().unwrap();
        assert!(hue.contains(&h), "{h}");
    }
    assert_eq!(f.lib.search("mira").unwrap().albums.len(), 1);
    let mira = &f.lib.search("mira").unwrap().artists[0];
    assert_eq!((mira.albums, mira.tracks), (1, 2));
}

#[test]
fn duplicates_playlists_and_history() {
    let f = fx();
    put(&f.music, "1.flac", "a16.flac", &[(TrackTitle, "Same"), (TrackArtist, "A")], None);
    put(&f.music, "copy.flac", "a16.flac", &[(TrackTitle, "Other name"), (TrackArtist, "B")], None);
    put(&f.music, "2.mp3", "t.mp3", &[(TrackTitle, "Tune"), (TrackArtist, "C")], None);
    put(&f.music, "3.ogg", "t.ogg", &[(TrackTitle, "tune!"), (TrackArtist, "c")], None);
    f.lib.scan(None, &|_| {}).unwrap();
    let d = f.lib.duplicates().unwrap();
    assert_eq!(d.iter().map(|g| (g.identical, g.tracks.len())).collect::<Vec<_>>(), [(true, 2), (false, 2)]);

    let ids = f.lib.track_ids("songs", &View::default()).unwrap();
    let p = f.lib.create_playlist(" Night ").unwrap();
    assert!(f.lib.create_playlist("  ").is_err());
    let list = || f.lib.track_ids(&format!("playlist:{p}"), &View::default()).unwrap();
    f.lib.add_to_playlist(p, &ids).unwrap();
    f.lib.add_to_playlist(p, &ids[..1]).unwrap();
    f.lib.move_in_playlist(p, 4, 0).unwrap();
    assert_eq!(list(), [&ids[..1], &ids[..]].concat());
    f.lib.remove_from_playlist(p, 1).unwrap();
    assert_eq!(list(), ids);
    assert_eq!(f.lib.playlists().unwrap()[0].name, "Night");
    f.lib.record_play(ids[2], 60.0).unwrap();
    assert_eq!(f.lib.track_ids("history", &View::default()).unwrap(), [ids[2]]);
    let lossless = f.lib.track_ids("songs", &View { quality: "lossless".into(), ..Default::default() }).unwrap();
    assert_eq!(lossless.len(), 2);
    assert!(f.lib.add_root(&f.music.join("sub")).is_err());
    let root = f.lib.roots().unwrap()[0].id;
    f.lib.remove_root(root).unwrap();
    assert!(all(&f.lib).is_empty() && f.lib.albums("title", false).unwrap().is_empty());
    assert!(f.music.join("1.flac").exists());
}

/// `cargo test --release -p vermeil-library -- --ignored --nocapture`
#[test]
#[ignore = "creates 30,000 files"]
fn large_library() {
    const N: usize = 30_000;
    let f = fx();
    let small = f.music.parent().unwrap().join("seed.flac");
    std::fs::copy(audio("a16.flac"), &small).unwrap();
    let t = Instant::now();
    for album in 0..N / 12 {
        let dir = f.music.join(format!("Artist {}/Album {album}", album % 700));
        std::fs::create_dir_all(&dir).unwrap();
        let seed = dir.join("01.flac");
        std::fs::copy(&small, &seed).unwrap();
        for n in 1..=12 {
            let p = dir.join(format!("{n:02}.flac"));
            if n > 1 {
                std::fs::copy(&small, &p).unwrap();
            }
            let mut file = lofty::read_from_path(&p).unwrap();
            let mut tag = Tag::new(file.primary_tag_type());
            for (k, v) in [
                (TrackTitle, format!("Song {n} of {album}")), (TrackArtist, format!("Artist {}", album % 700)),
                (AlbumTitle, format!("Album {album}")), (TrackNumber, n.to_string()),
            ] {
                tag.insert_text(k, v);
            }
            file.insert_tag(tag);
            file.save_to_path(&p, WriteOptions::default()).unwrap();
        }
    }
    println!("created in {:?}", t.elapsed());
    let time = |what: &str, g: &mut dyn FnMut()| {
        let t = Instant::now();
        g();
        println!("{what:<28}{:?}", t.elapsed());
        t.elapsed()
    };
    time("first scan", &mut || assert_eq!(f.lib.scan(None, &|_| {}).unwrap().added, N));
    let again = time("unchanged rescan", &mut || assert_eq!(f.lib.scan(None, &|_| {}).unwrap().to_read, 0));
    assert!(again.as_secs() < 10);
    time("song ids by title", &mut || assert_eq!(f.lib.track_ids("songs", &View::default()).unwrap().len(), N));
    time("song ids by artist", &mut || {
        f.lib.track_ids("songs", &View { sort: "artist".into(), ..Default::default() }).unwrap();
    });
    let ids = f.lib.track_ids("songs", &View::default()).unwrap();
    time("100 rows", &mut || assert_eq!(f.lib.tracks(&ids[15000..15100]).unwrap().len(), 100));
    time("albums", &mut || assert_eq!(f.lib.albums("title", false).unwrap().len(), N / 12));
    time("artists", &mut || assert_eq!(f.lib.artists().unwrap().len(), 700));
    time("search 'song 7'", &mut || assert!(!f.lib.search("song 7").unwrap().tracks.is_empty()));
    time("home", &mut || drop(f.lib.home().unwrap()));
    time("stats", &mut || drop(f.lib.stats().unwrap()));
}

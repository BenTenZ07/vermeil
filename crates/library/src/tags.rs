use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use anyhow::Result;
use lofty::config::ParseOptions;
use lofty::file::{AudioFile, FileType, TaggedFileExt};

use lofty::mp4::{Mp4Codec, Mp4File};
use lofty::picture::PictureType;
use lofty::probe::Probe;
use lofty::tag::{ItemKey, Tag};

pub const EXTENSIONS: &[&str] = &[
    "flac", "wav", "wave", "aif", "aiff", "aifc", "m4a", "m4b", "mp4", "alac", "mp3", "aac", "ogg", "oga", "opus",
];

#[derive(Debug, Default, Clone)]
pub struct Meta {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_artist: Option<String>,
    pub compilation: bool,
    pub track_no: Option<u32>,
    pub disc_no: Option<u32>,
    pub year: Option<u32>,
    pub genre: Option<String>,
    pub duration: f64,
    pub codec: &'static str,
    pub lossless: bool,
    pub sample_rate: u32,
    pub bits: Option<u32>,
    pub channels: u32,
    pub bitrate: u32,
    /// MD5 of the decoded audio, as stored by FLAC encoders.
    pub audio_md5: Option<String>,
    pub picture: Option<Vec<u8>>,
}

fn text(tags: &[&Tag], key: ItemKey) -> Option<String> {
    tags.iter()
        .flat_map(|t| t.get_strings(key))
        .map(|s| s.trim_matches(|c: char| c.is_whitespace() || c == '\0'))
        .find(|s| !s.is_empty())
        .map(|s| s.replace('\0', "; "))
}

fn number(tags: &[&Tag], key: ItemKey) -> Option<u32> {
    // "3/12" is common in ID3.
    text(tags, key)?.split('/').next()?.trim().parse().ok().filter(|&n| n > 0)
}

fn year(tags: &[&Tag]) -> Option<u32> {
    [ItemKey::RecordingDate, ItemKey::Year, ItemKey::ReleaseDate, ItemKey::OriginalReleaseDate]
        .into_iter()
        .filter_map(|k| text(tags, k))
        .find_map(|s| {
            let y: u32 = s.get(..4)?.parse().ok()?;
            (1000..3000).contains(&y).then_some(y)
        })
}

/// "03 - Title", "1-03. Title" and "Title" all give a sensible name.
fn from_filename(path: &Path) -> (Option<u32>, String) {
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("Untitled").trim();
    let rest = stem.trim_start_matches(|c: char| c.is_ascii_digit() || c == '-' || c == '.');
    let lead = &stem[..stem.len() - rest.len()];
    let no = lead.split(['-', '.']).filter(|s| !s.is_empty()).next_back();
    let clean = rest.trim_start_matches(|c: char| c == ' ' || c == '-' || c == '.' || c == '_').trim();
    match no.and_then(|n| n.parse().ok()) {
        Some(n) if n < 200 && !clean.is_empty() && rest.starts_with([' ', '_']) => {
            (Some(n), clean.replace('_', " "))
        }
        _ => (None, stem.replace('_', " ")),
    }
}

pub fn read(path: &Path) -> Result<Meta> {
    let mut file = Probe::open(path)?.guess_file_type()?.options(ParseOptions::new()).read()?;
    let kind = file.file_type();
    let p = file.properties().clone();
    let mut m = Meta {
        duration: p.duration().as_secs_f64(),
        sample_rate: p.sample_rate().unwrap_or(0),
        bits: p.bit_depth().map(u32::from),
        channels: p.channels().unwrap_or(0) as u32,
        bitrate: p.audio_bitrate().or(p.overall_bitrate()).unwrap_or(0),
        ..Default::default()
    };
    (m.codec, m.lossless) = match kind {
        FileType::Flac => ("FLAC", true),
        FileType::Wav => ("WAV", true),
        FileType::Aiff => ("AIFF", true),
        FileType::Mpeg => ("MP3", false),
        FileType::Aac => ("AAC", false),
        FileType::Vorbis => ("Vorbis", false),
        FileType::Opus => ("Opus", false),
        FileType::Mp4 => {
            let mut f = BufReader::new(File::open(path)?);
            let opts = ParseOptions::new().read_tags(false).read_cover_art(false).clone();
            match Mp4File::read_from(&mut f, opts)?.properties().codec() {
                Some(Mp4Codec::ALAC) => ("ALAC", true),
                Some(Mp4Codec::FLAC) => ("FLAC", true),
                Some(Mp4Codec::MP3) => ("MP3", false),
                Some(Mp4Codec::AAC) => ("AAC", false),
                _ => anyhow::bail!("This MP4 file has no supported audio"),
            }
        }
        other => anyhow::bail!("Unsupported format: {other:?}"),
    };
    if !m.lossless {
        m.bits = None;
    }
    if kind == FileType::Flac {
        m.audio_md5 = flac_md5(path);
    }

    let mut tags: Vec<&Tag> = file.primary_tag().into_iter().collect();
    for t in file.tags() {
        if !tags.iter().any(|x| std::ptr::eq(*x, t)) {
            tags.push(t);
        }
    }
    let (file_no, file_title) = from_filename(path);
    let title = text(&tags, ItemKey::TrackTitle);
    m.track_no = number(&tags, ItemKey::TrackNumber).or(if title.is_none() { file_no } else { None });
    m.title = title.unwrap_or(file_title);
    m.album_artist = text(&tags, ItemKey::AlbumArtist);
    m.artist = text(&tags, ItemKey::TrackArtist)
        .or_else(|| m.album_artist.clone())
        .unwrap_or_else(|| "Unknown artist".into());
    m.album = text(&tags, ItemKey::AlbumTitle).unwrap_or_default();
    m.compilation = text(&tags, ItemKey::FlagCompilation).is_some_and(|s| s != "0");
    m.disc_no = number(&tags, ItemKey::DiscNumber);
    m.genre = text(&tags, ItemKey::Genre);
    m.year = year(&tags);
    m.picture = tags
        .iter()
        .find_map(|t| t.get_picture_type(PictureType::CoverFront))
        .or_else(|| tags.iter().find_map(|t| t.pictures().first()))
        .map(|p| p.data().to_vec());
    drop(tags);
    file.clear();
    Ok(m)
}

/// The STREAMINFO block is always first and holds the MD5 at its end.
fn flac_md5(path: &Path) -> Option<String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = File::open(path).ok()?;
    let mut h = [0u8; 10];
    f.read_exact(&mut h).ok()?;
    if &h[..3] == b"ID3" {
        let n = h[6..10].iter().fold(0u64, |a, b| a << 7 | (*b as u64 & 0x7f));
        f.seek(SeekFrom::Start(10 + n)).ok()?;
    } else {
        f.seek(SeekFrom::Start(0)).ok()?;
    }
    let mut b = [0u8; 42];
    f.read_exact(&mut b).ok()?;
    if &b[..4] != b"fLaC" || b[4] & 0x7f != 0 {
        return None;
    }
    let md5 = &b[26..42];
    // All zeros means the encoder didn't compute one.
    md5.iter().any(|&x| x != 0).then(|| md5.iter().map(|x| format!("{x:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn filenames() {
        let f = |s: &str| from_filename(Path::new(s));
        assert_eq!(f("03 - Low Tide.flac"), (Some(3), "Low Tide".into()));
        assert_eq!(f("1-07 Annex.flac"), (Some(7), "Annex".into()));
        assert_eq!(f("12. Rain_on_Glass.flac"), (Some(12), "Rain on Glass".into()));
        assert_eq!(f("1999.flac"), (None, "1999".into()));
        assert_eq!(f("99 Luftballons.flac").1, "Luftballons");
        assert_eq!(f("Greenhouse.flac"), (None, "Greenhouse".into()));
    }
}

/// Labels a freshly downloaded file from its listing, if it has no title.
/// Only ever used on files this app just created, never on the listener's own.
pub fn label_download(path: &Path, title: &str, artist: &str, album: &str, track: Option<u32>, year: &str) -> Result<bool> {
    use lofty::config::WriteOptions;
    let mut f = lofty::read_from_path(path)?;
    if f.tags().iter().any(|t| t.get_string(ItemKey::TrackTitle).is_some_and(|s| !s.trim().is_empty())) {
        return Ok(false);
    }
    let kind = f.primary_tag_type();
    if f.primary_tag().is_none() {
        f.insert_tag(Tag::new(kind));
    }
    let t = f.primary_tag_mut().unwrap();
    t.insert_text(ItemKey::TrackTitle, title.into());
    for (k, v) in [(ItemKey::TrackArtist, artist), (ItemKey::AlbumTitle, album), (ItemKey::RecordingDate, year)] {
        if !v.is_empty() && t.get_string(k).is_none() {
            t.insert_text(k, v.into());
        }
    }
    if let Some(n) = track {
        t.insert_text(ItemKey::TrackNumber, n.to_string());
    }
    f.save_to_path(path, WriteOptions::default())?;
    Ok(true)
}

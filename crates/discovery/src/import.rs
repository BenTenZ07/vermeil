use std::fs::File;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};

use crate::archive::safe_name;

const AUDIO: &[&str] = &["flac", "wav", "aif", "aiff", "m4a", "mp3", "aac", "ogg", "opus"];
const EXTRA: &[&str] = &["jpg", "jpeg", "png"];

fn wanted(name: &str) -> bool {
    let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    AUDIO.contains(&ext.as_str()) || EXTRA.contains(&ext.as_str())
}

/// A path in `dir` that doesn't exist yet.
fn vacant(dir: &Path, name: &str) -> PathBuf {
    let p = dir.join(name);
    if !p.exists() {
        return p;
    }
    let (stem, ext) = name.rsplit_once('.').map_or((name, String::new()), |(a, b)| (a, format!(".{b}")));
    (2..).map(|n| dir.join(format!("{stem} ({n}){ext}"))).find(|p| !p.exists()).unwrap()
}

/// Copies downloads into a library folder. ZIP albums, as Bandcamp delivers
/// them, are unpacked into a folder of their own. The originals stay put.
pub fn import(files: &[PathBuf], into: &Path) -> Result<Vec<PathBuf>> {
    let mut out = vec![];
    for f in files {
        let name = f.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_owned();
        if name.to_ascii_lowercase().ends_with(".zip") {
            out.extend(unpack(f, into).with_context(|| format!("{name} couldn't be unpacked"))?);
        } else if wanted(&name) {
            let to = vacant(into, &safe_name(&name));
            std::fs::copy(f, &to).with_context(|| format!("{name} couldn't be copied"))?;
            out.push(to);
        }
    }
    if out.is_empty() {
        bail!("There was no music in the chosen files.");
    }
    Ok(out)
}

fn unpack(zip: &Path, into: &Path) -> Result<Vec<PathBuf>> {
    let mut z = zip::ZipArchive::new(File::open(zip)?)?;
    let has_audio = (0..z.len()).any(|i| {
        z.name_for_index(i)
            .is_some_and(|n| AUDIO.contains(&n.rsplit('.').next().unwrap_or("").to_ascii_lowercase().as_str()))
    });
    if !has_audio {
        bail!("it contains no music");
    }
    let stem = zip.file_stem().and_then(|s| s.to_str()).unwrap_or("Album");
    let dir = vacant(into, &safe_name(stem));
    std::fs::create_dir_all(&dir)?;
    let mut out = vec![];
    for i in 0..z.len() {
        let mut e = z.by_index(i)?;
        // Entries with absolute or parent paths have no enclosed name.
        let Some(rel) = e.enclosed_name() else { continue };
        if !e.is_file() || !wanted(&rel.to_string_lossy()) {
            continue;
        }
        let mut to = dir.clone();
        let parts: Vec<_> = rel.components().map(|c| safe_name(&c.as_os_str().to_string_lossy())).collect();
        for p in &parts[..parts.len() - 1] {
            to.push(p);
        }
        std::fs::create_dir_all(&to)?;
        let to = vacant(&to, &parts[parts.len() - 1]);
        std::io::copy(&mut e, &mut File::create(&to)?)?;
        out.push(to);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn zips_unpack_safely() {
        let d = tempfile::tempdir().unwrap();
        let zip = d.path().join("Ada Loom - Low Tide.zip");
        let mut w = zip::ZipWriter::new(File::create(&zip).unwrap());
        let o = zip::write::SimpleFileOptions::default();
        for n in ["01 One.flac", "cover.jpg", "../evil.flac", "run.exe"] {
            w.start_file(n, o).unwrap();
            w.write_all(b"x").unwrap();
        }
        w.finish().unwrap();
        let lib = d.path().join("lib");
        std::fs::create_dir(&lib).unwrap();
        let got = import(&[zip.clone()], &lib).unwrap();
        let album = lib.join("Ada Loom - Low Tide");
        assert_eq!(got, [album.join("01 One.flac"), album.join("cover.jpg")]);
        assert!(!d.path().join("evil.flac").exists() && !lib.join("evil.flac").exists());
        assert!(import(&[zip], &lib).unwrap()[0].starts_with(lib.join("Ada Loom - Low Tide (2)")));
        assert!(import(&[d.path().join("x.txt")], &lib).is_err());
    }
}

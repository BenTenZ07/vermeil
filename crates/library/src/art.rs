//! Artwork cache: three JPEG sizes per distinct image, named by content hash.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::Result;
use image::codecs::jpeg::JpegEncoder;
use image::{imageops::FilterType, DynamicImage, ImageReader};
use parking_lot::Mutex;

const SIZES: [(&str, u32); 3] = [("s", 128), ("m", 400), ("l", 1200)];

pub struct ArtCache {
    dir: PathBuf,
    folders: Mutex<HashMap<PathBuf, Option<Art>>>,
}

#[derive(Clone, Debug)]
pub struct Art {
    pub hash: String,
    /// `h,s,l` of the most characteristic colour, for page tints.
    pub color: String,
}

impl ArtCache {
    pub fn new(dir: PathBuf) -> Result<Self> {
        std::fs::create_dir_all(&dir)?;
        Ok(Self { dir, folders: Mutex::default() })
    }

    /// Folder images may have changed between scans.
    pub fn forget_folders(&self) {
        self.folders.lock().clear();
    }

    pub fn store(&self, bytes: &[u8]) -> Result<Art> {
        let hash = blake3::hash(bytes).to_hex()[..24].to_string();
        let note = self.dir.join(format!("{hash}.txt"));
        if let Ok(color) = std::fs::read_to_string(&note) {
            return Ok(Art { hash, color });
        }
        let mut reader = ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format()?;
        let mut limits = image::Limits::default();
        limits.max_alloc = Some(400 << 20);
        reader.limits(limits);
        let mut img = DynamicImage::ImageRgb8(reader.decode()?.to_rgb8());
        // Large to small, each from the last, keeps this cheap.
        for (name, size) in SIZES.iter().rev() {
            if img.width() > *size || img.height() > *size {
                img = if img.width() > size * 3 {
                    img.thumbnail(size * 2, size * 2).resize(*size, *size, FilterType::Lanczos3)
                } else {
                    img.resize(*size, *size, FilterType::Lanczos3)
                };
            }
            let tmp = self.dir.join(format!("{hash}_{name}.{:?}.tmp", std::thread::current().id()));
            let mut out = std::io::BufWriter::new(std::fs::File::create(&tmp)?);
            img.write_with_encoder(JpegEncoder::new_with_quality(&mut out, 90))?;
            drop(out);
            std::fs::rename(&tmp, self.dir.join(format!("{hash}_{name}.jpg")))?;
        }
        let color = dominant(&img);
        std::fs::write(note, &color)?;
        Ok(Art { hash, color })
    }

    /// cover.jpg and friends, for files without embedded artwork.
    pub fn folder(&self, dir: &Path) -> Option<Art> {
        if let Some(hit) = self.folders.lock().get(dir) {
            return hit.clone();
        }
        let mut best: Option<(usize, PathBuf)> = None;
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
            if !matches!(ext.as_str(), "jpg" | "jpeg" | "png" | "webp") {
                continue;
            }
            let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_lowercase();
            let rank = ["cover", "folder", "front", "album", "artwork"].iter().position(|n| stem.contains(n));
            if let Some(r) = rank {
                if best.as_ref().is_none_or(|(b, _)| r < *b) {
                    best = Some((r, p));
                }
            }
        }
        let art = best.and_then(|(_, p)| self.store(&std::fs::read(p).ok()?).ok());
        self.folders.lock().insert(dir.to_owned(), art.clone());
        art
    }
}

fn dominant(img: &DynamicImage) -> String {
    let small = img.thumbnail(48, 48).to_rgb8();
    let mut bins = [(0f32, 0f32, 0f32, 0f32); 24];
    let mut light = 0f32;
    for p in small.pixels() {
        let [r, g, b] = p.0.map(|v| v as f32 / 255.0);
        let (max, min) = (r.max(g).max(b), r.min(g).min(b));
        let (l, d) = ((max + min) / 2.0, max - min);
        light += l;
        if d < 0.06 {
            continue;
        }
        let s = d / (1.0 - (2.0 * l - 1.0).abs()).max(0.05);
        let h = 60.0
            * if max == r {
                ((g - b) / d).rem_euclid(6.0)
            } else if max == g {
                (b - r) / d + 2.0
            } else {
                (r - g) / d + 4.0
            };
        let w = d * d;
        let bin = &mut bins[(h / 15.0) as usize % 24];
        *bin = (bin.0 + w, bin.1 + h * w, bin.2 + s.min(1.0) * w, bin.3 + l * w);
    }
    let n = small.pixels().len().max(1) as f32;
    let best = bins.iter().copied().max_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
    if best.0 / n < 0.002 {
        return format!("40,4,{:.0}", light / n * 100.0);
    }
    format!("{:.0},{:.0},{:.0}", best.1 / best.0, best.2 / best.0 * 100.0, best.3 / best.0 * 100.0)
}

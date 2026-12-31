//! Incremental scanning. Files whose size and modification time haven't
//! changed are skipped without being opened.

use std::collections::{HashMap, HashSet};
use std::panic::AssertUnwindSafe;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::{Instant, UNIX_EPOCH};

use anyhow::Result;
use rayon::prelude::*;
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde::Serialize;
use walkdir::WalkDir;

use crate::art::Art;
use crate::db::{now, Library};
use crate::tags::{self, Meta, EXTENSIONS};
use crate::text::{norm, primary_artist};

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanStatus {
    pub running: bool,
    pub found: usize,
    pub to_read: usize,
    pub done: usize,
    pub added: usize,
    pub updated: usize,
    pub removed: usize,
    pub unreadable: usize,
    pub seconds: f64,
    pub cancelled: bool,
}

struct Known {
    id: i64,
    size: i64,
    mtime: i64,
    missing: bool,
}

struct Job {
    path: PathBuf,
    size: i64,
    mtime: i64,
    id: Option<i64>,
}

type Parsed = (Job, Result<(Meta, Option<Art>)>);

impl Library {
    pub fn cancel_scan(&self) {
        self.cancel.store(true, Ordering::Release);
    }

    /// Brings the library in line with the folders on disk.
    pub fn scan(&self, only: Option<i64>, progress: &(dyn Fn(&ScanStatus) + Sync)) -> Result<ScanStatus> {
        let _one = self.scanning.lock();
        self.cancel.store(false, Ordering::Release);
        let t = Instant::now();
        let mut st = ScanStatus { running: true, ..Default::default() };
        progress(&st);
        self.art.forget_folders();
        // Leave cores free for playback and the interface.
        let cores = std::thread::available_parallelism().map_or(4, |n| n.get());
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads((cores / 2).clamp(1, 8))
            .thread_name(|i| format!("vermeil-scan-{i}"))
            .build()?;
        let mut result = Ok(());
        for root in self.roots()? {
            if only.is_some_and(|id| id != root.id) || !root.available {
                // An unplugged drive isn't the same as deleted music.
                continue;
            }
            result = self.scan_root(root.id, Path::new(&root.path), &pool, &mut st, progress);
            if result.is_err() || self.cancel.load(Ordering::Acquire) {
                break;
            }
        }
        {
            let mut c = self.write.lock();
            let tx = c.transaction()?;
            refresh_albums(&tx)?;
            tx.commit()?;
            let _ = c.execute_batch("PRAGMA optimize");
        }
        st.running = false;
        st.cancelled = self.cancel.load(Ordering::Acquire);
        st.seconds = t.elapsed().as_secs_f64();
        progress(&st);
        result.map(|_| st)
    }

    fn scan_root(
        &self,
        root: i64,
        dir: &Path,
        pool: &rayon::ThreadPool,
        st: &mut ScanStatus,
        progress: &(dyn Fn(&ScanStatus) + Sync),
    ) -> Result<()> {
        let mut known: HashMap<String, Known> = HashMap::new();
        let mut broken: HashMap<String, (i64, i64)> = HashMap::new();
        {
            let c = self.read.lock();
            let mut s = c.prepare("SELECT path,id,size,mtime,missing FROM tracks WHERE root_id=?")?;
            let mut rows = s.query([root])?;
            while let Some(r) = rows.next()? {
                known.insert(
                    r.get(0)?,
                    Known { id: r.get(1)?, size: r.get(2)?, mtime: r.get(3)?, missing: r.get(4)? },
                );
            }
            let mut s = c.prepare("SELECT path,size,mtime FROM problems WHERE root_id=?")?;
            let mut rows = s.query([root])?;
            while let Some(r) = rows.next()? {
                broken.insert(r.get(0)?, (r.get(1)?, r.get(2)?));
            }
        }

        let (mut jobs, mut seen, mut back, mut unreadable_dirs) =
            (Vec::new(), HashSet::new(), Vec::new(), Vec::new());
        let mut last = Instant::now();
        let walk = WalkDir::new(dir).follow_links(true).into_iter().filter_entry(|e| {
            let n = e.file_name().to_string_lossy();
            e.depth() == 0 || !(n.starts_with('.') || n == "$RECYCLE.BIN" || n == "System Volume Information")
        });
        for e in walk {
            if self.cancel.load(Ordering::Acquire) {
                return Ok(());
            }
            let e = match e {
                Ok(e) => e,
                Err(e) => {
                    log::warn!("scan: {e}");
                    unreadable_dirs.extend(e.path().map(|p| p.to_string_lossy().into_owned()));
                    continue;
                }
            };
            let ext = e.path().extension().and_then(|x| x.to_str()).unwrap_or("").to_ascii_lowercase();
            if !e.file_type().is_file() || !EXTENSIONS.contains(&ext.as_str()) {
                continue;
            }
            let Ok(md) = e.metadata() else { continue };
            let size = md.len() as i64;
            let mtime = md
                .modified()
                .ok()
                .and_then(|m| m.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_millis() as i64);
            let path = e.path().to_string_lossy().into_owned();
            st.found += 1;
            match known.get(&path) {
                Some(k) if k.size == size && k.mtime == mtime => {
                    if k.missing {
                        back.push(k.id);
                    }
                }
                k => {
                    if broken.get(&path) == Some(&(size, mtime)) {
                        st.unreadable += 1;
                    } else {
                        jobs.push(Job { path: e.path().to_owned(), size, mtime, id: k.map(|k| k.id) });
                    }
                }
            }
            seen.insert(path);
            if last.elapsed().as_millis() > 150 {
                last = Instant::now();
                progress(st);
            }
        }

        let gone: Vec<i64> = known
            .iter()
            .filter(|(p, k)| {
                !k.missing && !seen.contains(*p) && !unreadable_dirs.iter().any(|d| p.starts_with(d.as_str()))
            })
            .map(|(_, k)| k.id)
            .collect();
        st.removed += gone.len();
        {
            // Rows are kept, so favourites and playlists survive if the
            // files return or turn up somewhere else.
            let mut c = self.write.lock();
            let tx = c.transaction()?;
            {
                let mut s = tx.prepare("UPDATE tracks SET missing=? WHERE id=?")?;
                for id in &gone {
                    s.execute([1, *id])?;
                }
                for id in &back {
                    s.execute([0, *id])?;
                }
                let mut s = tx.prepare("DELETE FROM problems WHERE path=?")?;
                for p in broken.keys().filter(|p| !seen.contains(*p)) {
                    s.execute([p])?;
                }
            }
            tx.commit()?;
        }

        st.to_read += jobs.len();
        progress(st);
        let (tx, rx) = crossbeam_channel::bounded::<Parsed>(256);
        std::thread::scope(|scope| -> Result<()> {
            scope.spawn(move || {
                pool.install(|| {
                    jobs.into_par_iter().for_each_with(tx, |tx, job| {
                        if self.cancel.load(Ordering::Acquire) {
                            return;
                        }
                        // A malformed file must not take the scan down.
                        let r = std::panic::catch_unwind(AssertUnwindSafe(|| self.read_file(&job.path)))
                            .unwrap_or_else(|_| Err(anyhow::anyhow!("The file's tags are malformed")));
                        let _ = tx.send((job, r));
                    });
                });
            });
            let mut batch = Vec::with_capacity(200);
            loop {
                let item = rx.recv();
                let end = item.is_err();
                batch.extend(item);
                if batch.len() >= 200 || end || last.elapsed().as_millis() > 400 {
                    last = Instant::now();
                    let mut c = self.write.lock();
                    let tx = c.transaction()?;
                    for p in batch.drain(..) {
                        store(&tx, root, p, st)?;
                    }
                    tx.commit()?;
                    drop(c);
                    progress(st);
                }
                if end {
                    return Ok(());
                }
            }
        })
    }

    fn read_file(&self, path: &Path) -> Result<(Meta, Option<Art>)> {
        let mut m = tags::read(path)?;
        let art = m
            .picture
            .take()
            .and_then(|p| self.art.store(&p).map_err(|e| log::warn!("artwork in {}: {e}", path.display())).ok())
            .or_else(|| {
                let dir = path.parent()?;
                self.art.folder(dir).or_else(|| if is_disc(dir) { self.art.folder(dir.parent()?) } else { None })
            });
        Ok((m, art))
    }
}

/// "CD1", "Disc 2" and similar folders belong to the album above them.
fn is_disc(dir: &Path) -> bool {
    let n = dir.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    ["cd", "disc", "disk"].iter().any(|p| {
        n.strip_prefix(p).is_some_and(|r| {
            let r = r.trim_start_matches([' ', '-', '_', '.']);
            r.starts_with(|c: char| c.is_ascii_digit())
        })
    })
}

fn artist_id(tx: &Transaction, name: &str) -> Result<i64> {
    let key = norm(name);
    let mut s = tx.prepare_cached("SELECT id FROM artists WHERE key=?")?;
    if let Some(id) = s.query_row([&key], |r| r.get(0)).optional()? {
        return Ok(id);
    }
    tx.prepare_cached("INSERT INTO artists(key,name) VALUES(?,?)")?.execute([&key, name])?;
    Ok(tx.last_insert_rowid())
}

fn store(tx: &Transaction, root: i64, (job, parsed): Parsed, st: &mut ScanStatus) -> Result<()> {
    let path = job.path.to_string_lossy();
    st.done += 1;
    let (m, art) = match parsed {
        Ok(x) => x,
        Err(e) => {
            st.unreadable += 1;
            log::warn!("{path}: {e:#}");
            tx.prepare_cached("INSERT OR REPLACE INTO problems VALUES(?,?,?,?,?)")?
                .execute(params![path, root, job.size, job.mtime, format!("{e:#}")])?;
            if let Some(id) = job.id {
                tx.execute("UPDATE tracks SET missing=1 WHERE id=?", [id])?;
            }
            return Ok(());
        }
    };
    tx.prepare_cached("DELETE FROM problems WHERE path=?")?.execute([&path])?;

    let artist = artist_id(tx, primary_artist(&m.artist))?;
    let album_id = if m.album.is_empty() {
        None
    } else {
        // With an album artist, same-named albums by others stay apart.
        // Without one, tracks are grouped by the folder they share.
        let owner = match &m.album_artist {
            Some(a) => format!("a:{}", norm(primary_artist(a))),
            None if m.compilation => "various".into(),
            None => {
                let dir = job.path.parent().unwrap_or(Path::new(""));
                let dir = if is_disc(dir) { dir.parent().unwrap_or(dir) } else { dir };
                format!("d:{}", dir.to_string_lossy().to_lowercase())
            }
        };
        let key = format!("{}\u{1}{owner}", norm(&m.album));
        tx.prepare_cached("INSERT INTO albums(key,title,norm,added_at) VALUES(?,?,?,?) ON CONFLICT(key) DO NOTHING")?
            .execute(params![key, m.album, norm(&m.album), now()])?;
        let id: i64 = tx.prepare_cached("SELECT id FROM albums WHERE key=?")?.query_row([key], |r| r.get(0))?;
        Some(id)
    };

    // The same audio under a new path is a moved file, not a new track.
    let mut id = job.id;
    if id.is_none() {
        if let Some(md5) = &m.audio_md5 {
            id = tx
                .prepare_cached("SELECT id FROM tracks WHERE audio_md5=? AND missing=1 LIMIT 1")?
                .query_row([md5], |r| r.get(0))
                .optional()?;
        }
    }
    if id.is_none() {
        id = tx
            .prepare_cached(
                "SELECT id FROM tracks WHERE size=? AND missing=1 AND title_norm=? AND artist_id=? AND abs(duration-?)<0.01 LIMIT 1",
            )?
            .query_row(params![job.size, norm(&m.title), artist, m.duration], |r| r.get(0))
            .optional()?;
    }
    let (hash, color) = art.map_or((None, None), |a| (Some(a.hash), Some(a.color)));
    let values = params![
        path, root, job.size, job.mtime, m.title, norm(&m.title), m.artist, artist, m.album, album_id,
        m.album_artist, m.compilation, m.track_no, m.disc_no, m.year, m.genre, m.duration, m.codec,
        m.lossless, m.sample_rate, m.bits, m.channels, m.bitrate, m.audio_md5, hash, color,
        id.unwrap_or_else(now),
    ];
    if id.is_some() {
        st.updated += 1;
        tx.prepare_cached(
            "UPDATE tracks SET path=?1,root_id=?2,size=?3,mtime=?4,missing=0,title=?5,title_norm=?6,artist=?7,
             artist_id=?8,album=?9,album_id=?10,album_artist=?11,compilation=?12,track_no=?13,disc_no=?14,
             year=?15,genre=?16,duration=?17,codec=?18,lossless=?19,sample_rate=?20,bits=?21,channels=?22,
             bitrate=?23,audio_md5=?24,art=?25,color=?26 WHERE id=?27",
        )?
        .execute(values)?;
    } else {
        st.added += 1;
        tx.prepare_cached(
            "INSERT INTO tracks(path,root_id,size,mtime,title,title_norm,artist,artist_id,album,album_id,
             album_artist,compilation,track_no,disc_no,year,genre,duration,codec,lossless,sample_rate,bits,
             channels,bitrate,audio_md5,art,color,added_at)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24,?25,?26,?27)",
        )?
        .execute(values)?;
    }
    Ok(())
}

/// Recomputes what albums inherit from their tracks and drops empty ones.
pub(crate) fn refresh_albums(tx: &Connection) -> Result<()> {
    let various = "Various Artists";
    tx.execute("INSERT OR IGNORE INTO artists(key,name) VALUES(?,?)", [norm(various), various.into()])?;
    tx.execute_batch(
        "UPDATE albums SET tracks=a.n, duration=a.d, year=a.y, added_at=a.t, quality=a.q,
           artist=COALESCE(a.aa, CASE WHEN a.na=1 THEN (SELECT name FROM artists WHERE id=a.ai) ELSE 'Various Artists' END)
         FROM (SELECT album_id, COUNT(*) n, SUM(duration) d, MIN(year) y, MIN(added_at) t,
                 MAX(album_artist) aa, COUNT(DISTINCT artist_id) na, MIN(artist_id) ai,
                 CASE WHEN MIN(lossless)=0 THEN NULL
                      WHEN MIN(COALESCE(bits,16))>16 OR MIN(sample_rate)>48000
                      THEN MIN(COALESCE(bits,16))||'/'||MIN(sample_rate) ELSE 'lossless' END q
               FROM tracks WHERE missing=0 AND album_id IS NOT NULL GROUP BY album_id) a
         WHERE albums.id=a.album_id;
         UPDATE albums SET tracks=0 WHERE id NOT IN (SELECT album_id FROM tracks WHERE missing=0 AND album_id IS NOT NULL);
         UPDATE albums SET art=t.art, color=t.color
         FROM (SELECT album_id, art, color, ROW_NUMBER() OVER (PARTITION BY album_id
                 ORDER BY COALESCE(disc_no,1), COALESCE(track_no,999), id) rn
               FROM tracks WHERE missing=0 AND art IS NOT NULL) t
         WHERE albums.id=t.album_id AND t.rn=1;
         DELETE FROM albums WHERE id NOT IN (SELECT album_id FROM tracks WHERE album_id IS NOT NULL);",
    )?;
    let names: Vec<(i64, String)> = tx
        .prepare("SELECT id, artist FROM albums WHERE tracks>0")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut find = tx.prepare("SELECT id FROM artists WHERE key=?")?;
    let mut add = tx.prepare("INSERT INTO artists(key,name) VALUES(?,?)")?;
    let mut set = tx.prepare("UPDATE albums SET artist_id=?1 WHERE id=?2 AND artist_id IS NOT ?1")?;
    for (album, name) in names {
        let name = primary_artist(&name);
        let key = norm(name);
        let id: i64 = match find.query_row([&key], |r| r.get(0)).optional()? {
            Some(id) => id,
            None => {
                add.execute([&key, name])?;
                tx.last_insert_rowid()
            }
        };
        set.execute([id, album])?;
    }
    tx.execute_batch(
        "DELETE FROM artists WHERE id NOT IN (SELECT artist_id FROM tracks)
         AND id NOT IN (SELECT artist_id FROM albums WHERE artist_id IS NOT NULL);",
    )?;
    Ok(())
}

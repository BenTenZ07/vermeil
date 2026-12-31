use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{bail, Result};
use parking_lot::Mutex;
use rusqlite::{params, Connection, OptionalExtension};

use crate::art::ArtCache;

const SCHEMA: &str = r#"
CREATE TABLE roots(id INTEGER PRIMARY KEY, path TEXT NOT NULL UNIQUE, added_at INTEGER NOT NULL);
CREATE TABLE artists(id INTEGER PRIMARY KEY, key TEXT NOT NULL UNIQUE, name TEXT NOT NULL);
CREATE TABLE albums(
  id INTEGER PRIMARY KEY, key TEXT NOT NULL UNIQUE, title TEXT NOT NULL, norm TEXT NOT NULL,
  artist_id INTEGER, artist TEXT NOT NULL DEFAULT '', year INTEGER, art TEXT, color TEXT,
  tracks INTEGER NOT NULL DEFAULT 0, duration REAL NOT NULL DEFAULT 0, added_at INTEGER NOT NULL DEFAULT 0,
  quality TEXT);
CREATE INDEX albums_artist ON albums(artist_id);
CREATE TABLE tracks(
  id INTEGER PRIMARY KEY, path TEXT NOT NULL UNIQUE, root_id INTEGER NOT NULL, size INTEGER NOT NULL,
  mtime INTEGER NOT NULL, missing INTEGER NOT NULL DEFAULT 0,
  title TEXT NOT NULL, title_norm TEXT NOT NULL, artist TEXT NOT NULL, artist_id INTEGER NOT NULL,
  album TEXT NOT NULL, album_id INTEGER, album_artist TEXT, compilation INTEGER NOT NULL DEFAULT 0,
  track_no INTEGER, disc_no INTEGER, year INTEGER, genre TEXT, duration REAL NOT NULL,
  codec TEXT NOT NULL, lossless INTEGER NOT NULL, sample_rate INTEGER NOT NULL, bits INTEGER,
  channels INTEGER NOT NULL, bitrate INTEGER NOT NULL, audio_md5 TEXT, art TEXT, color TEXT,
  added_at INTEGER NOT NULL, favorite_at INTEGER, play_count INTEGER NOT NULL DEFAULT 0, last_played INTEGER);
CREATE INDEX tracks_album ON tracks(album_id);
CREATE INDEX tracks_artist ON tracks(artist_id);
CREATE INDEX tracks_md5 ON tracks(audio_md5) WHERE audio_md5 IS NOT NULL;
CREATE INDEX tracks_size ON tracks(size) WHERE missing=1;
CREATE INDEX tracks_title ON tracks(title_norm);
CREATE INDEX tracks_fav ON tracks(favorite_at) WHERE favorite_at IS NOT NULL;
CREATE TABLE problems(path TEXT PRIMARY KEY, root_id INTEGER NOT NULL, size INTEGER, mtime INTEGER, reason TEXT NOT NULL);
CREATE TABLE playlists(id INTEGER PRIMARY KEY, name TEXT NOT NULL, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);
CREATE TABLE playlist_tracks(
  id INTEGER PRIMARY KEY, playlist_id INTEGER NOT NULL REFERENCES playlists(id) ON DELETE CASCADE,
  track_id INTEGER NOT NULL REFERENCES tracks(id) ON DELETE CASCADE, pos INTEGER NOT NULL);
CREATE INDEX pt_list ON playlist_tracks(playlist_id, pos);
CREATE TABLE plays(id INTEGER PRIMARY KEY, track_id INTEGER NOT NULL REFERENCES tracks(id) ON DELETE CASCADE,
  at INTEGER NOT NULL, seconds REAL NOT NULL);
CREATE INDEX plays_at ON plays(at);
CREATE TABLE settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE VIRTUAL TABLE search USING fts5(title, artist, album, content='tracks', content_rowid='id',
  tokenize="unicode61 remove_diacritics 2", prefix='2 3');
CREATE TRIGGER t_ai AFTER INSERT ON tracks BEGIN
  INSERT INTO search(rowid,title,artist,album) VALUES(new.id,new.title,new.artist,new.album); END;
CREATE TRIGGER t_ad AFTER DELETE ON tracks BEGIN
  INSERT INTO search(search,rowid,title,artist,album) VALUES('delete',old.id,old.title,old.artist,old.album); END;
CREATE TRIGGER t_au AFTER UPDATE OF title,artist,album ON tracks BEGIN
  INSERT INTO search(search,rowid,title,artist,album) VALUES('delete',old.id,old.title,old.artist,old.album);
  INSERT INTO search(rowid,title,artist,album) VALUES(new.id,new.title,new.artist,new.album); END;
"#;

pub struct Library {
    pub(crate) write: Mutex<Connection>,
    /// Separate reader, so browsing never waits for a scan to commit.
    pub(crate) read: Mutex<Connection>,
    pub(crate) art: ArtCache,
    pub(crate) art_dir: PathBuf,
    pub(crate) scanning: Mutex<()>,
    pub(crate) cancel: AtomicBool,
}

pub(crate) fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

fn connect(path: &Path) -> Result<Connection> {
    let c = Connection::open(path)?;
    c.busy_timeout(std::time::Duration::from_secs(10))?;
    c.execute_batch(
        "PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA foreign_keys=ON;
         PRAGMA temp_store=MEMORY; PRAGMA cache_size=-32000;",
    )?;
    Ok(c)
}

#[derive(serde::Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Root {
    pub id: i64,
    pub path: String,
    pub tracks: i64,
    pub available: bool,
}

impl Library {
    pub fn open(dir: &Path) -> Result<Self> {
        std::fs::create_dir_all(dir)?;
        let file = dir.join("library.db");
        let mut w = connect(&file)?;
        let v: i64 = w.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        match v {
            0 => {
                let tx = w.transaction()?;
                tx.execute_batch(SCHEMA)?;
                tx.execute_batch("PRAGMA user_version=1")?;
                tx.commit()?;
            }
            1 => {}
            _ => bail!("This library was created by a newer version of Vermeil."),
        }
        let art_dir = dir.join("artwork");
        Ok(Self {
            read: Mutex::new(connect(&file)?),
            write: Mutex::new(w),
            art: ArtCache::new(art_dir.clone())?,
            art_dir,
            scanning: Mutex::new(()),
            cancel: AtomicBool::new(false),
        })
    }

    pub fn art_dir(&self) -> &Path {
        &self.art_dir
    }

    pub fn setting(&self, key: &str) -> Option<String> {
        self.read
            .lock()
            .query_row("SELECT value FROM settings WHERE key=?", [key], |r| r.get(0))
            .optional()
            .ok()
            .flatten()
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.write.lock().execute(
            "INSERT INTO settings VALUES(?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            [key, value],
        )?;
        Ok(())
    }

    pub fn roots(&self) -> Result<Vec<Root>> {
        let c = self.read.lock();
        let mut s = c.prepare(
            "SELECT id, path, (SELECT COUNT(*) FROM tracks WHERE root_id=roots.id AND missing=0) FROM roots ORDER BY path",
        )?;
        let v = s
            .query_map([], |r| {
                let path: String = r.get(1)?;
                Ok(Root { id: r.get(0)?, available: Path::new(&path).is_dir(), path, tracks: r.get(2)? })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(v)
    }

    pub fn add_root(&self, path: &Path) -> Result<i64> {
        if !path.is_dir() {
            bail!("{} isn't a folder", path.display());
        }
        for r in self.roots()? {
            let have = Path::new(&r.path);
            if path == have {
                return Ok(r.id);
            }
            if path.starts_with(have) {
                bail!("{} is already included through {}", path.display(), r.path);
            }
            if have.starts_with(path) {
                bail!("{} contains {}, which is already added. Remove that folder first.", path.display(), r.path);
            }
        }
        let c = self.write.lock();
        c.execute("INSERT INTO roots(path, added_at) VALUES(?,?)", params![path.to_string_lossy(), now()])?;
        Ok(c.last_insert_rowid())
    }

    /// Forgets a folder. The music files themselves are left alone.
    pub fn remove_root(&self, id: i64) -> Result<()> {
        self.cancel_scan();
        let _idle = self.scanning.lock();
        let mut c = self.write.lock();
        let tx = c.transaction()?;
        tx.execute("DELETE FROM tracks WHERE root_id=?", [id])?;
        tx.execute("DELETE FROM problems WHERE root_id=?", [id])?;
        tx.execute("DELETE FROM roots WHERE id=?", [id])?;
        crate::scan::refresh_albums(&tx)?;
        tx.commit()?;
        Ok(())
    }
}

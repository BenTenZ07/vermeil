use std::path::PathBuf;

use anyhow::{bail, Result};
use rusqlite::{params, params_from_iter, types::Value, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};

use crate::db::{now, Library};
use crate::text::norm;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Track {
    pub id: i64,
    pub title: String,
    pub artist: String,
    pub artist_id: i64,
    pub album: String,
    pub album_id: Option<i64>,
    pub track_no: Option<u32>,
    pub disc_no: Option<u32>,
    pub year: Option<u32>,
    pub genre: Option<String>,
    pub duration: f64,
    pub codec: String,
    pub lossless: bool,
    pub sample_rate: u32,
    pub bits: Option<u32>,
    pub channels: u32,
    pub bitrate: u32,
    pub art: Option<String>,
    pub color: Option<String>,
    pub favorite: bool,
    pub missing: bool,
    pub path: String,
    pub play_count: u32,
    pub added_at: i64,
}

const TRACK: &str = "t.id,t.title,t.artist,t.artist_id,t.album,t.album_id,t.track_no,t.disc_no,t.year,t.genre,
  t.duration,t.codec,t.lossless,t.sample_rate,t.bits,t.channels,t.bitrate,t.art,t.color,
  t.favorite_at IS NOT NULL,t.missing,t.path,t.play_count,t.added_at";

fn track(r: &Row) -> rusqlite::Result<Track> {
    Ok(Track {
        id: r.get(0)?,
        title: r.get(1)?,
        artist: r.get(2)?,
        artist_id: r.get(3)?,
        album: r.get(4)?,
        album_id: r.get(5)?,
        track_no: r.get(6)?,
        disc_no: r.get(7)?,
        year: r.get(8)?,
        genre: r.get(9)?,
        duration: r.get(10)?,
        codec: r.get(11)?,
        lossless: r.get(12)?,
        sample_rate: r.get(13)?,
        bits: r.get(14)?,
        channels: r.get(15)?,
        bitrate: r.get(16)?,
        art: r.get(17)?,
        color: r.get(18)?,
        favorite: r.get(19)?,
        missing: r.get(20)?,
        path: r.get(21)?,
        play_count: r.get(22)?,
        added_at: r.get(23)?,
    })
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Album {
    pub id: i64,
    pub title: String,
    pub artist: String,
    pub artist_id: Option<i64>,
    pub year: Option<u32>,
    pub art: Option<String>,
    pub color: Option<String>,
    pub tracks: u32,
    pub duration: f64,
    /// `None` when lossy, `lossless`, or `bits/rate` for high resolution.
    pub quality: Option<String>,
}

const ALBUM: &str = "a.id,a.title,a.artist,a.artist_id,a.year,a.art,a.color,a.tracks,a.duration,a.quality";

fn album(r: &Row) -> rusqlite::Result<Album> {
    Ok(Album {
        id: r.get(0)?,
        title: r.get(1)?,
        artist: r.get(2)?,
        artist_id: r.get(3)?,
        year: r.get(4)?,
        art: r.get(5)?,
        color: r.get(6)?,
        tracks: r.get(7)?,
        duration: r.get(8)?,
        quality: r.get(9)?,
    })
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Artist {
    pub id: i64,
    pub name: String,
    pub albums: u32,
    pub tracks: u32,
    pub art: Option<String>,
    pub color: Option<String>,
}

const ARTIST: &str = "SELECT ar.id, ar.name,
   (SELECT COUNT(*) FROM albums WHERE artist_id=ar.id AND tracks>0),
   (SELECT COUNT(*) FROM tracks WHERE artist_id=ar.id AND missing=0) n,
   COALESCE((SELECT art FROM albums WHERE artist_id=ar.id AND art IS NOT NULL AND tracks>0 ORDER BY year DESC LIMIT 1),
            (SELECT art FROM tracks WHERE artist_id=ar.id AND art IS NOT NULL AND missing=0 LIMIT 1)),
   COALESCE((SELECT color FROM albums WHERE artist_id=ar.id AND art IS NOT NULL AND tracks>0 ORDER BY year DESC LIMIT 1),
            (SELECT color FROM tracks WHERE artist_id=ar.id AND art IS NOT NULL AND missing=0 LIMIT 1))
   FROM artists ar";

fn artist(r: &Row) -> rusqlite::Result<Artist> {
    Ok(Artist {
        id: r.get(0)?,
        name: r.get(1)?,
        albums: r.get(2)?,
        tracks: r.get(3)?,
        art: r.get(4)?,
        color: r.get(5)?,
    })
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Playlist {
    pub id: i64,
    pub name: String,
    pub tracks: u32,
    pub duration: f64,
    /// Up to four covers for a mosaic.
    pub arts: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    pub tracks: i64,
    pub albums: i64,
    pub artists: i64,
    pub favorites: i64,
    pub duration: f64,
    pub bytes: i64,
    pub lossless: i64,
    pub hires: i64,
    pub unreadable: i64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Problem {
    pub path: String,
    pub reason: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateGroup {
    /// The decoded audio is the same bit for bit, not just similarly tagged.
    pub identical: bool,
    pub tracks: Vec<Track>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResult {
    pub tracks: Vec<Track>,
    pub albums: Vec<Album>,
    pub artists: Vec<Artist>,
    pub playlists: Vec<Playlist>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Home {
    pub recent: Vec<Album>,
    pub added: Vec<Album>,
    pub most_played: Vec<Album>,
    pub hires: Vec<Album>,
}

/// How to order and narrow a list of tracks.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct View {
    /// title, artist, album, added, duration, plays, quality; empty = natural.
    pub sort: String,
    pub desc: bool,
    /// all, lossless, hires, lossy.
    pub quality: String,
    pub text: String,
}

fn fts(q: &str) -> Option<String> {
    let words: Vec<_> = q
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| format!("\"{w}\"*"))
        .collect();
    (!words.is_empty()).then(|| words.join(" "))
}

const HIRES: &str = "t.lossless=1 AND (COALESCE(t.bits,16)>16 OR t.sample_rate>48000)";
const ALBUM_ORDER: &str = "COALESCE(t.disc_no,1), COALESCE(t.track_no,9999), t.title_norm";

impl Library {
    /// Resolves a set such as `songs`, `album:3`, `artist:4`, `playlist:5`,
    /// `favorites`, `history`, `search` or `tracks:1,2,3` to track ids in display order.
    pub fn track_ids(&self, set: &str, view: &View) -> Result<Vec<i64>> {
        let (kind, arg) = set.split_once(':').unwrap_or((set, ""));
        if kind == "tracks" {
            return Ok(arg.split(',').filter_map(|x| x.parse().ok()).collect());
        }
        let id = || arg.parse::<i64>().map(Value::from);
        let mut args: Vec<Value> = vec![];
        let (from, mut cond, natural) = match kind {
            "songs" | "search" => ("tracks t", "t.missing=0".to_string(), "t.title_norm".to_string()),
            "album" => {
                args.push(id()?);
                ("tracks t", "t.missing=0 AND t.album_id=?".into(), ALBUM_ORDER.into())
            }
            "artist" => {
                args.push(id()?);
                args.push(id()?);
                (
                    "tracks t LEFT JOIN albums a ON a.id=t.album_id",
                    "t.missing=0 AND (t.artist_id=? OR a.artist_id=?)".into(),
                    format!("COALESCE(a.year,9999) DESC, a.norm, {ALBUM_ORDER}"),
                )
            }
            "playlist" => {
                args.push(id()?);
                ("playlist_tracks p JOIN tracks t ON t.id=p.track_id", "p.playlist_id=?".into(), "p.pos".into())
            }
            "favorites" => (
                "tracks t",
                "t.missing=0 AND t.favorite_at IS NOT NULL".into(),
                "t.favorite_at DESC, t.id DESC".into(),
            ),
            "history" => (
                "tracks t",
                "t.missing=0 AND t.last_played IS NOT NULL".into(),
                "t.last_played DESC, t.id DESC".into(),
            ),
            "track" => {
                args.push(id()?);
                ("tracks t", "t.id=?".into(), "t.id".into())
            }
            _ => bail!("Unknown list: {set}"),
        };
        match view.quality.as_str() {
            "lossless" => cond += " AND t.lossless=1",
            "hires" => cond += &format!(" AND {HIRES}"),
            "lossy" => cond += " AND t.lossless=0",
            _ => {}
        }
        if !view.text.trim().is_empty() {
            match fts(&view.text) {
                Some(q) => {
                    cond += " AND t.id IN (SELECT rowid FROM search WHERE search MATCH ?)";
                    args.push(q.into());
                }
                None => return Ok(vec![]),
            }
        } else if kind == "search" {
            return Ok(vec![]);
        }
        let d = if view.desc { "DESC" } else { "ASC" };
        let order = match view.sort.as_str() {
            "title" => format!("t.title_norm {d}"),
            "artist" => format!("t.artist COLLATE NOCASE {d}, t.album COLLATE NOCASE, {ALBUM_ORDER}"),
            "album" => format!("t.album COLLATE NOCASE {d}, t.album_id, {ALBUM_ORDER}"),
            "added" => format!("t.added_at {d}, t.album COLLATE NOCASE, {ALBUM_ORDER}"),
            "duration" => format!("t.duration {d}"),
            "plays" => format!("t.play_count {d}, t.title_norm"),
            "quality" => format!("t.lossless {d}, t.sample_rate {d}, COALESCE(t.bits,0) {d}, t.bitrate {d}, t.title_norm"),
            _ => natural,
        };
        let c = self.read.lock();
        let mut s = c.prepare(&format!("SELECT t.id FROM {from} WHERE {cond} ORDER BY {order}"))?;
        let v = s.query_map(params_from_iter(args), |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        Ok(v)
    }

    /// Rows for the given ids, in that order. Unknown ids are left out.
    pub fn tracks(&self, ids: &[i64]) -> Result<Vec<Track>> {
        let c = self.read.lock();
        let mut s = c.prepare_cached(&format!("SELECT {TRACK} FROM tracks t WHERE t.id=?"))?;
        let mut out = Vec::with_capacity(ids.len());
        for id in ids {
            if let Some(t) = s.query_row([id], track).optional()? {
                out.push(t);
            }
        }
        Ok(out)
    }

    pub fn track_path(&self, id: i64) -> Option<PathBuf> {
        self.read
            .lock()
            .prepare_cached("SELECT path FROM tracks WHERE id=?")
            .ok()?
            .query_row([id], |r| r.get::<_, String>(0))
            .ok()
            .map(PathBuf::from)
    }

    fn album_list(&self, tail: &str, args: &[&dyn rusqlite::ToSql]) -> Result<Vec<Album>> {
        let c = self.read.lock();
        let mut s = c.prepare_cached(&format!("SELECT {ALBUM} FROM albums a {tail}"))?;
        let v = s.query_map(args, album)?.collect::<rusqlite::Result<_>>()?;
        Ok(v)
    }

    pub fn albums(&self, sort: &str, desc: bool) -> Result<Vec<Album>> {
        let d = if desc { "DESC" } else { "ASC" };
        let order = match sort {
            "artist" => format!("a.artist COLLATE NOCASE {d}, a.year, a.norm"),
            "year" => format!("a.year IS NULL, a.year {d}, a.norm"),
            "added" => format!("a.added_at {d}, a.id {d}"),
            _ => format!("a.norm {d}"),
        };
        self.album_list(&format!("WHERE a.tracks>0 ORDER BY {order}"), &[])
    }

    pub fn album(&self, id: i64) -> Result<Option<Album>> {
        Ok(self.album_list("WHERE a.id=?", &[&id])?.pop())
    }

    pub fn artist_albums(&self, id: i64) -> Result<Vec<Album>> {
        self.album_list("WHERE a.tracks>0 AND a.artist_id=? ORDER BY a.year DESC, a.norm", &[&id])
    }

    /// Albums by others that this artist appears on.
    pub fn appears_on(&self, id: i64) -> Result<Vec<Album>> {
        self.album_list(
            "WHERE a.tracks>0 AND a.artist_id IS NOT ?1 AND a.id IN
             (SELECT album_id FROM tracks WHERE artist_id=?1 AND missing=0) ORDER BY a.year DESC, a.norm",
            &[&id],
        )
    }

    pub fn artists(&self) -> Result<Vec<Artist>> {
        let c = self.read.lock();
        let mut s = c.prepare_cached(&format!("{ARTIST} WHERE n>0 OR ar.id IN (SELECT artist_id FROM albums WHERE tracks>0) ORDER BY ar.key"))?;
        let v = s.query_map([], artist)?.collect::<rusqlite::Result<_>>()?;
        Ok(v)
    }

    pub fn artist(&self, id: i64) -> Result<Option<Artist>> {
        Ok(self.read.lock().query_row(&format!("{ARTIST} WHERE ar.id=?"), [id], artist).optional()?)
    }

    pub fn artist_top(&self, id: i64) -> Result<Vec<Track>> {
        let c = self.read.lock();
        let mut s = c.prepare_cached(&format!(
            "SELECT {TRACK} FROM tracks t WHERE t.artist_id=? AND t.missing=0 AND t.play_count>0
             ORDER BY t.play_count DESC, t.last_played DESC LIMIT 5"
        ))?;
        let v = s.query_map([id], track)?.collect::<rusqlite::Result<_>>()?;
        Ok(v)
    }

    pub fn home(&self) -> Result<Home> {
        let played = "JOIN (SELECT album_id, MAX(last_played) lp, SUM(play_count) pc FROM tracks
                      WHERE missing=0 AND last_played IS NOT NULL GROUP BY album_id) x ON x.album_id=a.id
                      WHERE a.tracks>0 ORDER BY";
        Ok(Home {
            recent: self.album_list(&format!("{played} x.lp DESC LIMIT 12"), &[])?,
            added: self.album_list("WHERE a.tracks>0 ORDER BY a.added_at DESC, a.id DESC LIMIT 24", &[])?,
            most_played: self.album_list(&format!("{played} x.pc DESC, x.lp DESC LIMIT 12"), &[])?,
            hires: self.album_list(
                "WHERE a.tracks>0 AND a.quality LIKE '%/%' ORDER BY a.added_at DESC, a.id DESC LIMIT 24",
                &[],
            )?,
        })
    }

    pub fn search(&self, q: &str) -> Result<SearchResult> {
        let mut r = SearchResult { tracks: vec![], albums: vec![], artists: vec![], playlists: vec![] };
        let key = norm(q);
        if key.is_empty() {
            return Ok(r);
        }
        let (any, start) = (format!("%{key}%"), format!("{key}%"));
        if let Some(f) = fts(q) {
            let c = self.read.lock();
            let mut s = c.prepare_cached(&format!(
                "SELECT {TRACK} FROM search s JOIN tracks t ON t.id=s.rowid WHERE search MATCH ?1 AND t.missing=0
                 ORDER BY t.title_norm LIKE ?2 DESC, bm25(search, 4.0, 2.0, 1.0), t.play_count DESC LIMIT 30"
            ))?;
            r.tracks = s.query_map([&f, &start], track)?.collect::<rusqlite::Result<_>>()?;
        }
        r.albums = self.album_list(
            "LEFT JOIN artists ar ON ar.id=a.artist_id WHERE a.tracks>0 AND (a.norm LIKE ?1 OR ar.key LIKE ?1)
             ORDER BY a.norm LIKE ?2 DESC, ar.key LIKE ?2 DESC, a.year DESC LIMIT 24",
            &[&any, &start],
        )?;
        {
            let c = self.read.lock();
            let mut s = c.prepare_cached(&format!("{ARTIST} WHERE ar.key LIKE ?1 ORDER BY ar.key LIKE ?2 DESC, n DESC LIMIT 12"))?;
            r.artists = s.query_map([&any, &start], artist)?.collect::<rusqlite::Result<_>>()?;
        }
        r.playlists = self.playlists()?.into_iter().filter(|p| norm(&p.name).contains(&key)).collect();
        Ok(r)
    }

    pub fn stats(&self) -> Result<Stats> {
        let c = self.read.lock();
        Ok(c.query_row(
            &format!(
                "SELECT COUNT(*), COALESCE(SUM(t.duration),0), COALESCE(SUM(t.size),0), COALESCE(SUM(t.lossless),0),
                 COALESCE(SUM({HIRES}),0), COUNT(t.favorite_at),
                 (SELECT COUNT(*) FROM albums WHERE tracks>0),
                 (SELECT COUNT(DISTINCT artist_id) FROM tracks WHERE missing=0), (SELECT COUNT(*) FROM problems)
                 FROM tracks t WHERE t.missing=0"
            ),
            [],
            |r| {
                Ok(Stats {
                    tracks: r.get(0)?,
                    duration: r.get(1)?,
                    bytes: r.get(2)?,
                    lossless: r.get(3)?,
                    hires: r.get(4)?,
                    favorites: r.get(5)?,
                    albums: r.get(6)?,
                    artists: r.get(7)?,
                    unreadable: r.get(8)?,
                })
            },
        )?)
    }

    pub fn problems(&self) -> Result<Vec<Problem>> {
        let c = self.read.lock();
        let mut s = c.prepare("SELECT path, reason FROM problems ORDER BY path LIMIT 500")?;
        let v = s
            .query_map([], |r| Ok(Problem { path: r.get(0)?, reason: r.get(1)? }))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(v)
    }

    pub fn duplicates(&self) -> Result<Vec<DuplicateGroup>> {
        let c = self.read.lock();
        let mut out = Vec::new();
        let mut taken = std::collections::HashSet::new();
        let mut s = c.prepare(&format!(
            "SELECT {TRACK}, t.audio_md5 FROM tracks t WHERE t.missing=0 AND t.audio_md5 IN
             (SELECT audio_md5 FROM tracks WHERE missing=0 AND audio_md5 IS NOT NULL GROUP BY audio_md5 HAVING COUNT(*)>1)
             ORDER BY t.audio_md5, t.path"
        ))?;
        let mut last = String::new();
        let mut rows = s.query([])?;
        while let Some(r) = rows.next()? {
            let (t, md5): (Track, String) = (track(r)?, r.get(24)?);
            taken.insert(t.id);
            if md5 != last {
                out.push(DuplicateGroup { identical: true, tracks: vec![] });
                last = md5;
            }
            out.last_mut().unwrap().tracks.push(t);
        }
        // Same song by tags and length, e.g. an MP3 next to its FLAC. Copies
        // inside one album (reprises, hidden tracks) don't count.
        let mut s = c.prepare(&format!(
            "SELECT {TRACK} FROM tracks t JOIN (SELECT title_norm tn, artist_id ai FROM tracks WHERE missing=0
             GROUP BY 1,2 HAVING COUNT(*)>1) d ON d.tn=t.title_norm AND d.ai=t.artist_id
             WHERE t.missing=0 ORDER BY t.title_norm, t.artist_id, t.duration"
        ))?;
        let all: Vec<Track> = s.query_map([], track)?.collect::<rusqlite::Result<_>>()?;
        let mut group: Vec<Track> = vec![];
        let mut close = |g: &mut Vec<Track>| {
            let fresh = g.iter().any(|t| !taken.contains(&t.id));
            if g.len() > 1 && fresh {
                out.push(DuplicateGroup { identical: false, tracks: std::mem::take(g) });
            }
            g.clear();
        };
        for t in all {
            let joins = group.last().is_some_and(|p| {
                norm(&p.title) == norm(&t.title) && p.artist_id == t.artist_id && (p.duration - t.duration).abs() < 2.0
            });
            if !joins {
                close(&mut group);
            }
            group.push(t);
        }
        close(&mut group);
        Ok(out)
    }

    pub fn set_favorite(&self, ids: &[i64], on: bool) -> Result<()> {
        let mut c = self.write.lock();
        let tx = c.transaction()?;
        for id in ids {
            tx.execute(
                "UPDATE tracks SET favorite_at=CASE WHEN ?1 THEN COALESCE(favorite_at,?2) END WHERE id=?3",
                params![on, now(), id],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn record_play(&self, id: i64, seconds: f64) -> Result<()> {
        let mut c = self.write.lock();
        let tx = c.transaction()?;
        let n = tx.execute("UPDATE tracks SET play_count=play_count+1, last_played=? WHERE id=?", params![now(), id])?;
        if n > 0 {
            tx.execute("INSERT INTO plays(track_id,at,seconds) VALUES(?,?,?)", params![id, now(), seconds])?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn clear_history(&self) -> Result<()> {
        self.write.lock().execute_batch("DELETE FROM plays; UPDATE tracks SET play_count=0, last_played=NULL;")?;
        Ok(())
    }

    pub fn playlists(&self) -> Result<Vec<Playlist>> {
        let c = self.read.lock();
        let mut s = c.prepare_cached(
            "SELECT p.id, p.name, COUNT(t.id), COALESCE(SUM(t.duration),0) FROM playlists p
             LEFT JOIN playlist_tracks x ON x.playlist_id=p.id LEFT JOIN tracks t ON t.id=x.track_id
             GROUP BY p.id ORDER BY p.updated_at DESC, p.id DESC",
        )?;
        let mut v: Vec<Playlist> = s
            .query_map([], |r| {
                Ok(Playlist { id: r.get(0)?, name: r.get(1)?, tracks: r.get(2)?, duration: r.get(3)?, arts: vec![] })
            })?
            .collect::<rusqlite::Result<_>>()?;
        let mut s = c.prepare_cached(
            "SELECT t.art FROM playlist_tracks x JOIN tracks t ON t.id=x.track_id
             WHERE x.playlist_id=? AND t.art IS NOT NULL GROUP BY t.art ORDER BY MIN(x.pos) LIMIT 4",
        )?;
        for p in &mut v {
            p.arts = s.query_map([p.id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        }
        Ok(v)
    }

    pub fn create_playlist(&self, name: &str) -> Result<i64> {
        let name = clean_name(name)?;
        let c = self.write.lock();
        c.execute("INSERT INTO playlists(name,created_at,updated_at) VALUES(?1,?2,?2)", params![name, now()])?;
        Ok(c.last_insert_rowid())
    }

    pub fn rename_playlist(&self, id: i64, name: &str) -> Result<()> {
        let name = clean_name(name)?;
        self.write.lock().execute("UPDATE playlists SET name=? WHERE id=?", params![name, id])?;
        Ok(())
    }

    pub fn delete_playlist(&self, id: i64) -> Result<()> {
        self.write.lock().execute("DELETE FROM playlists WHERE id=?", [id])?;
        Ok(())
    }

    pub fn add_to_playlist(&self, id: i64, tracks: &[i64]) -> Result<()> {
        self.edit_playlist(id, |v| v.extend(tracks))
    }

    pub fn remove_from_playlist(&self, id: i64, index: usize) -> Result<()> {
        self.edit_playlist(id, |v| {
            if index < v.len() {
                v.remove(index);
            }
        })
    }

    pub fn move_in_playlist(&self, id: i64, from: usize, to: usize) -> Result<()> {
        self.edit_playlist(id, |v| {
            if from < v.len() {
                let x = v.remove(from);
                v.insert(to.min(v.len()), x);
            }
        })
    }

    fn edit_playlist(&self, id: i64, f: impl FnOnce(&mut Vec<i64>)) -> Result<()> {
        let mut c = self.write.lock();
        let tx = c.transaction()?;
        let mut v: Vec<i64> = playlist_ids(&tx, id)?;
        f(&mut v);
        tx.execute("DELETE FROM playlist_tracks WHERE playlist_id=?", [id])?;
        {
            let mut s = tx.prepare("INSERT INTO playlist_tracks(playlist_id,track_id,pos) VALUES(?,?,?)")?;
            for (i, t) in v.iter().enumerate() {
                s.execute(params![id, t, i as i64])?;
            }
        }
        tx.execute("UPDATE playlists SET updated_at=? WHERE id=?", params![now(), id])?;
        tx.commit()?;
        Ok(())
    }
}

fn playlist_ids(c: &Connection, id: i64) -> Result<Vec<i64>> {
    let mut s = c.prepare("SELECT track_id FROM playlist_tracks WHERE playlist_id=? ORDER BY pos")?;
    let v = s.query_map([id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    Ok(v)
}

fn clean_name(name: &str) -> Result<&str> {
    let n = name.trim();
    if n.is_empty() {
        bail!("Give the playlist a name");
    }
    Ok(n)
}

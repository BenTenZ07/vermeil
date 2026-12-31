use std::path::PathBuf;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::State;
use tauri_plugin_opener::OpenerExt;
use vermeil_audio::output::system_backend;
use vermeil_audio::{DeviceCaps, DeviceInfo, OutputConfig, PlayerState, Repeat};
use vermeil_discovery as discovery;
use vermeil_library::{Album, Artist, DuplicateGroup, Home, Playlist, Problem, SearchResult, Stats, Track, View};

use crate::state::{gain, App};

pub type Res<T> = Result<T, String>;
type S<'a> = State<'a, Arc<App>>;

pub fn fail(e: impl Into<anyhow::Error>) -> String {
    format!("{:#}", e.into())
}

fn done<T>(r: anyhow::Result<T>) -> Res<T> {
    r.map_err(fail)
}

#[tauri::command(async)]
pub fn bootstrap(s: S) -> Res<Value> {
    let (shuffle, repeat) = s.player.queue(|q| (q.shuffle, q.repeat));
    Ok(json!({
        "ui": s.library.setting("ui").and_then(|u| serde_json::from_str::<Value>(&u).ok()),
        "player": s.player.state(),
        "volume": *s.volume.lock(),
        "output": *s.output.lock(),
        "shuffle": shuffle,
        "repeat": repeat,
        "roots": done(s.library.roots())?,
        "scan": *s.scan_status.lock(),
        "version": env!("CARGO_PKG_VERSION"),
    }))
}

#[tauri::command(async)]
pub fn save_ui(s: S, value: Value) -> Res<()> {
    done(s.library.set_setting("ui", &value.to_string()))
}

// ---- playback ----

/// Plays a set of tracks. `index` with `id` starts at that row; without them
/// the set starts from the top, or anywhere when `shuffle` is on.
#[tauri::command(async)]
pub fn play(s: S, set: String, view: View, index: Option<usize>, id: Option<i64>, shuffle: Option<bool>) -> Res<()> {
    let ids = done(s.library.track_ids(&set, &view))?;
    if ids.is_empty() {
        return Err("There's nothing to play here.".into());
    }
    let start = match (index, id) {
        (Some(i), Some(id)) if ids.get(i) == Some(&id) => Some(i),
        (_, Some(id)) => ids.iter().position(|x| *x == id),
        (i, None) => i,
    };
    s.player.play_with(|q| {
        if let Some(on) = shuffle {
            q.shuffle = on;
        }
        q.set_context(set, ids, start);
    });
    Ok(())
}

#[tauri::command]
pub fn transport(s: S, action: String) {
    match action.as_str() {
        "toggle" => s.player.toggle(),
        "play" => s.player.resume(),
        "pause" => s.player.pause(),
        "next" => s.player.next(),
        "previous" => s.player.previous(),
        _ => {}
    }
}

#[tauri::command]
pub fn seek(s: S, seconds: f64) {
    s.player.seek(seconds);
}

#[tauri::command(async)]
pub fn set_volume(s: S, percent: u32, save: bool) -> Res<()> {
    let p = percent.min(100);
    *s.volume.lock() = p;
    s.player.set_gain(gain(p));
    if save {
        done(s.library.set_setting("volume", &p.to_string()))?;
    }
    Ok(())
}

#[tauri::command]
pub fn set_modes(s: S, shuffle: Option<bool>, repeat: Option<Repeat>) {
    s.player.edit_queue(|q| {
        if let Some(x) = shuffle {
            q.set_shuffle(x);
        }
        if let Some(r) = repeat {
            q.repeat = r;
        }
    });
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueView {
    context: String,
    current: Option<Track>,
    manual: Vec<Track>,
    upcoming: Vec<Track>,
    upcoming_total: usize,
    shuffle: bool,
    repeat: Repeat,
}

#[tauri::command(async)]
pub fn queue(s: S) -> Res<QueueView> {
    let (context, cur, manual, up, total, shuffle, repeat) = s.player.queue(|q| {
        (q.context.clone(), q.current(), q.manual(), q.upcoming(100), q.upcoming_len(), q.shuffle, q.repeat)
    });
    Ok(QueueView {
        context,
        current: done(s.library.tracks(&cur.into_iter().collect::<Vec<_>>()))?.pop(),
        manual: done(s.library.tracks(&manual))?,
        upcoming: done(s.library.tracks(&up))?,
        upcoming_total: total,
        shuffle,
        repeat,
    })
}

#[tauri::command(async)]
pub fn queue_add(s: S, set: String, next: bool) -> Res<usize> {
    let ids = done(s.library.track_ids(&set, &View::default()))?;
    let n = ids.len();
    if s.player.queue(|q| q.is_empty()) {
        s.player.play_with(|q| q.set_context(set, ids, Some(0)));
    } else {
        s.player.edit_queue(|q| if next { q.play_next(&ids) } else { q.append(&ids) });
    }
    Ok(n)
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum QueueOp {
    JumpManual { index: usize },
    JumpUpcoming { index: usize },
    RemoveManual { index: usize },
    RemoveUpcoming { index: usize },
    MoveManual { from: usize, to: usize },
    ClearManual,
}

#[tauri::command]
pub fn queue_edit(s: S, op: QueueOp) {
    let p = &s.player;
    match op {
        QueueOp::JumpManual { index } => p.play_with(|q| { q.jump_manual(index); }),
        QueueOp::JumpUpcoming { index } => p.play_with(|q| { q.jump_upcoming(index); }),
        QueueOp::RemoveManual { index } => p.edit_queue(|q| q.remove_manual(index)),
        QueueOp::RemoveUpcoming { index } => p.edit_queue(|q| q.remove_upcoming(index)),
        QueueOp::MoveManual { from, to } => p.edit_queue(|q| q.move_manual(from, to)),
        QueueOp::ClearManual => p.edit_queue(|q| q.clear_manual()),
    }
}

#[tauri::command(async)]
pub fn devices() -> Res<Vec<DeviceInfo>> {
    done(system_backend().devices())
}

#[tauri::command(async)]
pub fn device_caps(id: Option<String>) -> Res<DeviceCaps> {
    done(system_backend().caps(id.as_deref()))
}

#[tauri::command(async)]
pub fn set_output(s: S, config: OutputConfig) -> Res<PlayerState> {
    let config = OutputConfig { buffer_ms: config.buffer_ms.clamp(10, 200), ..config };
    *s.output.lock() = config.clone();
    done(s.library.set_setting("output", &serde_json::to_string(&config).map_err(fail)?))?;
    s.player.set_output(config);
    Ok(s.player.state())
}

// ---- library ----

#[tauri::command(async)]
pub fn track_ids(s: S, set: String, view: View) -> Res<Vec<i64>> {
    done(s.library.track_ids(&set, &view))
}

#[tauri::command(async)]
pub fn tracks(s: S, ids: Vec<i64>) -> Res<Vec<Track>> {
    done(s.library.tracks(&ids))
}

#[tauri::command(async)]
pub fn albums(s: S, sort: String, desc: bool) -> Res<Vec<Album>> {
    done(s.library.albums(&sort, desc))
}

#[tauri::command(async)]
pub fn album(s: S, id: i64) -> Res<Option<Album>> {
    done(s.library.album(id))
}

#[tauri::command(async)]
pub fn artists(s: S) -> Res<Vec<Artist>> {
    done(s.library.artists())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtistPage {
    artist: Artist,
    top: Vec<Track>,
    albums: Vec<Album>,
    appears_on: Vec<Album>,
}

#[tauri::command(async)]
pub fn artist(s: S, id: i64) -> Res<Option<ArtistPage>> {
    let Some(artist) = done(s.library.artist(id))? else { return Ok(None) };
    Ok(Some(ArtistPage {
        artist,
        top: done(s.library.artist_top(id))?,
        albums: done(s.library.artist_albums(id))?,
        appears_on: done(s.library.appears_on(id))?,
    }))
}

#[tauri::command(async)]
pub fn home(s: S) -> Res<Home> {
    done(s.library.home())
}

#[tauri::command(async)]
pub fn search(s: S, text: String) -> Res<SearchResult> {
    done(s.library.search(&text))
}

#[tauri::command(async)]
pub fn stats(s: S) -> Res<Stats> {
    done(s.library.stats())
}

#[tauri::command(async)]
pub fn problems(s: S) -> Res<Vec<Problem>> {
    done(s.library.problems())
}

#[tauri::command(async)]
pub fn duplicates(s: S) -> Res<Vec<DuplicateGroup>> {
    done(s.library.duplicates())
}

#[tauri::command(async)]
pub fn set_favorite(s: S, ids: Vec<i64>, on: bool) -> Res<()> {
    done(s.library.set_favorite(&ids, on))
}

#[tauri::command(async)]
pub fn clear_history(s: S) -> Res<()> {
    done(s.library.clear_history())
}

#[tauri::command(async)]
pub fn playlists(s: S) -> Res<Vec<Playlist>> {
    done(s.library.playlists())
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum PlaylistOp {
    Create { name: String, set: Option<String> },
    Rename { id: i64, name: String },
    Delete { id: i64 },
    Add { id: i64, set: String },
    Remove { id: i64, index: usize },
    Move { id: i64, from: usize, to: usize },
}

#[tauri::command(async)]
pub fn playlist_edit(s: S, op: PlaylistOp) -> Res<i64> {
    let l = &s.library;
    done((|| match op {
        PlaylistOp::Create { name, set } => {
            let ids = set.map(|x| l.track_ids(&x, &View::default())).transpose()?;
            let id = l.create_playlist(&name)?;
            if let Some(ids) = ids {
                l.add_to_playlist(id, &ids)?;
            }
            Ok(id)
        }
        PlaylistOp::Rename { id, name } => l.rename_playlist(id, &name).map(|_| id),
        PlaylistOp::Delete { id } => l.delete_playlist(id).map(|_| id),
        PlaylistOp::Add { id, set } => {
            let ids = l.track_ids(&set, &View::default())?;
            l.add_to_playlist(id, &ids).map(|_| id)
        }
        PlaylistOp::Remove { id, index } => l.remove_from_playlist(id, index).map(|_| id),
        PlaylistOp::Move { id, from, to } => l.move_in_playlist(id, from, to).map(|_| id),
    })())
}

#[tauri::command(async)]
pub fn roots(s: S) -> Res<Vec<vermeil_library::Root>> {
    done(s.library.roots())
}

#[tauri::command(async)]
pub fn add_root(s: S, path: String) -> Res<i64> {
    let id = done(s.library.add_root(&PathBuf::from(path)))?;
    s.sync_watcher();
    s.request_scan(Some(id));
    Ok(id)
}

#[tauri::command(async)]
pub fn remove_root(s: S, id: i64) -> Res<()> {
    done(s.library.remove_root(id))?;
    s.sync_watcher();
    use tauri::Emitter;
    let _ = s.handle.emit("library-changed", ());
    Ok(())
}

#[tauri::command]
pub fn rescan(s: S) {
    s.sync_watcher();
    s.request_scan(None);
}

#[tauri::command]
pub fn cancel_scan(s: S) {
    s.library.cancel_scan();
}

// ---- files and links ----

#[tauri::command(async)]
pub fn reveal(s: S, track: Option<i64>, path: Option<String>) -> Res<()> {
    let p = match (track, path) {
        (Some(id), _) => s.library.track_path(id).ok_or("This track is no longer in the library.")?,
        (None, Some(p)) => PathBuf::from(p),
        _ => return Ok(()),
    };
    if !p.exists() {
        return Err(format!("{} no longer exists.", p.display()));
    }
    s.handle.opener().reveal_item_in_dir(p).map_err(fail)
}

#[tauri::command(async)]
pub fn open_link(s: S, url: String) -> Res<()> {
    if !url.starts_with("https://") && !url.starts_with("http://creativecommons.org/") {
        return Err("Only web links can be opened.".into());
    }
    s.handle.opener().open_url(url, None::<&str>).map_err(fail)
}

#[tauri::command(async)]
pub fn verify_track(s: S, id: i64) -> Res<vermeil_audio::source::Integrity> {
    let p = s.library.track_path(id).ok_or("This track is no longer in the library.")?;
    done(vermeil_audio::source::verify_file(&p))
}

// ---- discovery ----

#[tauri::command(async)]
pub fn discover(section: String, text: String, hires: bool, sort: String, page: u32) -> Res<discovery::FoundPage> {
    done(discovery::search(&section, &text, hires, &sort, page))
}

#[tauri::command(async)]
pub fn discover_item(id: String) -> Res<discovery::Item> {
    done(discovery::item(&id))
}

#[tauri::command(async)]
pub fn import_files(s: S, files: Vec<PathBuf>, root: i64) -> Res<usize> {
    let r = done(s.library.roots())?
        .into_iter()
        .find(|r| r.id == root && r.available)
        .ok_or("That library folder isn't available.")?;
    let n = done(discovery::import(&files, &PathBuf::from(r.path)))?.len();
    s.request_scan(Some(root));
    Ok(n)
}

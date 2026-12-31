use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use serde::Serialize;
use tauri::{Emitter, State};
use vermeil_discovery::{self as discovery, safe_name};

use crate::commands::{fail, Res};
use crate::state::App;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Download {
    pub id: u64,
    pub item: String,
    pub title: String,
    pub creator: String,
    pub image: String,
    pub format: String,
    pub folder: String,
    pub in_library: bool,
    pub bytes: u64,
    pub total: u64,
    pub files_done: usize,
    pub files: usize,
    /// waiting, active, done, failed, cancelled
    pub status: &'static str,
    pub error: Option<String>,
}

#[derive(Default)]
pub struct Downloads {
    list: Mutex<Vec<Download>>,
    cancelled: Mutex<HashSet<u64>>,
    next: AtomicU64,
    /// One transfer at a time, to be gentle with the archive.
    turn: Mutex<()>,
}

impl App {
    fn set_download(&self, id: u64, f: impl FnOnce(&mut Download)) {
        let mut l = self.downloads.list.lock();
        if let Some(d) = l.iter_mut().find(|d| d.id == id) {
            f(d);
        }
        let _ = self.handle.emit("downloads", l.clone());
    }
}

#[tauri::command(async)]
pub fn download_start(state: State<'_, Arc<App>>, item: String, format: String, folder: String) -> Res<u64> {
    let app = state.inner().clone();
    let it = discovery::item(&item).map_err(fail)?;
    if let Some(why) = it.restricted {
        return Err(why);
    }
    let f = it.formats.into_iter().find(|f| f.name == format).ok_or("That format is no longer available.")?;
    let base = PathBuf::from(&folder);
    if !base.is_dir() {
        return Err(format!("{folder} isn't available."));
    }
    let root = app
        .library
        .roots()
        .map_err(fail)?
        .into_iter()
        .find(|r| base.starts_with(&r.path))
        .map(|r| r.id);
    let who = if it.creator.is_empty() { "Unknown artist" } else { &it.creator };
    let dir = base.join(safe_name(who)).join(safe_name(&it.title));
    let id = app.downloads.next.fetch_add(1, Ordering::Relaxed) + 1;
    app.downloads.list.lock().insert(0, Download {
        id,
        item: it.id.clone(),
        title: it.title.clone(),
        creator: it.creator.clone(),
        image: it.image.clone(),
        format: f.name.clone(),
        folder: dir.to_string_lossy().into(),
        in_library: root.is_some(),
        bytes: 0,
        total: f.bytes,
        files_done: 0,
        files: f.files.len(),
        status: "waiting",
        error: None,
    });
    app.set_download(id, |_| {});
    std::thread::spawn(move || {
        let _turn = app.downloads.turn.lock();
        let stop = || app.downloads.cancelled.lock().contains(&id);
        let mut got = 0u64;
        let mut result = Ok(());
        if !stop() {
            app.set_download(id, |d| d.status = "active");
        }
        for file in &f.files {
            if stop() {
                break;
            }
            let mut last = Instant::now();
            let r = discovery::download(&it.id, file, &dir, f.lossless, &mut |n| {
                got += n;
                if last.elapsed() > Duration::from_millis(200) {
                    last = Instant::now();
                    app.set_download(id, |d| d.bytes = got);
                }
                !stop()
            });
            match r {
                Ok(p) => {
                    let year = it.date.as_str();
                    if let Err(e) = vermeil_library::label_download(&p, &file.title, &it.creator, &it.title, file.track, year) {
                        log::warn!("labelling {}: {e:#}", p.display());
                    }
                    app.set_download(id, |d| {
                        d.bytes = got;
                        d.files_done += 1;
                    });
                }
                Err(e) => {
                    result = Err(e);
                    break;
                }
            }
        }
        let cancelled = stop();
        app.set_download(id, |d| match &result {
            _ if cancelled => d.status = "cancelled",
            Ok(()) => d.status = "done",
            Err(e) => {
                d.status = "failed";
                d.error = Some(e.to_string());
            }
        });
        if let (Some(r), false) = (root, cancelled) {
            app.request_scan(Some(r));
        }
    });
    Ok(id)
}

#[tauri::command]
pub fn download_cancel(state: State<'_, Arc<App>>, id: u64) {
    state.downloads.cancelled.lock().insert(id);
    state.set_download(id, |d| {
        if d.status == "waiting" {
            d.status = "cancelled";
        }
    });
}

#[tauri::command]
pub fn downloads(state: State<'_, Arc<App>>) -> Vec<Download> {
    state.downloads.list.lock().clone()
}

#[tauri::command]
pub fn downloads_clear(state: State<'_, Arc<App>>) {
    state.downloads.list.lock().retain(|d| matches!(d.status, "waiting" | "active"));
    state.set_download(0, |_| {});
}

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Result;
use crossbeam_channel::{unbounded, Sender};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use vermeil_audio::output::system_backend;
use vermeil_audio::{Event, OutputConfig, Player, Queue};
use vermeil_library::{Library, ScanStatus, Watcher};

use crate::downloads::Downloads;
use crate::media;

pub struct App {
    pub handle: AppHandle,
    pub library: Arc<Library>,
    pub player: Player,
    pub output: Mutex<OutputConfig>,
    pub volume: Mutex<u32>,
    pub downloads: Downloads,
    pub scan_status: Mutex<ScanStatus>,
    scan_tx: Sender<Option<i64>>,
    watcher: Mutex<Option<Watcher>>,
    chores: Sender<Chore>,
}

/// Database work the audio engine must not wait for.
enum Chore {
    Heard(i64, f64),
    SaveSession,
}

#[derive(Serialize, Deserialize)]
struct Session {
    queue: Queue,
    position: f64,
}

/// Slider percent to linear gain. A cubic curve tracks loudness well, and
/// 100 is exactly 1.0 so full volume leaves samples untouched.
pub fn gain(percent: u32) -> f32 {
    if percent >= 100 { 1.0 } else { (percent as f32 / 100.0).powi(3) }
}

impl App {
    pub fn start(handle: &AppHandle) -> Result<Arc<Self>> {
        // An override keeps test runs away from the real library.
        let dir = match std::env::var_os("VERMEIL_DATA") {
            Some(d) => PathBuf::from(d),
            None => handle.path().app_data_dir()?,
        };
        let library = Arc::new(Library::open(&dir)?);
        let output: OutputConfig = library
            .setting("output")
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        let volume = library.setting("volume").and_then(|s| s.parse().ok()).unwrap_or(100u32).min(100);

        let (lib, app) = (library.clone(), handle.clone());
        let player = Player::new(
            system_backend(),
            output.clone(),
            Box::new(move |id| lib.track_path(id)),
            Box::new(move |e| on_player(&app, e)),
        );
        player.set_gain(gain(volume));
        if let Some(s) = library.setting("session").and_then(|s| serde_json::from_str::<Session>(&s).ok()) {
            if !s.queue.is_empty() {
                player.restore(s.queue, s.position);
            }
        }

        let (chores, chore_rx) = unbounded::<Chore>();
        let (scan_tx, scan_rx) = unbounded::<Option<i64>>();
        let state = Arc::new(Self {
            handle: handle.clone(),
            library,
            player,
            output: Mutex::new(output),
            volume: Mutex::new(volume),
            downloads: Downloads::default(),
            scan_status: Mutex::default(),
            scan_tx,
            watcher: Mutex::new(None),
            chores,
        });

        let s = state.clone();
        std::thread::Builder::new().name("vermeil-chores".into()).spawn(move || {
            while let Ok(c) = chore_rx.recv() {
                match c {
                    Chore::Heard(id, seconds) => match s.library.record_play(id, seconds) {
                        Ok(()) => drop(s.handle.emit("history-changed", ())),
                        Err(e) => log::warn!("history: {e:#}"),
                    },
                    Chore::SaveSession => {
                        // Seeks and volume drags arrive in bursts.
                        std::thread::sleep(Duration::from_secs(2));
                        while let Ok(Chore::SaveSession) = chore_rx.try_recv().inspect(|c| {
                            if let Chore::Heard(id, secs) = c {
                                let _ = s.library.record_play(*id, *secs);
                                let _ = s.handle.emit("history-changed", ());
                            }
                        }) {}
                        s.save_session();
                    }
                }
            }
        })?;

        let s = state.clone();
        std::thread::Builder::new().name("vermeil-scan".into()).spawn(move || {
            while let Ok(first) = scan_rx.recv() {
                // Fold whatever piled up into one pass.
                let only = scan_rx.try_iter().fold(first, |a, b| if a == b { a } else { None });
                let last = Mutex::new(Instant::now());
                let r = s.library.scan(only, &|st| {
                    *s.scan_status.lock() = st.clone();
                    let _ = s.handle.emit("scan", st);
                    // Let new music appear while a long scan is still going.
                    let mut l = last.lock();
                    if st.running && st.done > 0 && l.elapsed() > Duration::from_secs(5) {
                        *l = Instant::now();
                        let _ = s.handle.emit("library-changed", ());
                    }
                });
                match r {
                    Ok(st) => {
                        log::info!("scan: {st:?}");
                        if st.added + st.updated + st.removed > 0 || only.is_some() {
                            let _ = s.handle.emit("library-changed", ());
                        }
                    }
                    Err(e) => {
                        log::error!("scan failed: {e:#}");
                        s.toast(&format!("Scanning stopped: {e:#}"));
                        s.scan_status.lock().running = false;
                        let _ = s.handle.emit("scan", s.scan_status.lock().clone());
                    }
                }
            }
        })?;

        let tx = state.scan_tx.clone();
        *state.watcher.lock() = Watcher::new(move || {
            let _ = tx.send(None);
        })
        .map_err(|e| log::warn!("folder watching unavailable: {e}"))
        .ok();
        state.sync_watcher();
        state.request_scan(None);
        Ok(state)
    }

    pub fn request_scan(&self, root: Option<i64>) {
        let _ = self.scan_tx.send(root);
    }

    pub fn sync_watcher(&self) {
        let folders: Vec<_> = self
            .library
            .roots()
            .unwrap_or_default()
            .into_iter()
            .filter(|r| r.available)
            .map(|r| PathBuf::from(r.path))
            .collect();
        if let Some(w) = self.watcher.lock().as_mut() {
            w.set_folders(&folders);
        }
    }

    pub fn toast(&self, text: &str) {
        let _ = self.handle.emit("toast", text);
    }

    pub fn save_session(&self) {
        let s = Session { queue: self.player.queue(Queue::clone), position: self.player.state().position };
        if let Ok(j) = serde_json::to_string(&s) {
            let _ = self.library.set_setting("session", &j);
        }
    }
}

fn on_player(app: &AppHandle, e: Event) {
    // The first events can arrive while startup is still finishing.
    if let Some(s) = app.try_state::<Arc<App>>() {
        match &e {
            Event::State(st) => {
                media::update(app, st);
                let _ = s.chores.send(Chore::SaveSession);
            }
            Event::Heard { track_id, seconds, duration } => {
                // Half a track or four minutes counts as a listen.
                if *seconds >= (duration / 2.0).clamp(1.0, 240.0) {
                    let _ = s.chores.send(Chore::Heard(*track_id, *seconds));
                }
            }
            _ => {}
        }
    }
    let _ = app.emit("player", e);
}

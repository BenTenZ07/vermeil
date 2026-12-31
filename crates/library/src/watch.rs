//! Watches library folders and asks for a rescan once changes settle.

use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::Result;
use crossbeam_channel::{unbounded, RecvTimeoutError};
use notify::{RecursiveMode, Watcher as _};

use crate::tags::EXTENSIONS;

pub struct Watcher {
    inner: notify::RecommendedWatcher,
    watched: Vec<PathBuf>,
}

impl Watcher {
    pub fn new(on_change: impl Fn() + Send + 'static) -> Result<Self> {
        let (tx, rx) = unbounded::<()>();
        let inner = notify::recommended_watcher(move |e: notify::Result<notify::Event>| {
            let relevant = match e {
                Ok(e) if matches!(e.kind, notify::EventKind::Access(_)) => false,
                // Folder moves have no extension; anything else must be music.
                Ok(e) => e.paths.iter().any(|p| match p.extension().and_then(|x| x.to_str()) {
                    Some(x) => EXTENSIONS.contains(&x.to_ascii_lowercase().as_str()),
                    None => true,
                }),
                Err(_) => true,
            };
            if relevant {
                let _ = tx.send(());
            }
        })?;
        std::thread::Builder::new().name("vermeil-watch".into()).spawn(move || {
            while rx.recv().is_ok() {
                loop {
                    match rx.recv_timeout(Duration::from_secs(3)) {
                        Ok(()) => continue,
                        Err(RecvTimeoutError::Timeout) => break,
                        Err(RecvTimeoutError::Disconnected) => return,
                    }
                }
                on_change();
            }
        })?;
        Ok(Self { inner, watched: vec![] })
    }

    pub fn set_folders(&mut self, folders: &[PathBuf]) {
        let stale: Vec<_> = self.watched.iter().filter(|w| !folders.contains(w)).cloned().collect();
        for w in stale {
            let _ = self.inner.unwatch(&w);
            self.watched.retain(|x| *x != w);
        }
        for f in folders {
            if !self.watched.contains(f) && self.add(f).is_ok() {
                self.watched.push(f.clone());
            }
        }
    }

    fn add(&mut self, f: &Path) -> notify::Result<()> {
        self.inner.watch(f, RecursiveMode::Recursive)
    }
}

//! Media keys and the Windows media overlay.

use std::cell::RefCell;
use std::sync::Arc;
use std::time::Duration;

use souvlaki::{MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig, SeekDirection};
use tauri::{AppHandle, Manager};
use vermeil_audio::PlayerState;

use crate::state::App;

thread_local! {
    // The controls belong to the window's thread and never leave it.
    static CONTROLS: RefCell<Option<(MediaControls, Option<i64>)>> = const { RefCell::new(None) };
}

pub fn attach(app: &AppHandle) {
    #[cfg(windows)]
    let hwnd = app.get_webview_window("main").and_then(|w| w.hwnd().ok()).map(|h| h.0 as *mut std::ffi::c_void);
    #[cfg(not(windows))]
    let hwnd = None;
    let config = PlatformConfig { dbus_name: "vermeil", display_name: "Vermeil", hwnd };
    let mut c = match MediaControls::new(config) {
        Ok(c) => c,
        Err(e) => return log::warn!("media controls unavailable: {e:?}"),
    };
    let handle = app.clone();
    let r = c.attach(move |e| {
        let Some(s) = handle.try_state::<Arc<App>>() else { return };
        let p = &s.player;
        match e {
            MediaControlEvent::Play => p.resume(),
            MediaControlEvent::Pause | MediaControlEvent::Stop => p.pause(),
            MediaControlEvent::Toggle => p.toggle(),
            MediaControlEvent::Next => p.next(),
            MediaControlEvent::Previous => p.previous(),
            MediaControlEvent::SetPosition(MediaPosition(d)) => p.seek(d.as_secs_f64()),
            MediaControlEvent::SeekBy(dir, d) => {
                let by = if matches!(dir, SeekDirection::Forward) { d.as_secs_f64() } else { -d.as_secs_f64() };
                p.seek((p.state().position + by).max(0.0));
            }
            _ => {}
        }
    });
    if let Err(e) = r {
        return log::warn!("media controls unavailable: {e:?}");
    }
    CONTROLS.with(|x| *x.borrow_mut() = Some((c, None)));
}

pub fn update(app: &AppHandle, st: &PlayerState) {
    let (st, handle) = (st.clone(), app.clone());
    let _ = app.run_on_main_thread(move || {
        CONTROLS.with(|x| {
            let mut x = x.borrow_mut();
            let Some((c, shown)) = x.as_mut() else { return };
            if *shown != st.track_id {
                *shown = st.track_id;
                let Some(s) = handle.try_state::<Arc<App>>() else { return };
                let track = st.track_id.and_then(|id| s.library.tracks(&[id]).ok()?.pop());
                if let Some(t) = track {
                    let cover = t.art.as_ref().map(|a| {
                        format!("file://{}", s.library.art_dir().join(format!("{a}_m.jpg")).display())
                    });
                    let _ = c.set_metadata(MediaMetadata {
                        title: Some(&t.title),
                        artist: Some(&t.artist),
                        album: Some(&t.album),
                        cover_url: cover.as_deref(),
                        duration: Some(Duration::from_secs_f64(t.duration.max(0.0))),
                    });
                }
            }
            let progress = Some(MediaPosition(Duration::from_secs_f64(st.position.max(0.0))));
            let _ = c.set_playback(match (st.track_id, st.playing) {
                (None, _) => MediaPlayback::Stopped,
                (_, true) => MediaPlayback::Playing { progress },
                (_, false) => MediaPlayback::Paused { progress },
            });
        })
    });
}

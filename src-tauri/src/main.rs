#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod downloads;
mod media;
mod state;

use std::sync::Arc;

use tauri::{Manager, RunEvent};

fn main() {
    let app = tauri::Builder::default()
        // Must come first: a second launch only raises the first window.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
        }))
        .plugin(
            tauri_plugin_log::Builder::new()
                .level(log::LevelFilter::Info)
                .level_for("symphonia_core", log::LevelFilter::Error)
                .level_for("symphonia_bundle_mp3", log::LevelFilter::Error)
                .level_for("lofty", log::LevelFilter::Error)
                .max_file_size(2_000_000)
                .build(),
        )
        .plugin(tauri_plugin_window_state::Builder::default().build())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .register_asynchronous_uri_scheme_protocol("art", |ctx, req, out| {
            let app = ctx.app_handle().clone();
            let name = req.uri().path().trim_start_matches('/').to_string();
            tauri::async_runtime::spawn_blocking(move || {
                // Content-hashed names only, so nothing else can be read.
                let ok = name.strip_suffix(".jpg").is_some_and(|n| {
                    n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                });
                let data = app
                    .try_state::<Arc<state::App>>()
                    .filter(|_| ok)
                    .and_then(|s| std::fs::read(s.library.art_dir().join(&name)).ok());
                let r = tauri::http::Response::builder();
                out.respond(match data {
                    Some(d) => r
                        .header("Content-Type", "image/jpeg")
                        .header("Cache-Control", "public, max-age=31536000, immutable")
                        .body(d),
                    None => r.status(404).body(vec![]),
                }.unwrap());
            });
        })
        .setup(|app| {
            let state = state::App::start(app.handle())?;
            app.manage(state);
            media::attach(app.handle());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::bootstrap,
            commands::save_ui,
            commands::play,
            commands::transport,
            commands::seek,
            commands::set_volume,
            commands::set_modes,
            commands::queue,
            commands::queue_add,
            commands::queue_edit,
            commands::devices,
            commands::device_caps,
            commands::set_output,
            commands::track_ids,
            commands::tracks,
            commands::albums,
            commands::album,
            commands::artists,
            commands::artist,
            commands::home,
            commands::search,
            commands::stats,
            commands::problems,
            commands::duplicates,
            commands::set_favorite,
            commands::clear_history,
            commands::playlists,
            commands::playlist_edit,
            commands::roots,
            commands::add_root,
            commands::remove_root,
            commands::rescan,
            commands::cancel_scan,
            commands::reveal,
            commands::open_link,
            commands::verify_track,
            commands::discover,
            commands::discover_item,
            commands::import_files,
            downloads::download_start,
            downloads::download_cancel,
            downloads::downloads,
            downloads::downloads_clear,
        ])
        .build(tauri::generate_context!())
        .expect("error while starting Vermeil");

    app.run(|app, e| {
        if let RunEvent::Exit = e {
            if let Some(s) = app.try_state::<Arc<state::App>>() {
                s.save_session();
                s.library.cancel_scan();
            }
        }
    });
}

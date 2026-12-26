// SPDX-License-Identifier: GPL-3.0-or-later
//! The desktop shell: a window, the state behind it, and one thin command for
//! each service in `orgfin-app`.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod updates;
mod vault;

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use orgfin_app::{backup, Store};
use tauri::{Manager, WebviewWindowBuilder};

pub struct Shell {
    pub store: Store,
    pub books: Mutex<Books>,
    /// Someone signed in. False again when the app is locked.
    pub unlocked: AtomicBool,
    /// The main window has something to show.
    pub drawn: AtomicBool,
}

/// How long the logo stays, even when the books open faster.
const SPLASH: Duration = Duration::from_millis(2500);
/// When to show the main window no matter what.
const GIVE_UP: Duration = Duration::from_secs(15);

/// Swaps the splash for the main window.
fn show_main(app: &tauri::AppHandle) {
    let began = Instant::now();
    std::thread::sleep(SPLASH);
    while !app.state::<Shell>().drawn.load(Relaxed) && began.elapsed() < GIVE_UP {
        std::thread::sleep(Duration::from_millis(50));
    }
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.set_focus();
    }
    if let Some(w) = app.get_webview_window("splash") {
        let _ = w.close();
    }
}

/// The open database, or why it could not be opened.
pub struct Books {
    pub conn: Option<rusqlite::Connection>,
    pub problem: Option<String>,
}

fn main() {
    tauri::Builder::default()
        // First, so a second launch only brings this window forward.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        // Used from Rust only: the window has no permission to call it.
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            // ORGFIN_DATA_DIR points OrgFin at other books, for practice and
            // development.
            let dir = match std::env::var_os("ORGFIN_DATA_DIR") {
                Some(dir) => dir.into(),
                None => app.path().app_data_dir()?,
            };
            let store = Store::new(dir);
            // Copies opened in the PDF viewer last session.
            let _ = std::fs::remove_dir_all(commands::viewed(&store));
            let saved = vault::load(&store).ok().flatten();
            let books = match backup::open_with_migration_backup(&store, saved.as_deref()) {
                Ok(conn) => Books {
                    conn: Some(conn),
                    problem: None,
                },
                Err(e) => Books {
                    conn: None,
                    problem: Some(e.message),
                },
            };
            app.manage(Shell {
                store,
                books: Mutex::new(books),
                unlocked: AtomicBool::new(false),
                drawn: AtomicBool::new(false),
            });
            // Only now, since the page asks for the books as soon as it loads.
            let main = &app.config().app.windows[0];
            WebviewWindowBuilder::from_config(app.handle(), main)?.build()?;
            let app = app.handle().clone();
            std::thread::spawn(move || show_main(&app));
            Ok(())
        })
        .invoke_handler(commands::handler())
        .run(tauri::generate_context!())
        .expect("OrgFin could not start");
}

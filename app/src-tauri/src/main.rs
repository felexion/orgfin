// SPDX-License-Identifier: GPL-3.0-or-later
//! The desktop shell: a window, the state behind it, and one thin command for
//! each service in `orgfin-app`.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod vault;

use std::sync::Mutex;

use orgfin_app::{backup, Store};
use tauri::Manager;

pub struct Shell {
    pub store: Store,
    pub books: Mutex<Books>,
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
            });
            Ok(())
        })
        .invoke_handler(commands::handler())
        .run(tauri::generate_context!())
        .expect("OrgFin could not start");
}

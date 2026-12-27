#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod config;
mod player;
mod system;
#[cfg(target_os = "windows")]
mod updater;

use std::sync::{Arc, Mutex};

use tauri::Manager;

use crate::config::{Config, Shared, SharedState};

fn main() {
    // Tauri/WebKitGTK can crash on Wayland in some setups; fall back to XWayland when unset.
    #[cfg(target_os = "linux")]
    if std::env::var_os("GDK_BACKEND").is_none() && std::env::var_os("WAYLAND_DISPLAY").is_some() {
        std::env::set_var("GDK_BACKEND", "x11");
    }

    let shared: SharedState = Arc::new(Mutex::new(Shared {
        cfg: Config::load(),
        resource_dir: None,
    }));

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_shell::init())
        .manage(shared)
        .setup(|app| {
            player::ensure_plasma_plugin();
            player::ensure_kwin_policy();
            let res = app.path().resource_dir().ok();
            if let Some(state) = app.try_state::<SharedState>() {
                state.lock().unwrap().resource_dir = res;
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_state,
            commands::save_config,
            commands::apply_wallpaper,
            commands::stop_wallpaper,
            commands::set_autostart_cmd,
            commands::pick_folder_cmd,
            commands::list_outputs,
            commands::probe_video,
            commands::app_info,
            commands::open_external,
            commands::open_folder,
            commands::check_update,
            commands::install_update
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

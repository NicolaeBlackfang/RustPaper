use std::path::Path;
use std::process::Command;

use crate::config::{scan_media, AppStatePayload, Config, SharedState};
use crate::player;
use crate::system::{self, AppInfo, OutputInfo, VideoInfo};

fn payload(s: &crate::config::Shared) -> AppStatePayload {
    let (running, pid) = player::player_running();
    let active_video = if running {
        player::active_video().unwrap_or_else(|| s.cfg.last_video.clone())
    } else {
        String::new()
    };
    AppStatePayload {
        videos: scan_media(Path::new(&s.cfg.folder)),
        autostart: player::is_autostart_enabled(),
        config: s.cfg.clone(),
        running,
        player_pid: pid,
        active_video,
    }
}

#[tauri::command]
pub fn get_state(state: tauri::State<SharedState>) -> AppStatePayload {
    payload(&state.lock().unwrap())
}

#[tauri::command]
pub fn save_config(
    state: tauri::State<SharedState>,
    config: Config,
) -> Result<AppStatePayload, String> {
    let mut s = state.lock().unwrap();
    s.cfg = config;
    s.cfg.save()?;
    Ok(payload(&s))
}

#[tauri::command]
pub fn apply_wallpaper(
    state: tauri::State<SharedState>,
    config: Config,
) -> Result<AppStatePayload, String> {
    let mut s = state.lock().unwrap();
    s.cfg = config;
    s.cfg.save()?;
    player::start_player(&s.cfg, s.resource_dir.as_deref())?;
    Ok(payload(&s))
}

#[tauri::command]
pub fn stop_wallpaper(state: tauri::State<SharedState>) -> Result<AppStatePayload, String> {
    player::stop_player();
    Ok(payload(&state.lock().unwrap()))
}

#[tauri::command]
pub fn set_autostart_cmd(
    state: tauri::State<SharedState>,
    enabled: bool,
    config: Config,
) -> Result<AppStatePayload, String> {
    let mut s = state.lock().unwrap();
    s.cfg = config;
    s.cfg.save()?;
    player::set_autostart(enabled, &s.cfg, s.resource_dir.as_deref())?;
    Ok(payload(&s))
}

#[tauri::command]
pub fn pick_folder_cmd() -> Option<String> {
    rfd::FileDialog::new()
        .pick_folder()
        .map(|p| p.to_string_lossy().to_string())
}

#[tauri::command]
pub fn list_outputs() -> Vec<OutputInfo> {
    system::list_outputs()
}

#[tauri::command]
pub fn probe_video(path: String, state: tauri::State<SharedState>) -> Option<VideoInfo> {
    let s = state.lock().unwrap();
    system::probe_video(&path, s.resource_dir.as_deref())
}

#[tauri::command]
pub fn app_info() -> AppInfo {
    system::app_info()
}

#[tauri::command]
pub fn open_external(url: String) -> Result<(), String> {
    system::open_external(url)
}

#[tauri::command]
pub fn open_folder(path: String) -> Result<(), String> {
    let program = if cfg!(target_os = "windows") {
        "explorer"
    } else {
        "xdg-open"
    };
    Command::new(program)
        .arg(&path)
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(target_os = "windows")]
#[tauri::command]
pub fn check_update() -> Option<crate::updater::UpdateInfo> {
    crate::updater::check_update()
}

#[cfg(target_os = "windows")]
#[tauri::command]
pub fn install_update(
    app: tauri::AppHandle,
    info: crate::updater::UpdateInfo,
) -> Result<(), String> {
    crate::updater::install_update(app, info)
}

#[cfg(not(target_os = "windows"))]
#[tauri::command]
pub fn check_update() -> Option<()> {
    None
}

#[cfg(not(target_os = "windows"))]
#[tauri::command]
pub fn install_update() -> Result<(), String> {
    Err("Automatic updates are Windows-only. On Linux, update via install.sh or git pull + cargo build.".into())
}

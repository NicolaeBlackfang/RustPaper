use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::config::Config;

#[cfg(not(target_os = "windows"))]
mod linux;
#[cfg(not(target_os = "windows"))]
use linux as imp;

#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
use windows as imp;

#[cfg(target_os = "windows")]
pub use imp::bundled_ffmpeg;
pub use imp::{active_video, is_autostart_enabled, player_running, set_autostart, stop_player};
#[cfg(not(target_os = "windows"))]
pub fn bundled_ffmpeg(_: Option<&Path>) -> Option<PathBuf> {
    None
}

#[cfg(not(target_os = "windows"))]
pub use linux::{backend_name as system_backend, ensure_kwin_policy};
#[cfg(target_os = "windows")]
pub fn ensure_kwin_policy() {}
#[cfg(target_os = "windows")]
pub fn system_backend() -> &'static str {
    "Win32 desktop (Progman/WorkerW)"
}

pub fn runtime_dir() -> PathBuf {
    let base = if cfg!(target_os = "windows") {
        dirs::data_local_dir().unwrap_or_else(|| PathBuf::from("."))
    } else {
        dirs::runtime_dir()
            .or_else(|| dirs::cache_dir())
            .unwrap_or_else(|| PathBuf::from("/tmp"))
    };
    base.join("rustpaper")
}

pub fn pid_file() -> PathBuf {
    runtime_dir().join("player.pid")
}

pub fn log_file() -> PathBuf {
    runtime_dir().join("player.log")
}

pub fn read_pid() -> Option<i32> {
    fs::read_to_string(pid_file()).ok()?.trim().parse().ok()
}

/// Resolve the player binary: bundled resource (Windows), next to GUI, or PATH.
pub fn player_binary(resource_dir: Option<&Path>) -> PathBuf {
    imp::player_binary(resource_dir)
}

/// Extra arguments needed on some platforms (e.g. bundled ffmpeg.exe on Windows).
fn extra_args(resource_dir: Option<&Path>, cmd: &mut Command) {
    imp::extra_args(resource_dir, cmd);
}

fn configure_command(cmd: &mut Command) {
    imp::configure_command(cmd);
}

/// Write/update the autostart entry when autostart is already enabled (without enabling it).
fn write_autostart(cfg: &Config, resource_dir: Option<&Path>) -> Result<(), String> {
    imp::write_autostart(cfg, resource_dir)
}

#[cfg(not(target_os = "windows"))]
pub fn start_player(cfg: &Config, resource_dir: Option<&Path>) -> Result<i32, String> {
    if cfg.last_video.is_empty() {
        return Err("Pick a video first.".into());
    }
    let video = PathBuf::from(&cfg.last_video);
    if !video.is_file() {
        return Err("Selected video file does not exist.".into());
    }
    stop_player();

    // Prefer the native Plasma wallpaper plugin on KDE: the video sits in the real
    // desktop layer so desktop icons and the desktop context menu work normally.
    // RUSTPAPER_BACKEND=layer-shell forces the generic wlr-layer-shell player
    // (useful on KDE for troubleshooting or testing the wlroots path);
    // RUSTPAPER_BACKEND=plasma requires the plugin without silent fallback.
    let backend = linux::backend_override();
    if backend == "layer-shell" {
        linux::restore_plasma_if_kde();
    } else {
        match linux::try_start_plasma_plugin(cfg) {
            Ok(()) => {
                let _ = write_autostart(cfg, resource_dir);
                return Ok(0);
            }
            Err(e) if backend == "plasma" => return Err(format!("Plasma plugin failed: {}", e)),
            Err(_) => {} // fall back to the layer-shell player
        }
    }

    let bin = player_binary(resource_dir);
    if !bin.is_file() {
        return Err(format!("Player binary not found: {}", bin.display()));
    }
    fs::create_dir_all(runtime_dir()).map_err(|e| e.to_string())?;
    let log = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_file())
        .map_err(|e| format!("log open: {}", e))?;
    let log_err = log.try_clone().map_err(|e| format!("log clone: {}", e))?;

    let mut cmd = Command::new(&bin);
    cmd.arg("--file")
        .arg(&video)
        .arg("--fps")
        .arg(cfg.fps.to_string());
    if cfg.width > 0 {
        cmd.arg("--width").arg(cfg.width.to_string());
    }
    if cfg.height > 0 {
        cmd.arg("--height").arg(cfg.height.to_string());
    }
    if cfg.mute {
        cmd.arg("--mute");
    } else {
        cmd.arg("--audio");
    }
    if !cfg.output.trim().is_empty() {
        cmd.arg("--output").arg(cfg.output.trim());
    }
    if cfg.pause_on_battery {
        cmd.arg("--pause-on-battery");
    }
    let hw = cfg.hwaccel.trim();
    if !hw.is_empty() && hw != "off" && hw != "none" {
        cmd.arg("--hwaccel").arg(hw);
    }
    let backend = cfg.backend.trim();
    if !backend.is_empty() {
        cmd.arg("--backend").arg(backend);
    }
    extra_args(resource_dir, &mut cmd);
    configure_command(&mut cmd);
    cmd.stdout(Stdio::from(log))
        .stderr(Stdio::from(log_err))
        .stdin(Stdio::null());

    let child = cmd.spawn().map_err(|e| format!("Failed to start: {}", e))?;
    let pid = child.id() as i32;
    let _ = fs::write(pid_file(), pid.to_string());
    let _ = write_autostart(cfg, resource_dir);
    Ok(pid)
}

#[cfg(target_os = "windows")]

pub fn start_player(cfg: &Config, resource_dir: Option<&Path>) -> Result<i32, String> {
    if cfg.last_video.is_empty() {
        return Err("Pick a video first.".into());
    }
    let video = PathBuf::from(&cfg.last_video);
    if !video.is_file() {
        return Err("Selected video file does not exist.".into());
    }
    stop_player();

    let bin = player_binary(resource_dir);
    if !bin.is_file() {
        return Err(format!("Player binary not found: {}", bin.display()));
    }
    fs::create_dir_all(runtime_dir()).map_err(|e| e.to_string())?;
    let log = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_file())
        .map_err(|e| format!("log open: {}", e))?;
    let log_err = log.try_clone().map_err(|e| format!("log clone: {}", e))?;

    let mut cmd = Command::new(&bin);
    cmd.arg("--file")
        .arg(&video)
        .arg("--fps")
        .arg(cfg.fps.to_string());
    if cfg.width > 0 {
        cmd.arg("--width").arg(cfg.width.to_string());
    }
    if cfg.height > 0 {
        cmd.arg("--height").arg(cfg.height.to_string());
    }
    if cfg.mute {
        cmd.arg("--mute");
    } else {
        cmd.arg("--audio");
    }
    if !cfg.output.trim().is_empty() {
        cmd.arg("--output").arg(cfg.output.trim());
    }
    if cfg.pause_on_battery {
        cmd.arg("--pause-on-battery");
    }
    let hw = cfg.hwaccel.trim();
    if !hw.is_empty() && hw != "off" && hw != "none" {
        cmd.arg("--hwaccel").arg(hw);
    }
    let backend = cfg.backend.trim();
    if !backend.is_empty() {
        cmd.arg("--backend").arg(backend);
    }
    extra_args(resource_dir, &mut cmd);
    configure_command(&mut cmd);
    cmd.stdout(Stdio::from(log))
        .stderr(Stdio::from(log_err))
        .stdin(Stdio::null());

    let child = cmd.spawn().map_err(|e| format!("Failed to start: {}", e))?;
    let pid = child.id() as i32;
    let _ = fs::write(pid_file(), pid.to_string());
    // Keep an existing autostart entry in sync with the current settings.
    let _ = write_autostart(cfg, resource_dir);
    Ok(pid)
}

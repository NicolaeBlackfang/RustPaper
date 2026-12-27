use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, STILL_ACTIVE};
use windows_sys::Win32::System::Threading::{
    GetExitCodeProcess, OpenProcess, TerminateProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    PROCESS_TERMINATE,
};

use crate::config::Config;

use super::{pid_file, read_pid, runtime_dir};

const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE: &str = "RustPaper";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn hidden(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(CREATE_NO_WINDOW);
}

pub fn player_binary(resource_dir: Option<&Path>) -> PathBuf {
    let mut candidates = Vec::new();
    if let Some(dir) = resource_dir {
        candidates.push(dir.join("rustpaper.exe"));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("rustpaper.exe"));
            candidates.push(dir.join("../rustpaper.exe"));
        }
    }
    for c in &candidates {
        if c.is_file() {
            return c.clone();
        }
    }
    PathBuf::from("rustpaper.exe")
}

pub fn bundled_ffmpeg(resource_dir: Option<&Path>) -> Option<PathBuf> {
    let p = resource_dir?.join("ffmpeg.exe");
    p.is_file().then_some(p)
}

pub fn extra_args(resource_dir: Option<&Path>, cmd: &mut Command) {
    if let Some(ffmpeg) = bundled_ffmpeg(resource_dir) {
        cmd.arg("--ffmpeg").arg(ffmpeg);
    }
}

pub fn configure_command(cmd: &mut Command) {
    hidden(cmd);
}

pub fn pid_alive(pid: i32) -> bool {
    if pid <= 0 {
        return false;
    }
    unsafe {
        let handle: HANDLE = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid as u32);
        if handle.is_null() {
            return false;
        }
        let mut code: u32 = 0;
        let ok = GetExitCodeProcess(handle, &mut code) != 0;
        CloseHandle(handle);
        ok && code == STILL_ACTIVE as u32
    }
}

/// Fallback PID discovery via tasklist (used if the pid file is stale).
fn find_running_pid() -> Option<i32> {
    let mut cmd = Command::new("tasklist");
    cmd.args(["/FO", "CSV", "/NH", "/FI", "IMAGENAME eq rustpaper.exe"]);
    hidden(&mut cmd);
    let out = cmd.output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    for line in text.lines() {
        // CSV columns: "Image Name","PID","Session Name","Session#","Mem Usage"
        let mut cols = line.split(',');
        let _name = cols.next()?;
        let pid = cols.next()?.trim().trim_matches('"');
        if let Ok(pid) = pid.parse::<i32>() {
            return Some(pid);
        }
    }
    None
}

pub fn player_running() -> (bool, Option<i32>) {
    if let Some(pid) = read_pid() {
        if pid_alive(pid) {
            return (true, Some(pid));
        }
    }
    if let Some(pid) = find_running_pid() {
        let _ = fs::create_dir_all(runtime_dir());
        let _ = fs::write(pid_file(), pid.to_string());
        return (true, Some(pid));
    }
    (false, None)
}

pub fn stop_player() {
    if let Some(pid) = read_pid() {
        if pid > 0 {
            unsafe {
                let handle: HANDLE = OpenProcess(PROCESS_TERMINATE, 0, pid as u32);
                if !handle.is_null() {
                    TerminateProcess(handle, 0);
                    CloseHandle(handle);
                }
            }
        }
    }
    let _ = fs::remove_file(pid_file());
    // Safety net for orphaned player processes (rustpaper.exe is unique to this app).
    let mut cmd = Command::new("taskkill");
    cmd.args(["/IM", "rustpaper.exe", "/F"]);
    hidden(&mut cmd);
    let _ = cmd.status();
}

fn reg(args: &[&str]) -> std::io::Result<std::process::Output> {
    let mut cmd = Command::new("reg");
    cmd.args(args);
    hidden(&mut cmd);
    cmd.output()
}

pub fn is_autostart_enabled() -> bool {
    reg(&["query", RUN_KEY, "/v", RUN_VALUE])
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// Video configured in the single autostart Run entry (if any).
pub fn active_video() -> Option<String> {
    let out = reg(&["query", RUN_KEY, "/v", RUN_VALUE]).ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout);
    for line in s.lines() {
        if let Some(pos) = line.find("--file") {
            let after = line[pos + "--file".len()..].trim_start();
            let v = if let Some(rest) = after.strip_prefix('"') {
                rest.split('"').next()?
            } else {
                after.split_whitespace().next()?
            };
            return Some(v.to_string());
        }
    }
    None
}

fn autostart_command(cfg: &Config, resource_dir: Option<&Path>) -> String {
    let bin = player_binary(resource_dir);
    let mut line = format!(
        "\"{}\" --file \"{}\" --fps {}",
        bin.display(),
        cfg.last_video.replace('"', ""),
        cfg.fps
    );
    if cfg.width > 0 {
        line.push_str(&format!(" --width {}", cfg.width));
    }
    if cfg.height > 0 {
        line.push_str(&format!(" --height {}", cfg.height));
    }
    if cfg.mute {
        line.push_str(" --mute");
    } else {
        line.push_str(" --audio");
    }
    if !cfg.output.trim().is_empty() {
        line.push_str(&format!(
            " --output \"{}\"",
            cfg.output.trim().replace('"', "")
        ));
    }
    if cfg.pause_on_battery {
        line.push_str(" --pause-on-battery");
    }
    let hw = cfg.hwaccel.trim();
    if !hw.is_empty() && hw != "off" && hw != "none" {
        line.push_str(&format!(" --hwaccel {}", hw));
    }
    let backend = cfg.backend.trim();
    if !backend.is_empty() {
        line.push_str(&format!(" --backend {}", backend));
    }
    if let Some(ffmpeg) = bundled_ffmpeg(resource_dir) {
        line.push_str(&format!(" --ffmpeg \"{}\"", ffmpeg.display()));
    }
    line
}

fn write_run_entry(cfg: &Config, resource_dir: Option<&Path>) -> Result<(), String> {
    let value = autostart_command(cfg, resource_dir);
    let output = reg(&[
        "add", RUN_KEY, "/v", RUN_VALUE, "/t", "REG_SZ", "/d", &value, "/f",
    ])
    .map_err(|e| e.to_string())?;
    if output.status.success() {
        Ok(())
    } else {
        Err(format!(
            "reg add failed: {}",
            String::from_utf8_lossy(&output.stderr)
        ))
    }
}

pub fn write_autostart(cfg: &Config, resource_dir: Option<&Path>) -> Result<(), String> {
    // Only update an existing autostart entry; enabling is a separate explicit toggle.
    if is_autostart_enabled() {
        write_run_entry(cfg, resource_dir)?;
    }
    Ok(())
}

pub fn set_autostart(
    enabled: bool,
    cfg: &Config,
    resource_dir: Option<&Path>,
) -> Result<(), String> {
    if enabled {
        if cfg.last_video.is_empty() {
            return Err("Pick a video before enabling autostart.".into());
        }
        write_run_entry(cfg, resource_dir)
    } else {
        let _ = reg(&["delete", RUN_KEY, "/v", RUN_VALUE, "/f"]);
        Ok(())
    }
}

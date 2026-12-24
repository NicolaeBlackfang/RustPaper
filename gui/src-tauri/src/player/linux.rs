use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::config::Config;

use super::{pid_file, read_pid, runtime_dir};

pub fn player_binary(_resource_dir: Option<&Path>) -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let cand = dir.join("rustpaper");
            if cand.is_file() {
                return cand;
            }
            let cand2 = dir.join("../../target/release/rustpaper");
            if cand2.is_file() {
                return cand2.canonicalize().unwrap_or(cand2);
            }
        }
    }
    PathBuf::from("rustpaper")
}

pub fn extra_args(_resource_dir: Option<&Path>, _cmd: &mut Command) {}

pub fn configure_command(_cmd: &mut Command) {}

pub fn pid_alive(pid: i32) -> bool {
    Command::new("kill")
        .arg("-0")
        .arg(pid.to_string())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn pgrep_player() -> Option<i32> {
    let out = Command::new("pgrep")
        .args(["-f", "rustpaper --file"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let s = String::from_utf8_lossy(&out.stdout);
    for line in s.lines() {
        if let Ok(pid) = line.trim().parse::<i32>() {
            return Some(pid);
        }
    }
    None
}

pub fn player_running() -> (bool, Option<i32>) {
    let service_active = Command::new("systemctl")
        .args(["--user", "is-active", "--quiet", "rustpaper.service"])
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if let Some(pid) = read_pid() {
        if pid_alive(pid) {
            return (true, Some(pid));
        }
    }
    if let Some(pid) = pgrep_player() {
        let _ = fs::create_dir_all(runtime_dir());
        let _ = fs::write(pid_file(), pid.to_string());
        return (true, Some(pid));
    }
    if service_active {
        return (true, pgrep_player());
    }
    (false, None)
}

pub fn stop_player() {
    let _ = Command::new("systemctl")
        .args(["--user", "stop", "rustpaper.service"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    if let Some(pid) = read_pid() {
        let _ = Command::new("kill").arg("-TERM").arg(pid.to_string()).status();
        std::thread::sleep(std::time::Duration::from_millis(150));
        if pid_alive(pid) {
            let _ = Command::new("kill").arg("-9").arg(pid.to_string()).status();
        }
    }
    let _ = fs::remove_file(pid_file());
    let _ = Command::new("pkill").args(["-f", "rustpaper --file"]).status();
}

pub fn is_autostart_enabled() -> bool {
    Command::new("systemctl")
        .args(["--user", "is-enabled", "rustpaper.service"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim() == "enabled")
        .unwrap_or(false)
}

fn unit_contents(cfg: &Config) -> String {
    let bin = player_binary(None);
    let mut exec = format!(
        "ExecStart={} --file \"{}\" --fps {}",
        bin.display(),
        cfg.last_video.replace('"', ""),
        cfg.fps
    );
    if cfg.width > 0 {
        exec.push_str(&format!(" --width {}", cfg.width));
    }
    if cfg.height > 0 {
        exec.push_str(&format!(" --height {}", cfg.height));
    }
    if cfg.mute {
        exec.push_str(" --mute");
    } else {
        exec.push_str(" --audio");
    }
    if !cfg.output.trim().is_empty() {
        exec.push_str(&format!(" --output {}", cfg.output.trim()));
    }
    format!(
        "[Unit]\nDescription=RustPaper live video wallpaper\nAfter=graphical-session.target\n\n\
         [Service]\nType=simple\n{}\nRestart=on-failure\nRestartSec=1\n\n\
         [Install]\nWantedBy=default.target\n",
        exec
    )
}

fn write_service(cfg: &Config) -> Result<(), String> {
    let service_dir = dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("systemd/user");
    fs::create_dir_all(&service_dir).map_err(|e| e.to_string())?;
    fs::write(service_dir.join("rustpaper.service"), unit_contents(cfg))
        .map_err(|e| e.to_string())?;
    let _ = Command::new("systemctl").args(["--user", "daemon-reload"]).status();
    Ok(())
}

pub fn write_autostart(cfg: &Config, _resource_dir: Option<&Path>) -> Result<(), String> {
    write_service(cfg)
}

pub fn set_autostart(enabled: bool, cfg: &Config, _resource_dir: Option<&Path>) -> Result<(), String> {
    if enabled {
        if cfg.last_video.is_empty() {
            return Err("Pick a video before enabling autostart.".into());
        }
        write_service(cfg)?;
        let st = Command::new("systemctl")
            .args(["--user", "enable", "rustpaper.service"])
            .status()
            .map_err(|e| e.to_string())?;
        if !st.success() {
            return Err("systemctl enable failed".into());
        }
    } else {
        let _ = Command::new("systemctl")
            .args(["--user", "disable", "rustpaper.service"])
            .status();
    }
    Ok(())
}

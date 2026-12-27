//! Windows self-updater: checks GitHub Releases, verifies SHA256, then runs the
//! NSIS installer after this GUI process has exited and relaunches the app.
//! Uses Windows' built-in `curl.exe` so no HTTP stack is added to the GUI binary.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Manager};

use crate::config::Config;
use crate::player;

const LATEST_API: &str = "https://api.github.com/repos/NicolaeBlackfang/RustPaper/releases/latest";
const USER_AGENT: &str = "RustPaper-Updater";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Deserialize)]
struct Release {
    tag_name: String,
    assets: Vec<Asset>,
}

#[derive(Debug, Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateInfo {
    pub version: String,
    pub url: String,
    pub hash: String,
}

fn hidden(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(CREATE_NO_WINDOW);
}

fn curl(args: &[&str]) -> Result<Vec<u8>, String> {
    let mut cmd = Command::new("curl.exe");
    cmd.arg("-fsSL")
        .arg("--connect-timeout")
        .arg("8")
        .arg("--max-time")
        .arg("60")
        .arg("-H")
        .arg(&format!("User-Agent: {}", USER_AGENT))
        .args(args)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null());
    hidden(&mut cmd);
    let out = cmd
        .output()
        .map_err(|e| format!("curl.exe failed: {}", e))?;
    if !out.status.success() {
        return Err("download failed".into());
    }
    Ok(out.stdout)
}

fn version_parts(v: &str) -> Vec<u32> {
    v.trim_start_matches('v')
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse().ok())
        .collect()
}

fn is_newer(remote: &str, current: &str) -> bool {
    let r = version_parts(remote);
    let c = version_parts(current);
    for i in 0..r.len().max(c.len()) {
        let rv = *r.get(i).unwrap_or(&0);
        let cv = *c.get(i).unwrap_or(&0);
        if rv != cv {
            return rv > cv;
        }
    }
    false
}

fn release_info() -> Option<(Release, Vec<u8>)> {
    let body = curl(&[LATEST_API]).ok()?;
    let rel: Release = serde_json::from_slice(&body).ok()?;
    let sums = rel
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case("SHA256SUMS.txt"))
        .and_then(|a| curl(&[&a.browser_download_url]).ok())?;
    Some((rel, sums))
}

fn asset_hash(sums: &[u8], name: &str) -> Option<String> {
    String::from_utf8_lossy(sums).lines().find_map(|line| {
        let mut parts = line.split_whitespace();
        let hash = parts.next()?;
        let file = parts.next()?;
        (file.eq_ignore_ascii_case(name) && hash.len() == 64).then(|| hash.to_string())
    })
}

pub fn check_update() -> Option<UpdateInfo> {
    let (rel, sums) = release_info()?;
    let version = rel.tag_name.trim_start_matches('v').to_string();
    if !is_newer(&version, env!("CARGO_PKG_VERSION")) {
        return None;
    }
    let asset = rel.assets.iter().find(|a| {
        let n = a.name.to_ascii_lowercase();
        n.ends_with("_x64-setup.exe") || n.ends_with("-win64-setup.exe")
    })?;
    let hash = asset_hash(&sums, &asset.name)?;
    Some(UpdateInfo {
        version,
        url: asset.browser_download_url.clone(),
        hash,
    })
}

fn player_launch_args(cfg: &Config, resource_dir: Option<&Path>) -> String {
    let bin = player::player_binary(resource_dir);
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
    line.push_str(if cfg.mute { " --mute" } else { " --audio" });
    if !cfg.output.trim().is_empty() {
        line.push_str(&format!(
            " --output \"{}\"",
            cfg.output.trim().replace('"', "")
        ));
    }
    if let Some(ffmpeg) = player::bundled_ffmpeg(resource_dir) {
        line.push_str(&format!(" --ffmpeg \"{}\"", ffmpeg.display()));
    }
    line
}

pub fn install_update(app: AppHandle, info: UpdateInfo) -> Result<(), String> {
    let (rel, sums) = release_info().ok_or("Could not reach GitHub Releases")?;
    let asset = rel
        .assets
        .iter()
        .find(|a| a.browser_download_url == info.url)
        .ok_or("Update asset not found in latest release")?;
    let expected =
        asset_hash(&sums, &asset.name).ok_or("SHA256SUMS.txt has no checksum for the installer")?;
    if !expected.eq_ignore_ascii_case(&info.hash) {
        return Err("Release checksum mismatch".into());
    }

    let dir: PathBuf = dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("rustpaper")
        .join("updates");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let setup = dir.join(&asset.name);
    let setup_str = setup.to_string_lossy().to_string();
    curl(&["-o", &setup_str, &info.url])?;

    let bytes = fs::read(&setup).map_err(|e| e.to_string())?;
    let got = format!("{:x}", Sha256::digest(&bytes));
    if !got.eq_ignore_ascii_case(&expected) {
        let _ = fs::remove_file(&setup);
        return Err("Downloaded installer failed SHA256 verification".into());
    }

    let gui_exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let install_dir = gui_exe.parent().unwrap_or(Path::new(".")).to_path_buf();
    let relaunched_gui = install_dir.join("rustpaper-gui.exe");
    let resource_dir = app.path().resource_dir().ok();
    let cfg = Config::load();
    let was_running = player::player_running().0;
    player::stop_player();

    // Wait for this GUI process to exit before replacing its files, then install
    // silently and relaunch the GUI (and the player if it was running).
    let pid = std::process::id();
    let helper = dir.join("update.cmd");
    let mut script = String::from("@echo off\r\n".to_string());
    script.push_str(&format!(
        ":wait\r\ntasklist /FI \"PID eq {}\" /NH | findstr /I \"{}\" >nul\r\nif not errorlevel 1 goto wait\r\n",
        pid, pid
    ));
    script.push_str(&format!("\"{}\" /S\r\n", setup.display()));
    script.push_str(&format!("start \"\" \"{}\"\r\n", relaunched_gui.display()));
    if was_running && !cfg.last_video.is_empty() {
        script.push_str(&format!(
            "start \"\" /B {}\r\n",
            player_launch_args(&cfg, resource_dir.as_deref())
        ));
    }
    fs::write(&helper, script).map_err(|e| e.to_string())?;

    let mut cmd = Command::new("cmd");
    cmd.arg("/C")
        .arg(format!("start \"\" /B \"{}\"", helper.display()));
    hidden(&mut cmd);
    cmd.spawn()
        .map_err(|e| format!("Failed to start updater: {}", e))?;

    // The helper waits for this PID to disappear, so exit immediately.
    std::process::exit(0);
}

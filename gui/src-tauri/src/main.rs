#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;

const VIDEO_EXTS: &[&str] = &["mp4", "mkv", "webm", "mov", "avi", "m4v", "mpg", "mpeg"];
const IMAGE_EXTS: &[&str] = &["gif", "webp", "png", "jpg", "jpeg", "bmp"];
const ALL_EXTS: &[&str] = &["mp4", "mkv", "webm", "mov", "avi", "gif", "m4v", "mpg", "mpeg", "webp", "png", "jpg", "jpeg", "bmp"];

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Config {
    folder: String,
    last_video: String,
    fps: u32,    // 0 = original
    width: u32,
    height: u32,
    mute: bool,
    output: String,
}

impl Default for Config {
    fn default() -> Self {
        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
        let default_folder = home.join("Videos");
        let folder = if default_folder.is_dir() {
            default_folder.to_string_lossy().to_string()
        } else {
            home.to_string_lossy().to_string()
        };
        Self { folder, last_video: String::new(), fps: 0, width: 0, height: 0, mute: true, output: String::new() }
    }
}

impl Config {
    fn path() -> PathBuf {
        dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join("rustpaper").join("config.toml")
    }
    fn load() -> Self {
        fs::read_to_string(Self::path()).ok().and_then(|s| toml::from_str(&s).ok()).unwrap_or_default()
    }
    fn save(&self) -> Result<(), String> {
        let p = Self::path();
        if let Some(parent) = p.parent() { fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
        let s = toml::to_string_pretty(self).map_err(|e| e.to_string())?;
        fs::write(p, s).map_err(|e| e.to_string())
    }
}

#[derive(Clone, Serialize)]
struct MediaEntry {
    path: String,
    name: String,
    size_mb: f64,
    ext: String,
    is_video: bool,
}

#[derive(Clone, Serialize)]
struct AppStatePayload {
    config: Config,
    videos: Vec<MediaEntry>,
    running: bool,
    autostart: bool,
    player_pid: Option<i32>,
    media_port: u16,
}

struct Shared {
    cfg: Config,
    media_port: u16,
}

type SharedState = Arc<Mutex<Shared>>;

fn scan_media(folder: &Path) -> Vec<MediaEntry> {
    let mut out = Vec::new();
    let rd = match fs::read_dir(folder) { Ok(r) => r, Err(_) => return out };
    for e in rd.flatten() {
        let p = e.path();
        if !p.is_file() { continue; }
        let ext = p.extension().and_then(|s| s.to_str()).unwrap_or("").to_lowercase();
        if !ALL_EXTS.contains(&ext.as_str()) { continue; }
        let name = p.file_name().unwrap_or_default().to_string_lossy().to_string();
        let size_mb = e.metadata().map(|m| m.len() as f64 / (1024.0 * 1024.0)).unwrap_or(0.0);
        let is_video = VIDEO_EXTS.contains(&ext.as_str());
        out.push(MediaEntry { path: p.to_string_lossy().to_string(), name, size_mb, ext: ext.to_uppercase(), is_video });
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out
}

fn runtime_dir() -> PathBuf {
    dirs::runtime_dir().or_else(|| dirs::cache_dir()).unwrap_or_else(|| PathBuf::from("/tmp")).join("rustpaper")
}
fn pid_file() -> PathBuf { runtime_dir().join("player.pid") }
fn log_file() -> PathBuf { runtime_dir().join("player.log") }
fn read_pid() -> Option<i32> { fs::read_to_string(pid_file()).ok()?.trim().parse().ok() }
fn pid_alive(pid: i32) -> bool {
    Command::new("kill").arg("-0").arg(pid.to_string()).stdout(Stdio::null()).stderr(Stdio::null()).status().map(|s| s.success()).unwrap_or(false)
}
fn pgrep_player() -> Option<i32> {
    let out = Command::new("pgrep").args(["-f", "rustpaper --file"]).stdout(Stdio::piped()).stderr(Stdio::null()).output().ok()?;
    let s = String::from_utf8_lossy(&out.stdout);
    for line in s.lines() { if let Ok(pid) = line.trim().parse::<i32>() { return Some(pid); } }
    None
}
fn player_running() -> (bool, Option<i32>) {
    let service_active = Command::new("systemctl").args(["--user","is-active","--quiet","rustpaper.service"]).status().map(|s| s.success()).unwrap_or(false);
    if let Some(pid) = read_pid() { if pid_alive(pid) { return (true, Some(pid)); } }
    if let Some(pid) = pgrep_player() {
        let _ = fs::create_dir_all(runtime_dir());
        let _ = fs::write(pid_file(), pid.to_string());
        return (true, Some(pid));
    }
    if service_active { return (true, pgrep_player()); }
    (false, None)
}

fn player_binary() -> PathBuf {
    // When running from target/release in dev, look next to exe
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let cand = dir.join("rustpaper");
            if cand.is_file() { return cand; }
            // tauri dev/build may place binary elsewhere; also check project target
            let cand2 = dir.join("../../target/release/rustpaper");
            if cand2.is_file() { return cand2.canonicalize().unwrap_or(cand2); }
        }
    }
    let p = PathBuf::from("/mnt/sda2/Projects/rustpaper/target/release/rustpaper");
    if p.is_file() { return p; }
    PathBuf::from("rustpaper")
}

fn stop_player_systemd() {
    let _ = Command::new("systemctl").args(["--user","stop","rustpaper.service"]).stdout(Stdio::null()).stderr(Stdio::null()).status();
}
fn stop_player() {
    stop_player_systemd();
    if let Some(pid) = read_pid() {
        let _ = Command::new("kill").arg("-TERM").arg(pid.to_string()).status();
        std::thread::sleep(std::time::Duration::from_millis(150));
        if pid_alive(pid) { let _ = Command::new("kill").arg("-9").arg(pid.to_string()).status(); }
    }
    let _ = fs::remove_file(pid_file());
    let _ = Command::new("pkill").args(["-f", "rustpaper --file"]).status();
}

fn write_service(cfg: &Config) -> Result<(), String> {
    let service_dir = dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join("systemd/user");
    fs::create_dir_all(&service_dir).map_err(|e| e.to_string())?;
    let bin = player_binary();
    let mut exec = format!("ExecStart={} --file \"{}\" --fps {}", bin.display(), cfg.last_video.replace('"', ""), cfg.fps);
    if cfg.width > 0 { exec.push_str(&format!(" --width {}", cfg.width)); }
    if cfg.height > 0 { exec.push_str(&format!(" --height {}", cfg.height)); }
    if cfg.mute { exec.push_str(" --mute"); } else { exec.push_str(" --audio"); }
    if !cfg.output.trim().is_empty() { exec.push_str(&format!(" --output {}", cfg.output.trim())); }
    let unit = format!("[Unit]\nDescription=RustPaper-rs video wallpaper\nAfter=graphical-session.target\n\n[Service]\nType=simple\n{}\nRestart=on-failure\nRestartSec=1\n\n[Install]\nWantedBy=default.target\n", exec);
    fs::write(service_dir.join("rustpaper.service"), unit).map_err(|e| e.to_string())?;
    let _ = Command::new("systemctl").args(["--user","daemon-reload"]).status();
    Ok(())
}

fn is_autostart_enabled() -> bool {
    Command::new("systemctl").args(["--user","is-enabled","rustpaper.service"]).stdout(Stdio::piped()).stderr(Stdio::null()).output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim() == "enabled").unwrap_or(false)
}

fn start_player(cfg: &Config) -> Result<i32, String> {
    if cfg.last_video.is_empty() { return Err("Pick a video first.".into()); }
    let video = PathBuf::from(&cfg.last_video);
    if !video.is_file() { return Err("Selected video file does not exist.".into()); }
    stop_player();
    let bin = player_binary();
    if !bin.is_file() { return Err(format!("Player binary not found: {}", bin.display())); }
    let _ = fs::create_dir_all(runtime_dir());
    let log = fs::OpenOptions::new().create(true).append(true).open(log_file()).map_err(|e| format!("log open: {}", e))?;
    let log_err = log.try_clone().map_err(|e| format!("log clone: {}", e))?;
    let mut cmd = Command::new(&bin);
    cmd.arg("--file").arg(&video)
        .arg("--fps").arg(cfg.fps.to_string());
    if cfg.width > 0 { cmd.arg("--width").arg(cfg.width.to_string()); }
    if cfg.height > 0 { cmd.arg("--height").arg(cfg.height.to_string()); }
    if cfg.mute { cmd.arg("--mute"); } else { cmd.arg("--audio"); }
    if !cfg.output.trim().is_empty() { cmd.arg("--output").arg(cfg.output.trim()); }
    cmd.stdout(Stdio::from(log)).stderr(Stdio::from(log_err)).stdin(Stdio::null());
    let child = cmd.spawn().map_err(|e| format!("Failed to start: {}", e))?;
    let pid = child.id() as i32;
    let _ = fs::write(pid_file(), pid.to_string());
    let _ = write_service(cfg);
    Ok(pid)
}

// --- local media server for preview (serves local files to webview) ---
fn ffmpeg_thumbnail(path: &Path) -> Option<Vec<u8>> {
    // Extract one frame as JPEG. Avoid WebKitGStreamer video decode (crashy on some systems).
    for ss in ["0.5", "0.0", "1.0"] {
        let mut cmd = Command::new("ffmpeg");
        cmd.arg("-hide_banner").arg("-loglevel").arg("error")
            .arg("-ss").arg(ss)
            .arg("-i").arg(path)
            .arg("-frames:v").arg("1")
            .arg("-vf").arg("scale=960:-2:force_original_aspect_ratio=decrease")
            .arg("-f").arg("image2pipe")
            .arg("-vcodec").arg("mjpeg")
            .arg("pipe:1");
        cmd.stdout(Stdio::piped()).stderr(Stdio::null()).stdin(Stdio::null());
        let out = cmd.output().ok()?;
        if out.status.success() && !out.stdout.is_empty() {
            return Some(out.stdout);
        }
    }
    None
}

fn start_media_server() -> u16 {
    let server = tiny_http::Server::http("127.0.0.1:0").expect("media server");
    let port = server.server_addr().to_ip().unwrap().port();
    thread::spawn(move || {
        for req in server.incoming_requests() {
            let url = req.url().to_string();

            // /thumb?path=... -> always return an image preview (safe; no WebKit video decode)
            if url.starts_with("/thumb?path=") {
                let encoded = url.trim_start_matches("/thumb?path=");
                let decoded = urlencoding::decode(encoded).unwrap_or_else(|_| encoded.into()).to_string();
                let path = PathBuf::from(&decoded);
                if !path.is_file() {
                    let _ = req.respond(tiny_http::Response::from_string("not found").with_status_code(404));
                    continue;
                }
                let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("").to_lowercase();
                let is_image = ["gif","webp","png","jpg","jpeg","bmp"].contains(&ext.as_str());
                if is_image {
                    // serve original image
                    if let Ok(mut file) = fs::File::open(&path) {
                        let len = file.metadata().map(|m| m.len()).unwrap_or(0);
                        let mime = match ext.as_str() {
                            "gif" => "image/gif",
                            "webp" => "image/webp",
                            "png" => "image/png",
                            "jpg" | "jpeg" => "image/jpeg",
                            "bmp" => "image/bmp",
                            _ => "application/octet-stream",
                        };
                        let resp = tiny_http::Response::new(
                            tiny_http::StatusCode(200),
                            vec![
                                tiny_http::Header::from_bytes(&b"Content-Type"[..], mime.as_bytes()).unwrap(),
                                tiny_http::Header::from_bytes(&b"Cache-Control"[..], &b"no-store"[..]).unwrap(),
                                tiny_http::Header::from_bytes(&b"Access-Control-Allow-Origin"[..], &b"*"[..]).unwrap(),
                            ],
                            file,
                            Some(len as usize),
                            None,
                        );
                        let _ = req.respond(resp);
                        continue;
                    }
                } else {
                    if let Some(jpg) = ffmpeg_thumbnail(&path) {
                        let len = jpg.len();
                        let cursor = std::io::Cursor::new(jpg);
                        let resp = tiny_http::Response::new(
                            tiny_http::StatusCode(200),
                            vec![
                                tiny_http::Header::from_bytes(&b"Content-Type"[..], &b"image/jpeg"[..]).unwrap(),
                                tiny_http::Header::from_bytes(&b"Cache-Control"[..], &b"no-store"[..]).unwrap(),
                                tiny_http::Header::from_bytes(&b"Access-Control-Allow-Origin"[..], &b"*"[..]).unwrap(),
                            ],
                            cursor,
                            Some(len),
                            None,
                        );
                        let _ = req.respond(resp);
                        continue;
                    }
                }
                let _ = req.respond(tiny_http::Response::from_string("preview unavailable").with_status_code(404));
                continue;
            }

            if !url.starts_with("/media?path=") {
                let _ = req.respond(tiny_http::Response::from_string("not found").with_status_code(404));
                continue;
            }
            let encoded = url.trim_start_matches("/media?path=");
            let decoded = urlencoding::decode(encoded).unwrap_or_else(|_| encoded.into()).to_string();
            let path = PathBuf::from(&decoded);
            if !path.is_file() {
                let _ = req.respond(tiny_http::Response::from_string("not found").with_status_code(404));
                continue;
            }
            let mut file = match fs::File::open(&path) { Ok(f) => f, Err(_) => { let _ = req.respond(tiny_http::Response::from_string("err").with_status_code(500)); continue; } };
            let len = file.metadata().map(|m| m.len()).unwrap_or(0);
            let mime = match path.extension().and_then(|s| s.to_str()).unwrap_or("").to_lowercase().as_str() {
                "mp4" | "m4v" => "video/mp4",
                "webm" => "video/webm",
                "mov" => "video/quicktime",
                "mkv" => "video/x-matroska",
                "avi" => "video/x-msvideo",
                "gif" => "image/gif",
                "webp" => "image/webp",
                "png" => "image/png",
                "jpg" | "jpeg" => "image/jpeg",
                "bmp" => "image/bmp",
                _ => "application/octet-stream",
            };
            let range = req.headers().iter().find(|h| h.field.equiv("Range")).map(|h| h.value.as_str().to_string());
            if let Some(range) = range {
                if let Some(bytes) = range.strip_prefix("bytes=") {
                    let parts: Vec<&str> = bytes.split('-').collect();
                    let start: u64 = parts.get(0).and_then(|s| s.parse().ok()).unwrap_or(0);
                    let end: u64 = parts.get(1).and_then(|s| if s.is_empty() { None } else { s.parse().ok() }).unwrap_or(len.saturating_sub(1)).min(len.saturating_sub(1));
                    let chunk_len = end.saturating_sub(start) + 1;
                    let _ = file.seek(SeekFrom::Start(start));
                    let reader = file.take(chunk_len);
                    let resp = tiny_http::Response::new(
                        tiny_http::StatusCode(206),
                        vec![
                            tiny_http::Header::from_bytes(&b"Content-Type"[..], mime.as_bytes()).unwrap(),
                            tiny_http::Header::from_bytes(&b"Accept-Ranges"[..], &b"bytes"[..]).unwrap(),
                            tiny_http::Header::from_bytes(&b"Content-Range"[..], format!("bytes {}-{}/{}", start, end, len).as_bytes()).unwrap(),
                            tiny_http::Header::from_bytes(&b"Content-Length"[..], chunk_len.to_string().as_bytes()).unwrap(),
                            tiny_http::Header::from_bytes(&b"Access-Control-Allow-Origin"[..], &b"*"[..]).unwrap(),
                        ],
                        reader,
                        Some(chunk_len as usize),
                        None,
                    );
                    let _ = req.respond(resp);
                    continue;
                }
            }
            let resp = tiny_http::Response::new(
                tiny_http::StatusCode(200),
                vec![
                    tiny_http::Header::from_bytes(&b"Content-Type"[..], mime.as_bytes()).unwrap(),
                    tiny_http::Header::from_bytes(&b"Accept-Ranges"[..], &b"bytes"[..]).unwrap(),
                    tiny_http::Header::from_bytes(&b"Content-Length"[..], len.to_string().as_bytes()).unwrap(),
                    tiny_http::Header::from_bytes(&b"Access-Control-Allow-Origin"[..], &b"*"[..]).unwrap(),
                ],
                file,
                Some(len as usize),
                None,
            );
            let _ = req.respond(resp);
        }
    });
    port
}

#[tauri::command]
fn get_state(state: tauri::State<SharedState>) -> AppStatePayload {
    let s = state.lock().unwrap();
    let (running, pid) = player_running();
    AppStatePayload {
        videos: scan_media(Path::new(&s.cfg.folder)),
        autostart: is_autostart_enabled(),
        config: s.cfg.clone(),
        running,
        player_pid: pid,
        media_port: s.media_port,
    }
}

#[tauri::command]
fn save_config(state: tauri::State<SharedState>, config: Config) -> Result<AppStatePayload, String> {
    let mut s = state.lock().unwrap();
    s.cfg = config;
    s.cfg.save()?;
    let (running, pid) = player_running();
    Ok(AppStatePayload {
        videos: scan_media(Path::new(&s.cfg.folder)),
        autostart: is_autostart_enabled(),
        config: s.cfg.clone(),
        running,
        player_pid: pid,
        media_port: s.media_port,
    })
}

#[tauri::command]
fn apply_wallpaper(state: tauri::State<SharedState>, config: Config) -> Result<AppStatePayload, String> {
    let mut s = state.lock().unwrap();
    s.cfg = config;
    s.cfg.save()?;
    let _pid = start_player(&s.cfg)?;
    let (running, pid) = player_running();
    Ok(AppStatePayload {
        videos: scan_media(Path::new(&s.cfg.folder)),
        autostart: is_autostart_enabled(),
        config: s.cfg.clone(),
        running,
        player_pid: pid,
        media_port: s.media_port,
    })
}

#[tauri::command]
fn stop_wallpaper(state: tauri::State<SharedState>) -> Result<AppStatePayload, String> {
    stop_player();
    let s = state.lock().unwrap();
    let (running, pid) = player_running();
    Ok(AppStatePayload {
        videos: scan_media(Path::new(&s.cfg.folder)),
        autostart: is_autostart_enabled(),
        config: s.cfg.clone(),
        running,
        player_pid: pid,
        media_port: s.media_port,
    })
}

#[tauri::command]
fn set_autostart_cmd(state: tauri::State<SharedState>, enabled: bool, config: Config) -> Result<AppStatePayload, String> {
    let mut s = state.lock().unwrap();
    s.cfg = config;
    s.cfg.save()?;
    if enabled {
        write_service(&s.cfg)?;
        let st = Command::new("systemctl").args(["--user","enable","rustpaper.service"]).status().map_err(|e| e.to_string())?;
        if !st.success() { return Err("systemctl enable failed".into()); }
    } else {
        let _ = Command::new("systemctl").args(["--user","disable","rustpaper.service"]).status();
    }
    let (running, pid) = player_running();
    Ok(AppStatePayload {
        videos: scan_media(Path::new(&s.cfg.folder)),
        autostart: is_autostart_enabled(),
        config: s.cfg.clone(),
        running,
        player_pid: pid,
        media_port: s.media_port,
    })
}

#[tauri::command]
fn pick_folder_cmd() -> Option<String> {
    rfd::FileDialog::new().pick_folder().map(|p| p.to_string_lossy().to_string())
}

#[tauri::command]
fn pick_file_cmd() -> Option<String> {
    rfd::FileDialog::new()
        .add_filter("Media", &["mp4","mkv","webm","mov","avi","gif","m4v","mpg","mpeg","webp","png","jpg","jpeg","bmp"])
        .pick_file()
        .map(|p| p.to_string_lossy().to_string())
}

#[tauri::command]
fn open_folder(path: String) -> Result<(), String> {
    Command::new("xdg-open").arg(path).spawn().map_err(|e| e.to_string())?;
    Ok(())
}

fn main() {
    // Tauri/WebKitGTK can crash on Wayland in some setups; fall back to XWayland when unset.
    if std::env::var_os("GDK_BACKEND").is_none() && std::env::var_os("WAYLAND_DISPLAY").is_some() {
        std::env::set_var("GDK_BACKEND", "x11");
    }

    let port = start_media_server();
    let shared = Arc::new(Mutex::new(Shared { cfg: Config::load(), media_port: port }));

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_shell::init())
        .manage(shared)
        .invoke_handler(tauri::generate_handler![
            get_state,
            save_config,
            apply_wallpaper,
            stop_wallpaper,
            set_autostart_cmd,
            pick_folder_cmd,
            pick_file_cmd,
            open_folder
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

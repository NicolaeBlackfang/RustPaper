use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

pub const VIDEO_EXTS: &[&str] = &["mp4", "mkv", "webm", "mov", "avi", "m4v", "mpg", "mpeg"];
pub const ALL_EXTS: &[&str] = &[
    "mp4", "mkv", "webm", "mov", "avi", "gif", "m4v", "mpg", "mpeg", "webp", "png", "jpg", "jpeg",
    "bmp",
];

fn default_hwaccel() -> String {
    "off".to_string()
}
fn default_backend() -> String {
    if cfg!(target_os = "linux") {
        "av".to_string()
    } else {
        "ffmpeg".to_string()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    pub folder: String,
    pub last_video: String,
    pub fps: u32, // 0 = original
    pub width: u32,
    pub height: u32,
    pub mute: bool,
    pub output: String,
    #[serde(default)]
    pub pause_on_battery: bool,
    #[serde(default = "default_hwaccel")]
    pub hwaccel: String,
    #[serde(default = "default_backend")]
    pub backend: String,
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
        Self {
            folder,
            last_video: String::new(),
            fps: 0,
            width: 0,
            height: 0,
            mute: true,
            output: String::new(),
            pause_on_battery: false,
            hwaccel: default_hwaccel(),
            backend: default_backend(),
        }
    }
}

impl Config {
    /// Linux: `~/.config/rustpaper/config.toml`, Windows: `%APPDATA%\rustpaper\config.toml`.
    pub fn path() -> PathBuf {
        dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("rustpaper")
            .join("config.toml")
    }

    pub fn load() -> Self {
        fs::read_to_string(Self::path())
            .ok()
            .and_then(|s| toml::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> Result<(), String> {
        let p = Self::path();
        if let Some(parent) = p.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let s = toml::to_string_pretty(self).map_err(|e| e.to_string())?;
        fs::write(p, s).map_err(|e| e.to_string())
    }
}

#[derive(Clone, Serialize)]
pub struct MediaEntry {
    pub path: String,
    pub name: String,
    pub size_mb: f64,
    pub ext: String,
    pub is_video: bool,
}

#[derive(Clone, Serialize)]
pub struct AppStatePayload {
    pub config: Config,
    pub videos: Vec<MediaEntry>,
    pub running: bool,
    pub autostart: bool,
    pub player_pid: Option<i32>,
    /// Path of the video actually playing right now (empty when stopped).
    pub active_video: String,
}

pub struct Shared {
    pub cfg: Config,
    /// Bundle resources dir on Windows (contains player + ffmpeg when installed).
    pub resource_dir: Option<PathBuf>,
}

pub type SharedState = Arc<Mutex<Shared>>;

pub fn scan_media(folder: &Path) -> Vec<MediaEntry> {
    let mut out = Vec::new();
    let rd = match fs::read_dir(folder) {
        Ok(r) => r,
        Err(_) => return out,
    };
    for e in rd.flatten() {
        let p = e.path();
        if !p.is_file() {
            continue;
        }
        let ext = p
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_lowercase();
        if !ALL_EXTS.contains(&ext.as_str()) {
            continue;
        }
        let name = p
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        let size_mb = e
            .metadata()
            .map(|m| m.len() as f64 / (1024.0 * 1024.0))
            .unwrap_or(0.0);
        let is_video = VIDEO_EXTS.contains(&ext.as_str());
        out.push(MediaEntry {
            path: p.to_string_lossy().to_string(),
            name,
            size_mb,
            ext: ext.to_uppercase(),
            is_video,
        });
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out
}

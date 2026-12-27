use std::path::PathBuf;

/// Settings read by the player from `config.toml` (written by the GUI).
#[derive(Debug, Clone, Default)]
pub struct FileConfig {
    pub folder: Option<String>,
    pub last_video: Option<String>,
    pub fps: Option<u32>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub mute: Option<bool>,
    pub output: Option<String>,
    pub pause_on_battery: Option<bool>,
    pub hwaccel: Option<String>,
    pub backend: Option<String>,
}

impl FileConfig {
    /// Linux: `$XDG_CONFIG_HOME/rustpaper/config.toml` or `~/.config/rustpaper/config.toml`.
    /// Windows: `%APPDATA%\rustpaper\config.toml`.
    pub fn path() -> PathBuf {
        dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("rustpaper")
            .join("config.toml")
    }

    pub fn load() -> Self {
        std::fs::read_to_string(Self::path())
            .ok()
            .and_then(|s| parse(&s))
            .unwrap_or_default()
    }
}

/// Minimal flat TOML parser to avoid adding serde/toml to the low-RAM player.
fn parse(s: &str) -> Option<FileConfig> {
    let mut c = FileConfig::default();
    for line in s.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let k = k.trim();
        let v = unquote(v.trim());
        match k {
            "folder" => c.folder = Some(v),
            "last_video" => c.last_video = Some(v),
            "fps" => c.fps = v.parse().ok(),
            "width" => c.width = v.parse().ok(),
            "height" => c.height = v.parse().ok(),
            "mute" => c.mute = v.parse().ok(),
            "output" => c.output = Some(v),
            "pause_on_battery" => c.pause_on_battery = v.parse().ok(),
            "hwaccel" => c.hwaccel = Some(v),
            "backend" => c.backend = Some(v),
            _ => {}
        }
    }
    Some(c)
}

/// Decode a TOML basic string, including escaped Windows path separators (`\\`).
fn unquote(v: &str) -> String {
    let inner = v
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .unwrap_or(v);
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('\\') => out.push('\\'),
                Some('"') => out.push('"'),
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(ch);
        }
    }
    out
}

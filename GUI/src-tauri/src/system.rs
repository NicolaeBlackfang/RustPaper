use std::path::Path;
use std::process::Command;

use serde::Serialize;

use crate::player;

#[derive(Clone, Serialize)]
pub struct OutputInfo {
    pub name: String,
    pub width: i32,
    pub height: i32,
}

#[derive(Clone, Serialize)]
pub struct VideoInfo {
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Serialize)]
pub struct AppInfo {
    pub version: String,
    pub author: String,
    pub repo: String,
    pub license: String,
    pub platform: String,
    pub backend: String,
    pub description: String,
}

pub fn app_info() -> AppInfo {
    let platform = match std::env::consts::OS {
        "linux" => format!("Linux ({})", std::env::consts::ARCH),
        "windows" => format!("Windows ({})", std::env::consts::ARCH),
        other => format!("{} ({})", other, std::env::consts::ARCH),
    };
    AppInfo {
        version: env!("CARGO_PKG_VERSION").to_string(),
        author: "NicolaeBlackfang".to_string(),
        repo: "https://github.com/NicolaeBlackfang/RustPaper".to_string(),
        license: "GPL-3.0-only".to_string(),
        platform,
        backend: player::system_backend().to_string(),
        description: "A minimal, low-RAM live video wallpaper for Linux and Windows.".to_string(),
    }
}

/// Only allow opening RustPaper/GPL links from the GUI.
pub fn open_external(url: String) -> Result<(), String> {
    let allowed = [
        "https://github.com/NicolaeBlackfang/RustPaper",
        "https://www.gnu.org/licenses/gpl-3.0.html",
    ];
    if !allowed.iter().any(|p| url.starts_with(p)) {
        return Err("Unsupported URL.".into());
    }
    #[cfg(target_os = "windows")]
    {
        Command::new("cmd")
            .args(["/C", "start", "", &url])
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(not(target_os = "windows"))]
    {
        Command::new("xdg-open")
            .arg(&url)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Detect the native resolution of a video using ffprobe, falling back to ffmpeg -i.
/// Works with the bundled GPL ffmpeg.exe on Windows (no separate ffprobe needed).
pub fn probe_video(path: &str, resource_dir: Option<&Path>) -> Option<VideoInfo> {
    if path.is_empty() || !Path::new(path).is_file() {
        return None;
    }

    if let Ok(out) = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width,height",
            "-of",
            "csv=p=0:s=x",
            path,
        ])
        .output()
    {
        if out.status.success() {
            let txt = String::from_utf8_lossy(&out.stdout);
            if let Some((width, height)) = find_dims(&txt) {
                return Some(VideoInfo { width, height });
            }
        }
    }

    let ffmpeg = player::bundled_ffmpeg(resource_dir)
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|| "ffmpeg".into());
    let out = Command::new(ffmpeg)
        .args(["-hide_banner", "-i", path])
        .output()
        .ok()?;
    let stderr = String::from_utf8_lossy(&out.stderr);
    for line in stderr.lines() {
        if line.contains("Video:") {
            if let Some((width, height)) = find_dims(line) {
                return Some(VideoInfo { width, height });
            }
        }
    }
    None
}

fn find_dims(s: &str) -> Option<(u32, u32)> {
    let b = s.as_bytes();
    for i in 1..b.len().saturating_sub(1) {
        if b[i] != b'x' || !b[i - 1].is_ascii_digit() || !b[i + 1].is_ascii_digit() {
            continue;
        }
        let mut l = i;
        while l > 0 && b[l - 1].is_ascii_digit() {
            l -= 1;
        }
        let mut r = i + 1;
        while r < b.len() && b[r].is_ascii_digit() {
            r += 1;
        }
        if let (Ok(width), Ok(height)) = (s[l..i].parse::<u32>(), s[i + 1..r].parse::<u32>()) {
            if (16..=16384).contains(&width) && (16..=16384).contains(&height) {
                return Some((width, height));
            }
        }
    }
    None
}

#[cfg(target_os = "linux")]
pub fn list_outputs() -> Vec<OutputInfo> {
    if let Some(outputs) = wayland_outputs() {
        if !outputs.is_empty() {
            return outputs;
        }
    }
    xrandr_outputs()
}

#[cfg(target_os = "linux")]
fn wayland_outputs() -> Option<Vec<OutputInfo>> {
    use wayland_client::protocol::{wl_output, wl_registry};
    use wayland_client::{Connection, Dispatch, QueueHandle, WEnum};

    #[derive(Default)]
    struct Collector {
        outputs: Vec<OutputInfo>,
    }

    impl Dispatch<wl_registry::WlRegistry, ()> for Collector {
        fn event(
            state: &mut Self,
            registry: &wl_registry::WlRegistry,
            event: wl_registry::Event,
            _: &(),
            _: &Connection,
            qh: &QueueHandle<Self>,
        ) {
            if let wl_registry::Event::Global {
                name,
                interface,
                version,
            } = event
            {
                if interface == "wl_output" {
                    let idx = state.outputs.len();
                    state.outputs.push(OutputInfo {
                        name: format!("output-{}", idx + 1),
                        width: 0,
                        height: 0,
                    });
                    registry.bind::<wl_output::WlOutput, _, _>(name, version.min(4), qh, idx);
                }
            }
        }
    }

    impl Dispatch<wl_output::WlOutput, usize> for Collector {
        fn event(
            state: &mut Self,
            _: &wl_output::WlOutput,
            event: wl_output::Event,
            idx: &usize,
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let Some(info) = state.outputs.get_mut(*idx) {
                match event {
                    wl_output::Event::Name { name } => info.name = name,
                    wl_output::Event::Mode {
                        width,
                        height,
                        flags,
                        ..
                    } => {
                        if let WEnum::Value(f) = flags {
                            if f.contains(wl_output::Mode::Current) && width > 0 && height > 0 {
                                info.width = width;
                                info.height = height;
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    let conn = Connection::connect_to_env().ok()?;
    let mut queue = conn.new_event_queue();
    let qh = queue.handle();
    let _registry = conn.display().get_registry(&qh, ());
    let mut collector = Collector::default();
    queue.roundtrip(&mut collector).ok()?;
    queue.roundtrip(&mut collector).ok()?;
    Some(
        collector
            .outputs
            .into_iter()
            .filter(|o| o.width > 0 && o.height > 0)
            .collect(),
    )
}

#[cfg(target_os = "linux")]
fn xrandr_outputs() -> Vec<OutputInfo> {
    let out = match Command::new("xrandr").arg("--query").output() {
        Ok(o) if o.status.success() => o,
        _ => return Vec::new(),
    };
    let txt = String::from_utf8_lossy(&out.stdout);
    let mut out_list = Vec::new();
    for line in txt.lines() {
        if !line.contains(" connected") {
            continue;
        }
        let mut parts = line.split_whitespace();
        let name = match parts.next() {
            Some(n) => n.to_string(),
            None => continue,
        };
        for token in parts {
            if let Some((width, height)) = find_dims(token) {
                out_list.push(OutputInfo {
                    name,
                    width: width as i32,
                    height: height as i32,
                });
                break;
            }
        }
    }
    out_list
}

#[cfg(target_os = "windows")]
pub fn list_outputs() -> Vec<OutputInfo> {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::Graphics::Gdi::{
        EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFOEXW,
    };

    unsafe extern "system" fn cb(
        monitor: HMONITOR,
        _hdc: HDC,
        _clip: *mut RECT,
        data: isize,
    ) -> i32 {
        let mut info: MONITORINFOEXW = std::mem::zeroed();
        info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(monitor, &mut info as *mut MONITORINFOEXW as *mut _) != 0 {
            let name_len = info
                .szDevice
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(info.szDevice.len());
            let name = String::from_utf16_lossy(&info.szDevice[..name_len]);
            let rc = info.monitorInfo.rcMonitor;
            let width = rc.right - rc.left;
            let height = rc.bottom - rc.top;
            let out = &mut *(data as *mut Vec<OutputInfo>);
            if width > 0 && height > 0 {
                out.push(OutputInfo {
                    name,
                    width,
                    height,
                });
            }
        }
        1
    }

    let mut outputs: Vec<OutputInfo> = Vec::new();
    unsafe {
        EnumDisplayMonitors(
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            Some(cb),
            &mut outputs as *mut Vec<OutputInfo> as isize,
        );
    }
    outputs.sort_by(|a, b| a.name.cmp(&b.name));
    outputs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ffmpeg_dimensions() {
        assert_eq!(find_dims("1920x1080"), Some((1920, 1080)));
        assert_eq!(
            find_dims(
                "Stream #0:0: Video: h264 (High), yuv420p, 1920x1080 [SAR 1:1 DAR 16:9], 30 fps"
            ),
            Some((1920, 1080))
        );
        assert_eq!(find_dims("audio 48000 Hz"), None);
    }

    #[test]
    fn probes_detected_outputs_and_video() {
        let outs = list_outputs();
        assert!(!outs.is_empty(), "expected at least one detected monitor");
        assert!(outs.iter().all(|o| o.width > 0 && o.height > 0));
        let folder = dirs::home_dir()
            .unwrap_or_else(|| std::path::PathBuf::from("."))
            .join("Videos/live wallpaper");
        let video = std::fs::read_dir(folder)
            .ok()
            .and_then(|rd| rd.flatten().next())
            .map(|e| e.path().to_string_lossy().to_string());
        if let Some(path) = video {
            let info = probe_video(&path, None).expect("video resolution probe");
            assert!(info.width >= 16 && info.height >= 16);
        }
    }
}

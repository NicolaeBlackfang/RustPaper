use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::config::Config;

use super::{pid_file, read_pid, runtime_dir};

const PLASMA_PLUGIN: &str = "org.rustpaper.video";
const PLASMA_IMAGE_PLUGIN: &str = "org.kde.image";

pub fn player_binary(_resource_dir: Option<&Path>) -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            // Same directory as the GUI binary (workspace target/release).
            let cand = dir.join("rustpaper");
            if cand.is_file() {
                return cand;
            }
            // Dev/layout fallbacks.
            for rel in [
                "../../target/release/rustpaper",
                "../../../target/release/rustpaper",
                "../../../../target/release/rustpaper",
            ] {
                let c = dir.join(rel);
                if c.is_file() {
                    return c.canonicalize().unwrap_or(c);
                }
            }
        }
    }
    // Workspace root fallback when launched from source tree.
    let cwd = std::env::current_dir().unwrap_or_default();
    let c = cwd.join("target/release/rustpaper");
    if c.is_file() {
        return c;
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

fn js_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

pub fn backend_override() -> String {
    std::env::var("RUSTPAPER_BACKEND")
        .unwrap_or_default()
        .trim()
        .to_lowercase()
}

fn is_kde_desktop() -> bool {
    std::env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .to_uppercase()
        .contains("KDE")
        || std::env::var("KDE_SESSION_VERSION").is_ok()
        || std::env::var("PLASMA_SESSION").is_ok()
}

fn is_plasma_session() -> bool {
    is_kde_desktop() && backend_override() != "layer-shell"
}

/// When forcing the generic layer-shell backend on KDE, make sure the Plasma
/// plugin isn't also displaying a video underneath it.
pub fn restore_plasma_if_kde() {
    if is_kde_desktop() {
        plasma_restore_image();
    }
}

pub fn backend_name() -> &'static str {
    match backend_override().as_str() {
        "layer-shell" => "Wayland layer-shell (forced)",
        "plasma" | "plugin" if is_kde_desktop() => "KDE Plasma wallpaper plugin (forced)",
        _ if is_kde_desktop() => "KDE Plasma (select plugin or layer-shell backend in GUI)",
        _ => "Wayland layer-shell",
    }
}

fn qdbus_bin() -> &'static str {
    for c in ["qdbus6", "qdbus-qt6", "qdbus"] {
        if let Ok(out) = Command::new("which").arg(c).output() {
            if out.status.success() {
                return c;
            }
        }
    }
    "qdbus6"
}

fn plasma_apply_video(video: &str, mute: bool) -> Result<(), String> {
    let script = format!(
        r#"var ds = desktops();
for (var i = 0; i < ds.length; i++) {{
    var d = ds[i];
    d.wallpaperPlugin = "{plugin}";
    d.currentConfigGroup = Array("Wallpaper", "{plugin}", "General");
    d.writeConfig("Video", "{video}");
    d.writeConfig("Mute", {mute});
    d.writeConfig("FillMode", 2);
}}"#,
        plugin = PLASMA_PLUGIN,
        video = js_escape(video),
        mute = if mute { "true" } else { "false" }
    );
    let st = Command::new(qdbus_bin())
        .args([
            "org.kde.plasmashell",
            "/PlasmaShell",
            "org.kde.PlasmaShell.evaluateScript",
            &script,
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .status()
        .map_err(|e| e.to_string())?;
    if st.success() {
        Ok(())
    } else {
        Err("qdbus/plasmashell not available".into())
    }
}

fn plasma_restore_image() {
    let script = format!(
        r#"var ds = desktops();
for (var i = 0; i < ds.length; i++) {{
    var d = ds[i];
    d.wallpaperPlugin = "{plugin}";
    d.currentConfigGroup = Array("Wallpaper", "{plugin}", "General");
}}"#,
        plugin = PLASMA_IMAGE_PLUGIN
    );
    let _ = Command::new(qdbus_bin())
        .args([
            "org.kde.plasmashell",
            "/PlasmaShell",
            "org.kde.PlasmaShell.evaluateScript",
            &script,
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

fn plasma_video_running() -> bool {
    let script = format!(
        r#"var ds = desktops();
var out = "no";
for (var i = 0; i < ds.length; i++) {{
    if (ds[i].wallpaperPlugin === "{plugin}") {{ out = "yes"; break; }}
}}
print(out);"#,
        plugin = PLASMA_PLUGIN
    );
    Command::new(qdbus_bin())
        .args([
            "org.kde.plasmashell",
            "/PlasmaShell",
            "org.kde.PlasmaShell.evaluateScript",
            &script,
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim() == "yes")
        .unwrap_or(false)
}

/// Turn a `file://` URI (as written by KDE's file dialog) into a local path.
fn decode_file_url(s: &str) -> String {
    let s = s.trim();
    let s = s.strip_prefix("file://").unwrap_or(s);
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(b) = u8::from_str_radix(hex, 16) {
                    out.push(b);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn plasma_active_video() -> Option<String> {
    let script = format!(
        r#"var ds = desktops();
for (var i = 0; i < ds.length; i++) {{
    var d = ds[i];
    if (d.wallpaperPlugin === "{plugin}") {{
        d.currentConfigGroup = Array("Wallpaper", "{plugin}", "General");
        print(d.readConfig("Video"));
        break;
    }}
}}"#,
        plugin = PLASMA_PLUGIN
    );
    let out = Command::new(qdbus_bin())
        .args([
            "org.kde.plasmashell",
            "/PlasmaShell",
            "org.kde.PlasmaShell.evaluateScript",
            &script,
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let s = String::from_utf8_lossy(&out.stdout);
    let s = s.trim();
    if s.is_empty() {
        None
    } else {
        Some(decode_file_url(s))
    }
}

fn cmdline_video(pid: i32) -> Option<String> {
    let data = fs::read(format!("/proc/{}/cmdline", pid)).ok()?;
    let args: Vec<String> = data
        .split(|&b| b == 0)
        .filter(|a| !a.is_empty())
        .map(|a| String::from_utf8_lossy(a).into_owned())
        .collect();
    args.windows(2)
        .find(|w| w[0] == "--file")
        .map(|w| w[1].clone())
}

fn service_video() -> Option<String> {
    let p = dirs::config_dir()?.join("systemd/user/rustpaper.service");
    let s = fs::read_to_string(p).ok()?;
    let line = s.lines().find(|l| l.starts_with("ExecStart="))?;
    let after = line.split_once("--file")?.1.trim_start();
    if let Some(rest) = after.strip_prefix('"') {
        rest.split('"').next().map(|v| v.to_string())
    } else {
        after.split_whitespace().next().map(|v| v.to_string())
    }
}

/// The single video that is actually active right now.
pub fn active_video() -> Option<String> {
    if let Some(pid) = read_pid().or_else(pgrep_player) {
        if pid_alive(pid) {
            if let Some(v) = cmdline_video(pid) {
                return Some(v);
            }
        }
    }
    if is_plasma_session() {
        if let Some(v) = plasma_active_video() {
            return Some(v);
        }
    }
    service_video()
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
    if is_plasma_session() && plasma_video_running() {
        return (true, None);
    }
    (false, None)
}

fn stop_layer_shell() {
    let _ = Command::new("systemctl")
        .args(["--user", "stop", "rustpaper.service"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    if let Some(pid) = read_pid() {
        let _ = Command::new("kill")
            .arg("-TERM")
            .arg(pid.to_string())
            .status();
        std::thread::sleep(std::time::Duration::from_millis(150));
        if pid_alive(pid) {
            let _ = Command::new("kill").arg("-9").arg(pid.to_string()).status();
        }
    }
    let _ = fs::remove_file(pid_file());
    let _ = Command::new("pkill")
        .args(["-f", "rustpaper --file"])
        .status();
}

pub fn stop_player() {
    stop_layer_shell();
    if is_plasma_session() {
        // The legacy service would otherwise start a second layer-shell player
        // on the next login, on top of (or alongside) the Plasma wallpaper.
        let _ = Command::new("systemctl")
            .args(["--user", "disable", "rustpaper.service"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        plasma_restore_image();
    }
}

fn source_plasma_dir(name: &str) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = std::env::current_exe()
        .ok()
        .and_then(|p| {
            p.parent().map(|d| {
                vec![
                    d.to_path_buf(),
                    d.join("..").join(".."),
                    d.join("..").join("..").join(".."),
                    d.join("..").join("..").join("..").join(".."),
                ]
            })
        })
        .unwrap_or_default();
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd);
    }
    candidates
        .into_iter()
        .flat_map(|d| {
            let mapped = match name {
                "plasma-plugin" | "wallpaper/org.rustpaper.video" => {
                    "GUI/linux/plasma-plugin".to_string()
                }
                "kwin-policy" => "GUI/linux/kwin-policy".to_string(),
                other => format!("GUI/linux/{}", other),
            };
            [d.join(&mapped), d.join("plasma").join(name), d.join(mapped)]
        })
        .find(|p| p.is_dir())
}

/// Install/update the RustPaper Plasma wallpaper plugin from the source tree when present.
/// Best-effort: never fails playback if KDE tooling is missing.
pub fn ensure_plasma_plugin() {
    if !is_kde_desktop() {
        return;
    }
    let Some(src) = source_plasma_dir("plasma-plugin") else {
        return;
    };
    let Some(home) = dirs::home_dir() else {
        return;
    };
    let dst = home.join(".local/share/plasma/wallpapers/org.rustpaper.video");
    let src_main = src.join("contents/ui/main.qml");
    let dst_main = dst.join("contents/ui/main.qml");
    let src_xml = src.join("contents/config/main.xml");
    let dst_xml = dst.join("contents/config/main.xml");
    let needs_update = match (fs::read(&src_main), fs::read(&dst_main)) {
        (Ok(a), Ok(b)) => a != b,
        (Ok(_), Err(_)) => true,
        _ => false,
    } || match (fs::read(&src_xml), fs::read(&dst_xml)) {
        (Ok(a), Ok(b)) => a != b,
        (Ok(_), Err(_)) => true,
        _ => false,
    };
    if !needs_update {
        return;
    }
    if dst.exists() {
        let _ = Command::new("kpackagetool6")
            .args(["--type", "Plasma/Wallpaper", "-u"])
            .arg(&src)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    } else {
        let _ = Command::new("kpackagetool6")
            .args(["--type", "Plasma/Wallpaper", "-i"])
            .arg(&src)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    // Fallback/manual copy for dev environments where kpackagetool6 is unavailable.
    if fs::read(&src_main).ok() != fs::read(&dst_main).ok() {
        let _ = fs::create_dir_all(dst.join("contents/ui"));
        let _ = fs::create_dir_all(dst.join("contents/config"));
        let _ = fs::copy(src.join("metadata.json"), dst.join("metadata.json"));
        let _ = fs::copy(src_main, dst_main);
        let _ = fs::copy(
            src.join("contents/config/main.xml"),
            dst.join("contents/config/main.xml"),
        );
    }
}

/// Install and enable the event-driven KWin watcher that writes `Paused` into
/// the Plasma wallpaper config whenever a fullscreen/maximized window covers the
/// desktop. Best-effort: never fails the GUI if KDE tooling is missing.
pub fn ensure_kwin_policy() {
    if !is_kde_desktop() {
        return;
    }
    let Some(script) = source_plasma_dir("kwin-policy") else {
        return;
    };
    let src_js = script.join("contents/main.js");
    let dst = dirs::home_dir().map(|h| h.join(".local/share/kwin/scripts/rustpaper-policy"));
    let dst_js = dst.as_ref().map(|d| d.join("contents/main.js"));
    let needs_update = match (
        fs::read(&src_js),
        dst_js.as_ref().and_then(|p| fs::read(p).ok()),
    ) {
        (Ok(a), Some(b)) => a != b,
        (Ok(_), None) => true,
        _ => false,
    };
    if needs_update {
        let installed = dst
            .as_ref()
            .map(|d| d.join("metadata.json").is_file())
            .unwrap_or(false);
        if installed {
            let _ = Command::new("kpackagetool6")
                .args(["--type", "KWin/Script", "-u"])
                .arg(&script)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        } else {
            let _ = Command::new("kpackagetool6")
                .args(["--type", "KWin/Script", "-i"])
                .arg(&script)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
        // Manual fallback copy.
        if let Some(dst) = dst.as_ref() {
            if fs::read(&src_js).ok() != fs::read(dst.join("contents/main.js")).ok() {
                let _ = fs::create_dir_all(dst.join("contents"));
                let _ = fs::copy(script.join("metadata.json"), dst.join("metadata.json"));
                let _ = fs::copy(&src_js, dst.join("contents/main.js"));
            }
        }
    }
    let _ = Command::new("kwriteconfig6")
        .args([
            "--file",
            "kwinrc",
            "--group",
            "Plugins",
            "--key",
            "rustpaper-policyEnabled",
            "true",
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let _ = Command::new("qdbus6")
        .args(["org.kde.kwin", "/KWin", "reconfigure"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// Apply video via the RustPaper Plasma wallpaper plugin (KDE Plasma Wayland/X11).
/// This renders inside the real desktop layer, so desktop icons and the desktop
/// right/left-click context menu behave normally.
pub fn try_start_plasma_plugin(cfg: &Config) -> Result<(), String> {
    if !is_kde_desktop() {
        return Err("Not a KDE Plasma session".into());
    }
    ensure_plasma_plugin();
    ensure_kwin_policy();
    // Stop any old layer-shell player first so two wallpapers don't fight.
    stop_layer_shell();
    // The plugin is persistent in Plasma config; disable the old systemd
    // autostart service to avoid launching a second layer-shell player on login.
    let _ = Command::new("systemctl")
        .args(["--user", "disable", "rustpaper.service"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    plasma_apply_video(&cfg.last_video, cfg.mute)
}

pub fn is_autostart_enabled() -> bool {
    if is_kde_desktop() && plasma_video_running() {
        return true;
    }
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
    if cfg.pause_on_battery {
        exec.push_str(" --pause-on-battery");
    }
    let hw = cfg.hwaccel.trim();
    if !hw.is_empty() && hw != "off" && hw != "none" {
        exec.push_str(&format!(" --hwaccel {}", hw));
    }
    let backend = cfg.backend.trim();
    if !backend.is_empty() {
        exec.push_str(&format!(" --backend {}", backend));
    }
    // `WantedBy=graphical-session.target` is what actually makes systemd wait for
    // the compositor/desktop session. `After=` alone is ignored when the service
    // is wanted by `default.target`, which starts long before Wayland is ready.
    format!(
        "[Unit]\nDescription=RustPaper live video wallpaper\nAfter=graphical-session.target\n\
         PartOf=graphical-session.target\n\
         StartLimitIntervalSec=60s\nStartLimitBurst=10\n\n\
         [Service]\nType=simple\n{}\nRestart=on-failure\nRestartSec=2\n\n\
         [Install]\nWantedBy=graphical-session.target\n",
        exec
    )
}

fn write_service(cfg: &Config) -> Result<(), String> {
    let service_dir = dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("systemd/user");
    fs::create_dir_all(&service_dir).map_err(|e| e.to_string())?;

    // Migrate existing installations that were enabled under `default.target`
    // (and therefore started before the compositor) to `graphical-session.target`.
    let was_enabled = Command::new("systemctl")
        .args(["--user", "is-enabled", "rustpaper.service"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .map(|o| {
            matches!(
                String::from_utf8_lossy(&o.stdout).trim(),
                "enabled" | "enabled-runtime"
            )
        })
        .unwrap_or(false);
    if was_enabled {
        let _ = Command::new("systemctl")
            .args(["--user", "disable", "rustpaper.service"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    let old_link = service_dir.join("default.target.wants/rustpaper.service");
    if old_link.symlink_metadata().is_ok() {
        let _ = fs::remove_file(old_link);
    }

    fs::write(service_dir.join("rustpaper.service"), unit_contents(cfg))
        .map_err(|e| e.to_string())?;
    let _ = Command::new("systemctl")
        .args(["--user", "daemon-reload"])
        .status();
    if was_enabled {
        let _ = Command::new("systemctl")
            .args(["--user", "enable", "rustpaper.service"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    Ok(())
}

pub fn write_autostart(cfg: &Config, _resource_dir: Option<&Path>) -> Result<(), String> {
    write_service(cfg)
}

fn wants_plasma(cfg: &Config) -> bool {
    match backend_override().as_str() {
        "layer-shell" => false,
        "plasma" | "plugin" => true,
        _ => matches!(
            cfg.backend.trim().to_lowercase().as_str(),
            "plasma" | "plugin"
        ),
    }
}

pub fn set_autostart(
    enabled: bool,
    cfg: &Config,
    _resource_dir: Option<&Path>,
) -> Result<(), String> {
    if enabled {
        if cfg.last_video.is_empty() {
            return Err("Pick a video before enabling autostart.".into());
        }
        if is_kde_desktop() && wants_plasma(cfg) {
            // Plasma plugin mode: Plasma persists the wallpaper itself. Disable the
            // legacy service and kill any layer-shell player so only ONE video starts.
            stop_layer_shell();
            let _ = Command::new("systemctl")
                .args(["--user", "disable", "rustpaper.service"])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            ensure_plasma_plugin();
            ensure_kwin_policy();
            return plasma_apply_video(&cfg.last_video, cfg.mute);
        }
        // Layer-shell mode (including KDE when av/ffmpeg/mpv backend is selected):
        // use exactly one systemd user service with the selected video/options.
        if is_kde_desktop() {
            plasma_restore_image();
        }
        let was_running = player_running().0;
        if was_running {
            stop_layer_shell();
        }
        write_service(cfg)?;
        let st = Command::new("systemctl")
            .args(["--user", "enable", "rustpaper.service"])
            .status()
            .map_err(|e| e.to_string())?;
        if !st.success() {
            return Err("systemctl enable failed".into());
        }
        if was_running {
            let _ = Command::new("systemctl")
                .args(["--user", "start", "rustpaper.service"])
                .status();
        }
    } else {
        let _ = Command::new("systemctl")
            .args(["--user", "disable", "rustpaper.service"])
            .status();
        // If running via Plasma plugin, disabling autostart means restore static wallpaper.
        if is_kde_desktop() && wants_plasma(cfg) {
            stop_layer_shell();
            plasma_restore_image();
        }
    }
    Ok(())
}

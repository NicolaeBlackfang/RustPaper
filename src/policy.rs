//! Low-power display policy: pause the decoder when the wallpaper is not visible.
//!
//! On KDE Plasma, fullscreen/covered detection is event-driven via the small
//! `rustpaper-policy` KWin script installed with RustPaper; it writes a `Paused`
//! flag into the Plasma wallpaper config that both the QML plugin and this
//! player read cheaply (~8 ms via qdbus6). On Windows, all checks are direct
//! Win32 calls. No extra daemon or busy polling loops are used.

#[cfg(target_os = "linux")]
use std::sync::OnceLock;
use std::time::{Duration, Instant};

const CHECK_INTERVAL: Duration = Duration::from_millis(750);

#[allow(dead_code)] // fields are used by the Windows check
#[derive(Clone, Copy, Debug)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

pub struct Policy {
    pause_on_battery: bool,
    last_check: Option<Instant>,
    reason: Option<&'static str>,
}

impl Policy {
    pub fn new(pause_on_battery: bool) -> Self {
        Self {
            pause_on_battery,
            last_check: None,
            reason: None,
        }
    }

    /// Current pause reason, refreshed at most once per `CHECK_INTERVAL`.
    pub fn check(&mut self, screen: Rect) -> Option<&'static str> {
        let now = Instant::now();
        if self
            .last_check
            .map(|t| now.duration_since(t) < CHECK_INTERVAL)
            .unwrap_or(false)
        {
            return self.reason;
        }
        self.last_check = Some(now);
        self.reason = platform_check(screen, self.pause_on_battery);
        self.reason
    }
}

#[cfg(target_os = "linux")]
fn platform_check(_screen: Rect, pause_on_battery: bool) -> Option<&'static str> {
    let kde = std::env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .to_uppercase()
        .contains("KDE")
        || std::env::var("KDE_SESSION_VERSION").is_ok();

    if kde && plasma_paused() {
        return Some("fullscreen / covered desktop");
    }
    if screensaver_active() {
        return Some("screen locked");
    }
    if pause_on_battery && on_battery() {
        return Some("on battery");
    }
    None
}

#[cfg(target_os = "linux")]
fn qdbus_bin() -> &'static str {
    static BIN: OnceLock<&'static str> = OnceLock::new();
    BIN.get_or_init(|| {
        for candidate in ["qdbus6", "qdbus-qt6", "qdbus"] {
            let ok = std::process::Command::new(candidate)
                .args([
                    "org.kde.plasmashell",
                    "/PlasmaShell",
                    "org.freedesktop.DBus.Peer.Ping",
                ])
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            if ok {
                return candidate;
            }
        }
        "qdbus6"
    })
}

#[cfg(target_os = "linux")]
fn qdbus(args: &[&str]) -> Option<String> {
    let out = std::process::Command::new(qdbus_bin())
        .args(args)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    if out.status.success() {
        Some(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        None
    }
}

#[cfg(target_os = "linux")]
fn plasma_paused() -> bool {
    let script = r#"var d = desktops()[0];
d.currentConfigGroup = Array("Wallpaper", "org.rustpaper.video", "General");
var p = d.readConfig("Paused");
print(p === true || p === "true" ? "yes" : "no");"#;
    qdbus(&[
        "org.kde.plasmashell",
        "/PlasmaShell",
        "org.kde.PlasmaShell.evaluateScript",
        script,
    ])
    .map(|s| s.trim() == "yes")
    .unwrap_or(false)
}

/// `GetActive` on the session bus is ~6 ms; safe to poll at ~1 Hz.
#[cfg(target_os = "linux")]
fn screensaver_active() -> bool {
    qdbus(&[
        "org.freedesktop.ScreenSaver",
        "/ScreenSaver",
        "org.freedesktop.ScreenSaver.GetActive",
    ])
    .map(|s| s.trim() == "true")
    .unwrap_or(false)
}

#[cfg(target_os = "linux")]
fn on_battery() -> bool {
    let out = std::process::Command::new(qdbus_bin())
        .args([
            "--system",
            "org.freedesktop.UPower",
            "/org/freedesktop/UPower",
            "org.freedesktop.DBus.Properties.Get",
            "org.freedesktop.UPower",
            "OnBattery",
        ])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .output()
        .ok();
    match out {
        Some(o) => o.status.success() && String::from_utf8_lossy(&o.stdout).trim() == "true",
        None => false,
    }
}

#[cfg(target_os = "windows")]
fn platform_check(screen: Rect, pause_on_battery: bool) -> Option<&'static str> {
    use windows_sys::Win32::Foundation::{FALSE, HWND, RECT};
    use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
    use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    use windows_sys::Win32::System::StationsAndDesktops::{
        CloseDesktop, OpenInputDesktop, DESKTOP_READOBJECTS,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowRect};

    unsafe {
        // Locked desktop / secure logon screen: no visible desktop to render to.
        let desk = OpenInputDesktop(0, FALSE, DESKTOP_READOBJECTS);
        if desk.is_null() {
            return Some("screen locked");
        }
        CloseDesktop(desk);

        let fg: HWND = GetForegroundWindow();
        if !fg.is_null() {
            let mut cloaked: i32 = 0;
            let cloaked_ok = DwmGetWindowAttribute(
                fg,
                DWMWA_CLOAKED as u32,
                &mut cloaked as *mut i32 as *mut std::ffi::c_void,
                std::mem::size_of::<i32>() as u32,
            ) == 0;
            if cloaked_ok && cloaked != 0 {
                return Some("occluded window");
            }
            let mut r = RECT::default();
            if GetWindowRect(fg, &mut r) != 0 {
                let covers = r.left <= screen.x + 4
                    && r.top <= screen.y + 4
                    && r.right >= screen.x + screen.width - 4
                    && r.bottom >= screen.y + screen.height - 4;
                if covers {
                    return Some("fullscreen / covered desktop");
                }
            }
        }

        if pause_on_battery {
            let mut st = SYSTEM_POWER_STATUS::default();
            if GetSystemPowerStatus(&mut st) != 0 && st.ACLineStatus == 0 {
                return Some("on battery");
            }
        }
    }
    let _ = screen.width;
    None
}

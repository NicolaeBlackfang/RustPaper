use std::ffi::c_void;
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::{LPARAM, RECT};
use windows_sys::Win32::Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, MONITORINFOEXW};
use windows_sys::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, SetProcessDPIAware, SM_CMONITORS, SM_CXSCREEN, SM_CXVIRTUALSCREEN,
    SM_CYSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
};

const MONITORINFOF_PRIMARY: u32 = 1;

#[derive(Clone, Debug)]
pub struct ScreenRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub name: String,
    pub primary: bool,
}

/// Opt into per-monitor DPI awareness so physical pixel sizes are accurate on Win10/11.
pub fn enable_dpi_awareness() {
    unsafe {
        if SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) == 0 {
            SetProcessDPIAware();
        }
    }
}

pub fn all_screens() -> Vec<ScreenRect> {
    let mut screens: Vec<ScreenRect> = Vec::new();
    unsafe {
        EnumDisplayMonitors(
            null_mut(),
            null_mut(),
            Some(enum_monitor),
            &mut screens as *mut Vec<ScreenRect> as LPARAM,
        );
    }
    if screens.is_empty() {
        screens.push(ScreenRect {
            x: 0,
            y: 0,
            width: unsafe { GetSystemMetrics(SM_CXSCREEN) }.max(1),
            height: unsafe { GetSystemMetrics(SM_CYSCREEN) }.max(1),
            name: "Primary".into(),
            primary: true,
        });
    }
    screens
}

unsafe extern "system" fn enum_monitor(
    monitor: *mut c_void,
    _hdc: *mut c_void,
    _clip: *mut RECT,
    data: LPARAM,
) -> i32 {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    if GetMonitorInfoW(monitor, &mut info.monitorInfo as *mut _) != 0 {
        let rc = info.monitorInfo.rcMonitor;
        let name = String::from_utf16_lossy(&info.szDevice)
            .trim_end_matches('\0')
            .to_string();
        let screens = &mut *(data as *mut Vec<ScreenRect>);
        screens.push(ScreenRect {
            x: rc.left,
            y: rc.top,
            width: (rc.right - rc.left).max(1),
            height: (rc.bottom - rc.top).max(1),
            name,
            primary: (info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY) != 0,
        });
    }
    1
}

/// Resolve `--output`: empty = primary, "all" = virtual desktop, device name or 1-based index.
pub fn resolve(want: &Option<String>, screens: &[ScreenRect]) -> ScreenRect {
    if let Some(spec) = want.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        if spec.eq_ignore_ascii_case("all") {
            unsafe {
                return ScreenRect {
                    x: GetSystemMetrics(SM_XVIRTUALSCREEN),
                    y: GetSystemMetrics(SM_YVIRTUALSCREEN),
                    width: GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1),
                    height: GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1),
                    name: "All screens".into(),
                    primary: false,
                };
            }
        }
        if let Ok(idx) = spec.parse::<usize>() {
            if idx >= 1 && idx <= screens.len() {
                return screens[idx - 1].clone();
            }
        }
        if let Some(found) = screens.iter().find(|s| s.name.eq_ignore_ascii_case(spec)) {
            return found.clone();
        }
        let names: Vec<_> = screens
            .iter()
            .enumerate()
            .map(|(i, s)| format!("{} ({})", i + 1, s.name))
            .collect();
        eprintln!(
            "Output '{}' not found. Available: {:?}. Using primary.",
            spec, names
        );
    }
    screens
        .iter()
        .find(|s| s.primary)
        .or_else(|| screens.first())
        .cloned()
        .expect("no monitors found")
}

pub fn describe(screen: &ScreenRect) -> String {
    let monitors = unsafe { GetSystemMetrics(SM_CMONITORS) };
    format!(
        "{} ({}x{} @ {},{}; {} monitor(s))",
        screen.name, screen.width, screen.height, screen.x, screen.y, monitors
    )
}

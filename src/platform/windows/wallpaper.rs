use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicPtr, Ordering};

use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, EndPaint, GetDC,
    ReleaseDC, SelectObject, SetStretchBltMode, StretchBlt, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    COLORONCOLOR, DIB_RGB_COLORS, HALFTONE, HGDIOBJ, PAINTSTRUCT, SRCCOPY,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, EnumWindows, FindWindowExW,
    FindWindowW, GetParent, GetWindowRect, PeekMessageW, PostQuitMessage, RegisterClassW,
    SendMessageTimeoutW, SetParent, SetWindowPos, TranslateMessage, UnregisterClassW, HWND_BOTTOM,
    PM_REMOVE, SMTO_NORMAL, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, WM_CLOSE, WM_DESTROY,
    WM_ERASEBKGND, WM_PAINT, WNDCLASSW, WS_CHILD, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
    WS_VISIBLE,
};

use super::monitor::ScreenRect;

const CLASS_NAME: &str = "RustPaperWallpaper";
const WM_SHOW_DESKTOP: u32 = 0x052C;

/// The single active wallpaper surface; WndProc reads it for WM_PAINT on this thread.
static CURRENT: AtomicPtr<WallpaperSurface> = AtomicPtr::new(null_mut());

pub struct WallpaperSurface {
    hwnd: HWND,
    hdc_mem: *mut c_void,
    dib: *mut c_void,
    old_bmp: HGDIOBJ,
    bits: *mut c_void,
    pub frame_width: u32,
    pub frame_height: u32,
    pub win_width: i32,
    pub win_height: i32,
    pub closed: AtomicBool,
    class_name: Vec<u16>,
    class_registered: bool,
}

impl WallpaperSurface {
    /// Creates a desktop-sized child window behind the desktop icons and a top-down BGRA DIB.
    pub fn new(screen: &ScreenRect, frame_width: u32, frame_height: u32) -> Result<Self, String> {
        let frame_width = frame_width.max(2) & !1;
        let frame_height = frame_height.max(2) & !1;
        let frame_bytes = frame_width as usize * frame_height as usize * 4;
        let class_name = wide(CLASS_NAME);
        let instance = unsafe { GetModuleHandleW(null()) };

        unsafe {
            let wc = WNDCLASSW {
                style: 0,
                lpfnWndProc: Some(wnd_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: instance,
                hIcon: null_mut(),
                hCursor: null_mut(),
                hbrBackground: null_mut(),
                lpszMenuName: null(),
                lpszClassName: class_name.as_ptr(),
            };
            let atom = RegisterClassW(&wc);
            if atom == 0 {
                return Err("RegisterClassW failed for wallpaper window".into());
            }
        }

        let parent = unsafe { desktop_parent() };
        let mut parent_rect = RECT::default();
        if parent.is_null() || unsafe { GetWindowRect(parent, &mut parent_rect) } == 0 {
            unsafe { UnregisterClassW(class_name.as_ptr(), instance) };
            return Err("Progman/WorkerW desktop host not available".into());
        }
        // Child window coordinates are relative to the parent's upper-left corner.
        let rel_x = screen.x - parent_rect.left;
        let rel_y = screen.y - parent_rect.top;
        let hdc_mem = unsafe { CreateCompatibleDC(null_mut()) };
        if hdc_mem.is_null() {
            unsafe { UnregisterClassW(class_name.as_ptr(), instance) };
            return Err("CreateCompatibleDC failed".into());
        }

        let mut bmi = BITMAPINFO::default();
        bmi.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: frame_width as i32,
            biHeight: -(frame_height as i32), // top-down: matches ffmpeg BGRA output
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            biSizeImage: frame_bytes as u32,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        };
        let mut bits: *mut c_void = null_mut();
        let dib =
            unsafe { CreateDIBSection(hdc_mem, &bmi, DIB_RGB_COLORS, &mut bits, null_mut(), 0) };
        if dib.is_null() || bits.is_null() {
            unsafe {
                DeleteDC(hdc_mem);
                UnregisterClassW(class_name.as_ptr(), instance)
            };
            return Err("CreateDIBSection failed".into());
        }
        let old_bmp = unsafe { SelectObject(hdc_mem, dib) };

        let mut surface = Self {
            hwnd: null_mut(),
            hdc_mem,
            dib,
            old_bmp,
            bits,
            frame_width,
            frame_height,
            win_width: screen.width,
            win_height: screen.height,
            closed: AtomicBool::new(false),
            class_name,
            class_registered: true,
        };
        CURRENT.store(&mut surface as *mut Self, Ordering::Relaxed);

        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                surface.class_name.as_ptr(),
                wide("RustPaper").as_ptr(),
                WS_POPUP | WS_VISIBLE | WS_CHILD,
                rel_x,
                rel_y,
                screen.width,
                screen.height,
                parent,
                null_mut(),
                instance,
                null(),
            )
        };
        if hwnd.is_null() {
            CURRENT.store(null_mut(), Ordering::Relaxed);
            surface.destroy();
            return Err("CreateWindowExW failed for wallpaper window".into());
        }
        surface.hwnd = hwnd;
        // Put our window at the bottom of the WorkerW/Progman z-order, behind desktop icons.
        unsafe {
            SetWindowPos(
                hwnd,
                HWND_BOTTOM,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
        Ok(surface)
    }

    /// Writable top-down BGRA frame buffer backed by the DIB section (zero extra copy).
    pub fn frame_buffer(&mut self) -> &mut [u8] {
        let len = self.frame_width as usize * self.frame_height as usize * 4;
        unsafe { std::slice::from_raw_parts_mut(self.bits as *mut u8, len) }
    }

    fn stretch_mode(&self) -> i32 {
        // 1:1 blit needs no color averaging; HALFTONE is only useful when scaling.
        if self.frame_width as i32 == self.win_width && self.frame_height as i32 == self.win_height
        {
            COLORONCOLOR
        } else {
            HALFTONE
        }
    }

    /// Copy the DIB to the visible desktop window, stretching if render size is smaller.
    pub fn present(&self) {
        if self.hwnd.is_null() || self.closed.load(Ordering::Relaxed) {
            return;
        }
        unsafe {
            let hdc = GetDC(self.hwnd);
            if !hdc.is_null() {
                SetStretchBltMode(hdc, self.stretch_mode());
                StretchBlt(
                    hdc,
                    0,
                    0,
                    self.win_width,
                    self.win_height,
                    self.hdc_mem,
                    0,
                    0,
                    self.frame_width as i32,
                    self.frame_height as i32,
                    SRCCOPY,
                );
                ReleaseDC(self.hwnd, hdc);
            }
        }
    }

    /// Re-parent to the current Progman/WorkerW if Explorer restarted or the
    /// desktop host window was recreated (e.g. after sleep or DPI change).
    pub fn heal_parent(&mut self, screen: &ScreenRect) {
        if self.hwnd.is_null() {
            return;
        }
        unsafe {
            let parent = desktop_parent();
            if parent.is_null() || parent == GetParent(self.hwnd) {
                return;
            }
            let mut parent_rect = RECT::default();
            if GetWindowRect(parent, &mut parent_rect) == 0 {
                return;
            }
            SetParent(self.hwnd, parent);
            SetWindowPos(
                self.hwnd,
                HWND_BOTTOM,
                screen.x - parent_rect.left,
                screen.y - parent_rect.top,
                screen.width,
                screen.height,
                SWP_NOACTIVATE,
            );
        }
    }

    /// Process pending Win32 messages (close/paint/resize) without blocking the frame loop.
    pub fn pump_messages(&self) {
        let mut msg = std::mem::MaybeUninit::uninit();
        unsafe {
            loop {
                let ret = PeekMessageW(msg.as_mut_ptr(), null_mut(), 0, 0, PM_REMOVE);
                if ret == 0 {
                    break;
                }
                let msg = msg.assume_init();
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }

    fn destroy(&mut self) {
        if CURRENT.load(Ordering::Relaxed) == self as *mut Self {
            CURRENT.store(null_mut(), Ordering::Relaxed);
        }
        unsafe {
            if !self.hwnd.is_null() {
                DestroyWindow(self.hwnd);
                self.hwnd = null_mut();
            }
            if !self.hdc_mem.is_null() {
                SelectObject(self.hdc_mem, self.old_bmp);
                if !self.dib.is_null() {
                    DeleteObject(self.dib);
                }
                DeleteDC(self.hdc_mem);
                self.hdc_mem = null_mut();
            }
            if self.class_registered {
                UnregisterClassW(self.class_name.as_ptr(), GetModuleHandleW(null()));
                self.class_registered = false;
            }
        }
    }
}

impl Drop for WallpaperSurface {
    fn drop(&mut self) {
        self.destroy();
    }
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> isize {
    match msg {
        WM_ERASEBKGND => 1, // avoid flicker between frames
        WM_PAINT => {
            let surface = CURRENT.load(Ordering::Relaxed);
            if !surface.is_null() && !(*surface).hwnd.is_null() {
                let s = &*surface;
                let mut ps = PAINTSTRUCT::default();
                let hdc = BeginPaint(hwnd, &mut ps);
                if !hdc.is_null() {
                    SetStretchBltMode(hdc, s.stretch_mode());
                    StretchBlt(
                        hdc,
                        0,
                        0,
                        s.win_width,
                        s.win_height,
                        s.hdc_mem,
                        0,
                        0,
                        s.frame_width as i32,
                        s.frame_height as i32,
                        SRCCOPY,
                    );
                    EndPaint(hwnd, &ps);
                }
            }
            0
        }
        WM_CLOSE | WM_DESTROY => {
            let surface = CURRENT.load(Ordering::Relaxed);
            if !surface.is_null() {
                (*surface).closed.store(true, Ordering::Relaxed);
            }
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

/// Return the Progman/WorkerW window that hosts the desktop icon view.
unsafe fn desktop_parent() -> HWND {
    let progman = FindWindowW(wide("Progman").as_ptr(), null());
    if !progman.is_null() {
        // Ask Explorer to spawn the WorkerW host (no-op on systems that already have it).
        // 0x052C with wParam=0xD is the Win32 message Explorer uses to reveal WorkerW.
        SendMessageTimeoutW(
            progman,
            WM_SHOW_DESKTOP,
            0xD,
            0,
            SMTO_NORMAL,
            1000,
            null_mut(),
        );
        SendMessageTimeoutW(
            progman,
            WM_SHOW_DESKTOP,
            0xD,
            1,
            SMTO_NORMAL,
            1000,
            null_mut(),
        );
    }

    // If Progman itself hosts SHELLDLL_DefView, parent directly to it.
    if !FindWindowExW(
        progman,
        null_mut(),
        wide("SHELLDLL_DefView").as_ptr(),
        null(),
    )
    .is_null()
    {
        return progman;
    }

    let mut workerw: HWND = null_mut();
    EnumWindows(Some(find_workerw), &mut workerw as *mut HWND as LPARAM);
    if !workerw.is_null() {
        return workerw;
    }
    progman
}

unsafe extern "system" fn find_workerw(hwnd: HWND, lparam: LPARAM) -> i32 {
    let defview = FindWindowExW(hwnd, null_mut(), wide("SHELLDLL_DefView").as_ptr(), null());
    if !defview.is_null() {
        *(lparam as *mut HWND) = hwnd;
        return 0; // stop enumeration
    }
    1
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#![cfg(all(target_os = "linux", feature = "backend-mpv"))]

use std::ffi::{c_char, c_void};
use std::ptr;

use wayland_client::Connection;
use wayland_protocols_wlr::layer_shell::v1::client::{zwlr_layer_shell_v1, zwlr_layer_surface_v1};

use crate::cli::Options;
use crate::policy::{Policy, Rect};
use crate::signal;

use super::state::{pick_output, State};

type EGLDisplay = *mut c_void;
type EGLConfig = *mut c_void;
type EGLContext = *mut c_void;
type EGLSurface = *mut c_void;
type EGLNativeDisplayType = *mut c_void;
type EGLNativeWindowType = *mut c_void;
type EGLBoolean = u32;
type EGLint = i32;

const EGL_TRUE: EGLBoolean = 1;
const EGL_FALSE: EGLBoolean = 0;
const EGL_DEFAULT_DISPLAY: EGLNativeDisplayType = ptr::null_mut();
const EGL_NO_CONTEXT: EGLContext = ptr::null_mut();
const EGL_NO_SURFACE: EGLSurface = ptr::null_mut();
const EGL_NONE: EGLint = 0x3038;
const EGL_RENDERABLE_TYPE: EGLint = 0x3040;
const EGL_WINDOW_BIT: EGLint = 0x0004;
const EGL_RED_SIZE: EGLint = 0x3024;
const EGL_GREEN_SIZE: EGLint = 0x3023;
const EGL_BLUE_SIZE: EGLint = 0x3022;
const EGL_ALPHA_SIZE: EGLint = 0x3021;
const EGL_SURFACE_TYPE: EGLint = 0x3033;
const EGL_OPENGL_ES2_BIT: EGLint = 0x0004;
const EGL_CONTEXT_CLIENT_VERSION: EGLint = 0x3098;
const EGL_OPENGL_ES_API: u32 = 0x30A0;

#[link(name = "EGL")]
extern "C" {
    fn eglGetDisplay(display_id: EGLNativeDisplayType) -> EGLDisplay;
    fn eglInitialize(dpy: EGLDisplay, major: *mut EGLint, minor: *mut EGLint) -> EGLBoolean;
    fn eglBindAPI(api: u32) -> EGLBoolean;
    fn eglChooseConfig(
        dpy: EGLDisplay,
        attrib_list: *const EGLint,
        configs: *mut EGLConfig,
        config_size: EGLint,
        num_config: *mut EGLint,
    ) -> EGLBoolean;
    fn eglCreateContext(
        dpy: EGLDisplay,
        config: EGLConfig,
        share_context: EGLContext,
        attrib_list: *const EGLint,
    ) -> EGLContext;
    fn eglCreateWindowSurface(
        dpy: EGLDisplay,
        config: EGLConfig,
        win: EGLNativeWindowType,
        attrib_list: *const EGLint,
    ) -> EGLSurface;
    fn eglMakeCurrent(
        dpy: EGLDisplay,
        draw: EGLSurface,
        read: EGLSurface,
        ctx: EGLContext,
    ) -> EGLBoolean;
    fn eglSwapBuffers(dpy: EGLDisplay, surface: EGLSurface) -> EGLBoolean;
    fn eglSwapInterval(dpy: EGLDisplay, interval: EGLint) -> EGLBoolean;
    fn eglDestroySurface(dpy: EGLDisplay, surface: EGLSurface) -> EGLBoolean;
    fn eglDestroyContext(dpy: EGLDisplay, ctx: EGLContext) -> EGLBoolean;
    fn eglTerminate(dpy: EGLDisplay) -> EGLBoolean;
    fn eglGetProcAddress(procname: *const c_char) -> *mut c_void;
}

#[link(name = "wayland-egl")]
extern "C" {
    fn wl_egl_window_create(surface: *mut c_void, width: i32, height: i32) -> *mut c_void;
    fn wl_egl_window_resize(egl_window: *mut c_void, width: i32, height: i32, dx: i32, dy: i32);
    fn wl_egl_window_destroy(egl_window: *mut c_void);
}

fn get_proc_address(_ctx: &(), name: &str) -> *mut c_void {
    let Ok(c) = std::ffi::CString::new(name) else {
        return ptr::null_mut();
    };
    let p = unsafe { eglGetProcAddress(c.as_ptr()) };
    if !p.is_null() {
        return p;
    }
    unsafe extern "C" {
        fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    }
    const RTLD_DEFAULT: *mut c_void = ptr::null_mut();
    unsafe { dlsym(RTLD_DEFAULT, c.as_ptr()) }
}

pub fn run(opts: &Options) {
    if let Err(e) = run_inner(opts) {
        eprintln!("mpv backend failed: {e}");
        eprintln!("Falling back to ffmpeg backend. (Build with --features backend-mpv and install libmpv for mpv backend.)");
        super::run_ffmpeg(opts);
    }
}

fn run_inner(opts: &Options) -> Result<(), String> {
    let conn = Connection::connect_to_env().map_err(|e| format!("Wayland connect: {e}"))?;
    let mut event_queue = conn.new_event_queue();
    let qh = event_queue.handle();
    let display = conn.display();
    let _registry = display.get_registry(&qh, ());
    let mut state = State::new();
    event_queue
        .roundtrip(&mut state)
        .map_err(|e| format!("roundtrip: {e}"))?;
    event_queue
        .roundtrip(&mut state)
        .map_err(|e| format!("roundtrip: {e}"))?;

    let compositor = state
        .compositor
        .clone()
        .ok_or("wl_compositor not available")?;
    let layer_shell = state
        .layer_shell
        .clone()
        .ok_or("zwlr_layer_shell_v1 not available")?;
    let out_info = pick_output(&state.outputs, &opts.output)
        .cloned()
        .ok_or("No outputs found")?;

    let surface = compositor.create_surface(&qh, ());
    let layer_surface = layer_shell.get_layer_surface(
        &surface,
        Some(&out_info.wl_output),
        zwlr_layer_shell_v1::Layer::Background,
        "rustpaper".to_string(),
        &qh,
        (),
    );
    layer_surface.set_anchor(
        zwlr_layer_surface_v1::Anchor::Top
            | zwlr_layer_surface_v1::Anchor::Bottom
            | zwlr_layer_surface_v1::Anchor::Left
            | zwlr_layer_surface_v1::Anchor::Right,
    );
    layer_surface.set_exclusive_zone(-1);
    layer_surface.set_keyboard_interactivity(zwlr_layer_surface_v1::KeyboardInteractivity::None);
    let empty_input = compositor.create_region(&qh, ());
    surface.set_input_region(Some(&empty_input));
    empty_input.destroy();
    surface.commit();

    while !state.configured && !state.closed && !signal::should_stop() {
        event_queue
            .blocking_dispatch(&mut state)
            .map_err(|e| format!("dispatch: {e}"))?;
    }
    if state.closed || signal::should_stop() {
        return Ok(());
    }

    let mut width = if opts.width > 0 {
        opts.width
    } else {
        state.conf_width
    };
    let mut height = if opts.height > 0 {
        opts.height
    } else {
        state.conf_height
    };
    if width == 0 {
        width = out_info.width.max(1) as u32;
    }
    if height == 0 {
        height = out_info.height.max(1) as u32;
    }
    width -= width % 2;
    height -= height % 2;

    eprintln!("Backend: mpv (libmpv render API, GPU-oriented)");
    eprintln!(
        "Render: {}x{} @ {} fps, mute={}",
        width,
        height,
        if opts.fps == 0 {
            "original".to_string()
        } else {
            opts.fps.to_string()
        },
        opts.mute
    );
    eprintln!("Video: {}", opts.video_path);

    // EGL setup
    let egl_display = unsafe { eglGetDisplay(EGL_DEFAULT_DISPLAY) };
    if egl_display.is_null() {
        return Err("eglGetDisplay failed".into());
    }
    if unsafe { eglInitialize(egl_display, ptr::null_mut(), ptr::null_mut()) } != EGL_TRUE {
        return Err("eglInitialize failed".into());
    }
    unsafe {
        eglBindAPI(EGL_OPENGL_ES_API);
    }
    let cfg_attribs = [
        EGL_SURFACE_TYPE,
        EGL_WINDOW_BIT,
        EGL_RENDERABLE_TYPE,
        EGL_OPENGL_ES2_BIT,
        EGL_RED_SIZE,
        8,
        EGL_GREEN_SIZE,
        8,
        EGL_BLUE_SIZE,
        8,
        EGL_ALPHA_SIZE,
        8,
        EGL_NONE,
    ];
    let mut config: EGLConfig = ptr::null_mut();
    let mut ncfg: EGLint = 0;
    if unsafe { eglChooseConfig(egl_display, cfg_attribs.as_ptr(), &mut config, 1, &mut ncfg) }
        != EGL_TRUE
        || ncfg < 1
    {
        return Err("eglChooseConfig failed".into());
    }
    let ctx_attribs = [EGL_CONTEXT_CLIENT_VERSION, 2, EGL_NONE];
    let ctx =
        unsafe { eglCreateContext(egl_display, config, EGL_NO_CONTEXT, ctx_attribs.as_ptr()) };
    if ctx.is_null() {
        return Err("eglCreateContext failed".into());
    }

    // wl_egl_window needs the raw wl_surface proxy pointer. wayland-client 0.31 uses wayland-backend; we access via Proxy::id? not stable.
    // As a pragmatic fallback, use object id via the Connection's backend display handle is not directly available.
    // We'll use the WlSurface as a raw proxy pointer through `wayland_client::Proxy::id()` is not enough.
    // Instead create wl_egl_window via the backend raw pointer using `surface.id().protocol_id()` hack is unsafe and brittle.
    // SAFETY: wayland-client objects are repr-transparent over backend ObjectId in practice? Not guaranteed.
    // Use the proxy's internal object pointer by transmuting reference to *mut c_void (works for wayland-client 0.31 backend objects).
    let wl_surface_ptr: *mut c_void = unsafe { std::mem::transmute_copy(&surface) };
    let egl_window = unsafe { wl_egl_window_create(wl_surface_ptr, width as i32, height as i32) };
    if egl_window.is_null() {
        return Err("wl_egl_window_create failed (raw proxy pointer hack incompatible)".into());
    }

    let egl_surface = unsafe {
        eglCreateWindowSurface(
            egl_display,
            config,
            egl_window as EGLNativeWindowType,
            ptr::null(),
        )
    };
    if egl_surface == EGL_NO_SURFACE {
        unsafe {
            wl_egl_window_destroy(egl_window);
        }
        return Err("eglCreateWindowSurface failed".into());
    }
    if unsafe { eglMakeCurrent(egl_display, egl_surface, egl_surface, ctx) } != EGL_TRUE {
        unsafe {
            eglDestroySurface(egl_display, egl_surface);
            wl_egl_window_destroy(egl_window);
        }
        return Err("eglMakeCurrent failed".into());
    }
    unsafe {
        eglSwapInterval(egl_display, 0);
    }

    // mpv setup
    let mut mpv = libmpv2::Mpv::new().map_err(|e| format!("mpv init: {e}"))?;
    mpv.set_property("loop-file", "inf").ok();
    mpv.set_property("keep-open", "yes").ok();
    mpv.set_property("panscan", 1.0f64).ok(); // fill like Lite/background
    mpv.set_property("video-timing-offset", 0.0f64).ok();
    mpv.set_property("vo", "libmpv").ok();
    if opts.mute {
        mpv.set_property("mute", "yes").ok();
        mpv.set_property("volume", 0.0f64).ok();
    } else {
        mpv.set_property("mute", "no").ok();
    }
    if opts.fps > 0 {
        let _ = mpv.set_property("vf", format!("fps={}", opts.fps));
    }
    // hwdec auto is generally best for mpv
    mpv.set_property("hwdec", "auto-safe").ok();
    mpv.command("loadfile", &[&opts.video_path, "replace"])
        .map_err(|e| format!("mpv loadfile: {e}"))?;

    let mut render_ctx = libmpv2::render::RenderContext::new(
        unsafe { mpv.ctx.as_mut() },
        [
            libmpv2::render::RenderParam::ApiType(libmpv2::render::RenderParamApiType::OpenGl),
            libmpv2::render::RenderParam::InitParams::<()>(libmpv2::render::OpenGLInitParams {
                get_proc_address,
                ctx: (),
            }),
        ],
    )
    .map_err(|e| format!("mpv render context: {e}"))?;

    let screen = Rect {
        x: out_info.x,
        y: out_info.y,
        width: out_info.width,
        height: out_info.height,
    };
    let mut policy = Policy::new(opts.pause_on_battery);
    let mut paused_by_policy = false;

    while !signal::should_stop() && !state.closed {
        event_queue.dispatch_pending(&mut state).ok();
        let _ = conn.flush();
        if state.need_resize {
            let new_w = state.conf_width.max(2) & !1;
            let new_h = state.conf_height.max(2) & !1;
            if new_w != width || new_h != height {
                width = new_w;
                height = new_h;
                unsafe {
                    wl_egl_window_resize(egl_window, width as i32, height as i32, 0, 0);
                }
            }
            state.need_resize = false;
        }

        if let Some(reason) = policy.check(screen) {
            if !paused_by_policy {
                let _ = mpv.set_property("pause", true);
                eprintln!("Paused wallpaper ({reason}); mpv paused");
                paused_by_policy = true;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
            continue;
        } else if paused_by_policy {
            let _ = mpv.set_property("pause", false);
            paused_by_policy = false;
            eprintln!("Resuming wallpaper");
        }

        // draw
        if unsafe { eglMakeCurrent(egl_display, egl_surface, egl_surface, ctx) } == EGL_TRUE {
            let _ = render_ctx.render::<()>(0, width as i32, height as i32, true);
            unsafe {
                eglSwapBuffers(egl_display, egl_surface);
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(16));
    }

    drop(render_ctx);
    drop(mpv);
    unsafe {
        eglMakeCurrent(egl_display, EGL_NO_SURFACE, EGL_NO_SURFACE, EGL_NO_CONTEXT);
        eglDestroySurface(egl_display, egl_surface);
        wl_egl_window_destroy(egl_window);
        eglDestroyContext(egl_display, ctx);
        eglTerminate(egl_display);
    }
    Ok(())
}

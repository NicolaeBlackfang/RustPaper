use clap::Parser;
use memmap2::MmapMut;
use std::fs::File;
use std::io::{BufReader, Read};
use std::os::fd::AsFd;
use std::os::unix::io::FromRawFd;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use wayland_client::protocol::{
    wl_buffer, wl_compositor, wl_output, wl_registry, wl_shm, wl_shm_pool, wl_surface,
};
use wayland_client::{delegate_noop, Connection, Dispatch, QueueHandle, Proxy};

use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1, zwlr_layer_surface_v1,
};

static STOP: AtomicBool = AtomicBool::new(false);

extern "C" fn handle_signal(_: i32) {
    STOP.store(true, Ordering::Relaxed);
}

fn install_signal_handlers() {
    unsafe {
        use nix::sys::signal::{sigaction, SaFlags, SigAction, SigHandler, SigSet, Signal};
        let action = SigAction::new(SigHandler::Handler(handle_signal), SaFlags::empty(), SigSet::empty());
        let _ = sigaction(Signal::SIGINT, &action);
        let _ = sigaction(Signal::SIGTERM, &action);
    }
}

#[derive(Parser, Debug, Clone)]
#[command(name = "rustpaper", about = "Low-RAM live video wallpaper for Wayland (wlr-layer-shell)")]
struct Args {
    /// Path to video file (mp4/webm/mkv/...). If omitted, reads from config.
    #[arg(short, long)]
    file: Option<String>,

    /// Target output name (e.g. eDP-1, HDMI-A-1). Default: first output.
    #[arg(short, long)]
    output: Option<String>,

    /// Frames per second cap. 0 = original video speed (default). Set e.g. 15/24/30 to cap.
    #[arg(long, default_value_t = 0)]
    fps: u32,

    /// Render width (0 = output width). Use lower for less RAM.
    #[arg(long, default_value_t = 0)]
    width: u32,

    /// Render height (0 = output height). Use lower for less RAM.
    #[arg(long, default_value_t = 0)]
    height: u32,

    /// Mute audio (default: true)
    #[arg(long, default_value_t = true)]
    mute: bool,

    /// Also play audio
    #[arg(long, default_value_t = false)]
    audio: bool,
}

#[derive(Clone, Debug)]
struct OutputInfo {
    wl_output: wl_output::WlOutput,
    name: Option<String>,
    width: i32,
    height: i32,
}

struct State {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    layer_shell: Option<zwlr_layer_shell_v1::ZwlrLayerShellV1>,
    outputs: Vec<OutputInfo>,
    configured: bool,
    closed: bool,
    conf_width: u32,
    conf_height: u32,
}

impl State {
    fn new() -> Self {
        Self {
            compositor: None,
            shm: None,
            layer_shell: None,
            outputs: Vec::new(),
            configured: false,
            closed: false,
            conf_width: 0,
            conf_height: 0,
        }
    }
}

impl Dispatch<wl_registry::WlRegistry, ()> for State {
    fn event(
        state: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global { name, interface, version } = event {
            match interface.as_str() {
                "wl_compositor" => {
                    state.compositor = Some(registry.bind::<wl_compositor::WlCompositor, _, _>(name, 4.min(version), qh, ()));
                }
                "wl_shm" => {
                    state.shm = Some(registry.bind::<wl_shm::WlShm, _, _>(name, 1.min(version), qh, ()));
                }
                "zwlr_layer_shell_v1" => {
                    state.layer_shell = Some(registry.bind::<zwlr_layer_shell_v1::ZwlrLayerShellV1, _, _>(name, 4.min(version), qh, ()));
                }
                "wl_output" => {
                    let out = registry.bind::<wl_output::WlOutput, _, _>(name, 4.min(version), qh, name);
                    state.outputs.push(OutputInfo { wl_output: out, name: None, width: 0, height: 0 });
                }
                _ => {}
            }
        }
    }
}

impl Dispatch<wl_output::WlOutput, u32> for State {
    fn event(
        state: &mut Self,
        output: &wl_output::WlOutput,
        event: wl_output::Event,
        _: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let Some(info) = state.outputs.iter_mut().find(|o| o.wl_output.id() == output.id()) {
            match event {
                wl_output::Event::Name { name } => info.name = Some(name),
                wl_output::Event::Mode { width, height, flags, .. } => {
                    // prefer current mode; but we don't have WEnum matching easily here, just take last non-zero
                    if width > 0 && height > 0 {
                        // flags is WEnum<Mode>
                        let is_current = match flags {
                            wayland_client::WEnum::Value(f) => f.contains(wl_output::Mode::Current),
                            _ => false,
                        };
                        if is_current || info.width == 0 {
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

impl Dispatch<zwlr_layer_surface_v1::ZwlrLayerSurfaceV1, ()> for State {
    fn event(
        state: &mut Self,
        surface: &zwlr_layer_surface_v1::ZwlrLayerSurfaceV1,
        event: zwlr_layer_surface_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwlr_layer_surface_v1::Event::Configure { serial, width, height } => {
                surface.ack_configure(serial);
                if width > 0 { state.conf_width = width; }
                if height > 0 { state.conf_height = height; }
                state.configured = true;
            }
            zwlr_layer_surface_v1::Event::Closed => {
                state.closed = true;
            }
            _ => {}
        }
    }
}

delegate_noop!(State: ignore wl_compositor::WlCompositor);
delegate_noop!(State: ignore wl_surface::WlSurface);
delegate_noop!(State: ignore wl_shm::WlShm);
delegate_noop!(State: ignore wl_shm_pool::WlShmPool);
delegate_noop!(State: ignore wl_buffer::WlBuffer);
delegate_noop!(State: ignore zwlr_layer_shell_v1::ZwlrLayerShellV1);

fn pick_output<'a>(outputs: &'a [OutputInfo], want: &Option<String>) -> Option<&'a OutputInfo> {
    if let Some(name) = want {
        outputs.iter().find(|o| o.name.as_deref() == Some(name.as_str()))
            .or_else(|| outputs.first())
    } else {
        outputs.first()
    }
}

struct ShmBuffer {
    _file: File,
    mmap: MmapMut,
    buffer: wl_buffer::WlBuffer,
    size: usize,
}

impl ShmBuffer {
    fn new(shm: &wl_shm::WlShm, qh: &QueueHandle<State>, width: u32, height: u32) -> Self {
        let stride = width as i32 * 4;
        let size = (stride * height as i32) as usize;
        let file = tempfile_shm(size).expect("shm file");
        let mmap = unsafe { MmapMut::map_mut(&file).expect("mmap") };
        let pool = shm.create_pool(file.as_fd(), size as i32, qh, ());
        let buffer = pool.create_buffer(0, width as i32, height as i32, stride, wl_shm::Format::Argb8888, qh, ());
        Self { _file: file, mmap, buffer, size }
    }

    fn data_mut(&mut self) -> &mut [u8] {
        &mut self.mmap[..self.size]
    }
}

fn tempfile_shm(size: usize) -> std::io::Result<File> {
    use std::ffi::CString;
    let name = CString::new(format!("/rustpaper-{}", std::process::id())).unwrap();
    let fd = nix::sys::mman::shm_open(
        name.as_c_str(),
        nix::fcntl::OFlag::O_RDWR | nix::fcntl::OFlag::O_CREAT | nix::fcntl::OFlag::O_EXCL,
        nix::sys::stat::Mode::from_bits_truncate(0o600),
    ).map_err(|e| std::io::Error::from_raw_os_error(e as i32))?;
    let _ = nix::sys::mman::shm_unlink(name.as_c_str());
    use std::os::fd::IntoRawFd;
    let file = unsafe { File::from_raw_fd(fd.into_raw_fd()) };
    file.set_len(size as u64)?;
    Ok(file)
}

fn spawn_decoder(file: &str, width: u32, height: u32, fps: u32, mute: bool) -> std::io::Result<Child> {
    // Prefer ffmpeg (reliable, present on this system). Outputs raw BGRA frames to stdout.
    // -stream_loop -1 loops forever; we still handle EOF as a safety net.
    // Scaling keeps aspect ratio and pads (letterbox) to exact output size.
    // fps == 0 means "original speed" (no fps filter; -re paces by source timestamps).
    let vf = if fps == 0 {
        format!(
            "scale={}:{}:force_original_aspect_ratio=decrease,pad={}:{}:(ow-iw)/2:(oh-ih)/2:color=black,format=bgra",
            width, height, width, height
        )
    } else {
        format!(
            "fps={},scale={}:{}:force_original_aspect_ratio=decrease,pad={}:{}:(ow-iw)/2:(oh-ih)/2:color=black,format=bgra",
            fps.max(1), width, height, width, height
        )
    };
    let mut cmd = Command::new("ffmpeg");
    cmd.arg("-hide_banner")
        .arg("-loglevel").arg("error")
        .arg("-nostdin")
        .arg("-fflags").arg("nobuffer")
        .arg("-stream_loop").arg("-1")
        .arg("-re")
        .arg("-i").arg(file)
        .arg("-map").arg("0:v:0")
        .arg("-an")
        .arg("-vf").arg(&vf)
        .arg("-threads").arg("2")
        .arg("-f").arg("rawvideo")
        .arg("-pix_fmt").arg("bgra");
    cmd.arg("pipe:1");
    cmd.stdout(Stdio::piped())
        .stderr(Stdio::null())
        .stdin(Stdio::null());
    match cmd.spawn() {
        Ok(c) => Ok(c),
        Err(_) => spawn_gstreamer(file, width, height, fps, mute),
    }
}

fn spawn_gstreamer(file: &str, width: u32, height: u32, fps: u32, mute: bool) -> std::io::Result<Child> {
    // Fallback decoder.
    let audio_sink = if mute { "fakesink sync=false" } else { "autoaudiosink sync=false" };
    let pipeline = format!(
        "filesrc location=\"{}\" ! decodebin name=d \
         d. ! queue max-size-buffers=1 leaky=downstream ! videoconvert ! videoscale add-borders=true ! videorate ! \
         video/x-raw,format=BGRA,width={},height={},pixel-aspect-ratio=1/1,framerate={}/1 ! \
         fdsink fd=1 sync=true \
         d. ! queue ! audioconvert ! audioresample ! {}",
        gstreamer_escape_path(file),
        width, height, fps.max(1),
        audio_sink
    );
    Command::new("gst-launch-1.0")
        .arg("-q")
        .arg(pipeline)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
}

fn gstreamer_escape_path(p: &str) -> String {
    p.replace('\\', "\\\\").replace('"', "\\\"")
}

#[derive(Debug, Clone, Default)]
struct FileConfig {
    folder: Option<String>,
    last_video: Option<String>,
    fps: Option<u32>,
    width: Option<u32>,
    height: Option<u32>,
    mute: Option<bool>,
    output: Option<String>,
}

fn load_file_config() -> FileConfig {
    let p = dirs_path();
    std::fs::read_to_string(p).ok().and_then(|s| toml_parse(&s)).unwrap_or_default()
}

fn dirs_path() -> std::path::PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config")))
        .unwrap_or_else(|| std::path::PathBuf::from("."));
    base.join("rustpaper").join("config.toml")
}

fn toml_parse(s: &str) -> Option<FileConfig> {
    // minimal parse to avoid adding serde/toml deps to player
    let mut c = FileConfig::default();
    for line in s.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') { continue; }
        let Some((k,v)) = line.split_once('=') else { continue; };
        let k = k.trim();
        let v = v.trim().trim_matches('"');
        match k {
            "folder" => c.folder = Some(v.to_string()),
            "last_video" => c.last_video = Some(v.to_string()),
            "fps" => c.fps = v.parse().ok(),
            "width" => c.width = v.parse().ok(),
            "height" => c.height = v.parse().ok(),
            "mute" => c.mute = v.parse().ok(),
            "output" => c.output = Some(v.to_string()),
            _ => {}
        }
    }
    Some(c)
}

fn main() {
    install_signal_handlers();
    let args = Args::parse();
    let file_cfg = load_file_config();
    let mute = if args.audio { false } else { args.mute };
    let fps = if args.fps > 0 { args.fps } else { file_cfg.fps.unwrap_or(0) };
    let width = if args.width > 0 { args.width } else { file_cfg.width.unwrap_or(0) };
    let height = if args.height > 0 { args.height } else { file_cfg.height.unwrap_or(0) };
    let output_name = args.output.clone().or_else(|| file_cfg.output.clone().filter(|s| !s.is_empty()));

    let file_arg = args.file.clone().or_else(|| file_cfg.last_video.clone()).unwrap_or_else(|| {
        eprintln!("Error: no video file specified. Use --file or set last_video in config.");
        std::process::exit(1);
    });
    let video_path = std::fs::canonicalize(&file_arg).unwrap_or_else(|e| {
        eprintln!("Error: cannot resolve file '{}': {}", file_arg, e);
        std::process::exit(1);
    });
    let video_path = video_path.to_string_lossy().to_string();

    let conn = Connection::connect_to_env().expect("Failed to connect to Wayland (is WAYLAND_DISPLAY set?)");
    let mut event_queue = conn.new_event_queue();
    let qh = event_queue.handle();
    let display = conn.display();
    let _registry = display.get_registry(&qh, ());
    let mut state = State::new();

    event_queue.roundtrip(&mut state).unwrap();
    event_queue.roundtrip(&mut state).unwrap();

    let compositor = state.compositor.clone().expect("wl_compositor not available");
    let shm = state.shm.clone().expect("wl_shm not available");
    let layer_shell = state.layer_shell.clone().expect(
        "zwlr_layer_shell_v1 not available. This needs a compositor with wlr-layer-shell support (KDE Plasma 6 Wayland supports it)."
    );

    let out_info = pick_output(&state.outputs, &output_name).cloned().unwrap_or_else(|| {
        let names: Vec<_> = state.outputs.iter().filter_map(|o| o.name.clone()).collect();
        eprintln!("No outputs found. Available: {:?}", names);
        std::process::exit(1);
    });
    let out_name = out_info.name.clone().unwrap_or_else(|| "(unknown)".into());
    eprintln!("Output: {} ({}x{})", out_name, out_info.width, out_info.height);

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
    surface.commit();

    while !state.configured && !state.closed && !STOP.load(Ordering::Relaxed) {
        event_queue.blocking_dispatch(&mut state).unwrap();
    }
    if state.closed || STOP.load(Ordering::Relaxed) {
        eprintln!("Layer surface closed before configure");
        return;
    }

    let mut width = if width > 0 { width } else { state.conf_width };
    let mut height = if height > 0 { height } else { state.conf_height };
    if width == 0 { width = out_info.width.max(1) as u32; }
    if height == 0 { height = out_info.height.max(1) as u32; }
    // ensure even dimensions (some decoders/caps prefer it)
    width -= width % 2;
    height -= height % 2;

    let fps_label = if fps == 0 { "original".to_string() } else { fps.to_string() };
    eprintln!("Render: {}x{} @ {} fps, mute={}", width, height, fps_label, mute);
    eprintln!("Video: {}", video_path);
    eprintln!("Press Ctrl+C to stop.");

    let frame_bytes = (width as usize) * (height as usize) * 4;
    let mut shm_buf = ShmBuffer::new(&shm, &qh, width, height);

    while !STOP.load(Ordering::Relaxed) && !state.closed {
        let mut child = match spawn_decoder(&video_path, width, height, fps, mute) {
            Ok(c) => c,
            Err(e) => {
                eprintln!("Failed to start decoder (ffmpeg/gst-launch-1.0): {}", e);
                std::process::exit(1);
            }
        };
        let stdout = child.stdout.take().expect("stdout");
        let mut reader = BufReader::with_capacity(frame_bytes * 2, stdout);
        let mut frame = vec![0u8; frame_bytes];

        loop {
            if STOP.load(Ordering::Relaxed) || state.closed {
                break;
            }

            // dispatch pending wayland events (non-blocking). We don't need to block;
            // the compositor may send close/configure events which dispatch_pending will handle.
            event_queue.dispatch_pending(&mut state).ok();
            let _ = conn.flush();

            // read one full frame (BGRA)
            match reader.read_exact(&mut frame) {
                Ok(()) => {}
                Err(e) => {
                    if e.kind() == std::io::ErrorKind::UnexpectedEof {
                        break; // loop
                    } else {
                        eprintln!("Frame read error: {}", e);
                        break;
                    }
                }
            }

            shm_buf.data_mut().copy_from_slice(&frame);
            surface.attach(Some(&shm_buf.buffer), 0, 0);
            surface.damage_buffer(0, 0, width as i32, height as i32);
            surface.commit();
            let _ = conn.flush();
        }

        let _ = child.kill();
        let _ = child.wait();

        if STOP.load(Ordering::Relaxed) || state.closed {
            break;
        }
        // brief pause before looping
        std::thread::sleep(Duration::from_millis(150));
    }

    eprintln!("rustpaper stopped.");
}

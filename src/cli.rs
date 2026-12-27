use std::path::PathBuf;

use clap::Parser;

use crate::config::FileConfig;

#[derive(Parser, Debug, Clone)]
#[command(
    name = "rustpaper",
    about = "Low-RAM live video wallpaper for Linux (Wayland). Windows 10/11 support is experimental."
)]
pub struct Args {
    /// Path to video file (mp4/webm/mkv/...). If omitted, reads from config.
    #[arg(short, long)]
    pub file: Option<String>,

    /// Target output name (e.g. eDP-1, HDMI-A-1, \\.\DISPLAY1). Default: first/primary output.
    #[arg(short, long)]
    pub output: Option<String>,

    /// Frames per second cap. 0 = original video speed (default). Set e.g. 15/24/30 to cap.
    #[arg(long, default_value_t = 0)]
    pub fps: u32,

    /// Render width (0 = output width). Use lower for less RAM.
    #[arg(long, default_value_t = 0)]
    pub width: u32,

    /// Render height (0 = output height). Use lower for less RAM.
    #[arg(long, default_value_t = 0)]
    pub height: u32,

    /// Mute audio (default: true)
    #[arg(long, default_value_t = true)]
    pub mute: bool,

    /// Also play audio
    #[arg(long, default_value_t = false)]
    pub audio: bool,

    /// Path to ffmpeg executable (default: bundled/next to player or PATH)
    #[arg(long)]
    pub ffmpeg: Option<String>,

    /// Pause the wallpaper while running on battery power
    #[arg(long, default_value_t = false)]
    pub pause_on_battery: bool,

    /// Hardware decode mode for ffmpeg (e.g. auto, vaapi, vulkan, off). Default: off.
    #[arg(long)]
    pub hwaccel: Option<String>,

    /// Render backend: av (default on Linux, in-process libav into SHM), ffmpeg (external process), or mpv (requires backend-mpv build).
    #[arg(long)]
    pub backend: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Options {
    pub video_path: String,
    pub output: Option<String>,
    pub fps: u32,
    pub width: u32,
    pub height: u32,
    pub mute: bool,
    pub ffmpeg: Option<PathBuf>,
    pub pause_on_battery: bool,
    pub hwaccel: Option<String>,
    pub backend: String,
}

impl Options {
    /// Parse CLI arguments and merge with the saved config file.
    pub fn resolve() -> Self {
        let args = Args::parse();
        let cfg = FileConfig::load();

        let mute = if args.audio { false } else { args.mute };
        let fps = if args.fps > 0 {
            args.fps
        } else {
            cfg.fps.unwrap_or(0)
        };
        let width = if args.width > 0 {
            args.width
        } else {
            cfg.width.unwrap_or(0)
        };
        let height = if args.height > 0 {
            args.height
        } else {
            cfg.height.unwrap_or(0)
        };
        let output = args
            .output
            .or_else(|| cfg.output.clone().filter(|s| !s.is_empty()));

        let file_arg = args.file.or(cfg.last_video).unwrap_or_else(|| {
            eprintln!("Error: no video file specified. Use --file or set last_video in config.");
            std::process::exit(1);
        });
        let video_path = std::fs::canonicalize(&file_arg).unwrap_or_else(|e| {
            eprintln!("Error: cannot resolve file '{}': {}", file_arg, e);
            std::process::exit(1);
        });

        let hwaccel = args.hwaccel.or(cfg.hwaccel).and_then(|s| {
            let t = s.trim().to_string();
            if t.is_empty() || t.eq_ignore_ascii_case("off") || t.eq_ignore_ascii_case("none") {
                None
            } else {
                Some(t)
            }
        });
        let default_backend = if cfg!(all(target_os = "linux", feature = "backend-av")) {
            "av"
        } else {
            "ffmpeg"
        };
        let backend = args
            .backend
            .or(cfg.backend)
            .unwrap_or_else(|| default_backend.to_string());
        let backend = backend.trim().to_lowercase();
        let backend = if backend.is_empty() {
            default_backend.to_string()
        } else {
            backend
        };
        Self {
            video_path: video_path.to_string_lossy().to_string(),
            output,
            fps,
            width,
            height,
            mute,
            ffmpeg: args.ffmpeg.map(PathBuf::from),
            pause_on_battery: args.pause_on_battery || cfg.pause_on_battery.unwrap_or(false),
            hwaccel,
            backend,
        }
    }
}

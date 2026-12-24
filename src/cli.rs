use std::path::PathBuf;

use clap::Parser;

use crate::config::FileConfig;

#[derive(Parser, Debug, Clone)]
#[command(name = "rustpaper", about = "Low-RAM live video wallpaper for Wayland (Linux) and Windows 10/11")]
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
}

impl Options {
    /// Parse CLI arguments and merge with the saved config file.
    pub fn resolve() -> Self {
        let args = Args::parse();
        let cfg = FileConfig::load();

        let mute = if args.audio { false } else { args.mute };
        let fps = if args.fps > 0 { args.fps } else { cfg.fps.unwrap_or(0) };
        let width = if args.width > 0 { args.width } else { cfg.width.unwrap_or(0) };
        let height = if args.height > 0 { args.height } else { cfg.height.unwrap_or(0) };
        let output = args.output.or_else(|| cfg.output.clone().filter(|s| !s.is_empty()));

        let file_arg = args.file.or(cfg.last_video).unwrap_or_else(|| {
            eprintln!("Error: no video file specified. Use --file or set last_video in config.");
            std::process::exit(1);
        });
        let video_path = std::fs::canonicalize(&file_arg).unwrap_or_else(|e| {
            eprintln!("Error: cannot resolve file '{}': {}", file_arg, e);
            std::process::exit(1);
        });

        Self {
            video_path: video_path.to_string_lossy().to_string(),
            output,
            fps,
            width,
            height,
            mute,
            ffmpeg: args.ffmpeg.map(PathBuf::from),
        }
    }
}

mod monitor;
mod wallpaper;

use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::Duration;

use crate::cli::Options;
use crate::decoder::Decoder;
use crate::signal;

use self::monitor::{all_screens, describe, enable_dpi_awareness, resolve};
use self::wallpaper::WallpaperSurface;

pub fn run(opts: &Options) {
    enable_dpi_awareness();

    let screens = all_screens();
    let screen = resolve(&opts.output, &screens);
    eprintln!("Output: {}", describe(&screen));

    let mut width = if opts.width > 0 { opts.width } else { screen.width.max(2) as u32 };
    let mut height = if opts.height > 0 { opts.height } else { screen.height.max(2) as u32 };
    width = (width.max(2) & !1).min(7680);
    height = (height.max(2) & !1).min(4320);

    let fps_label = if opts.fps == 0 { "original".to_string() } else { opts.fps.to_string() };
    eprintln!("Render: {}x{} @ {} fps, mute={}", width, height, fps_label, opts.mute);
    eprintln!("Video: {}", opts.video_path);
    eprintln!("Press Ctrl+C or stop from RustPaper GUI to exit.");

    let mut surface = match WallpaperSurface::new(&screen, width, height) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Failed to create desktop wallpaper window: {}", e);
            std::process::exit(1);
        }
    };
    // DIB dimensions are rounded to even numbers by WallpaperSurface.
    let frame_bytes = surface.frame_width as usize * surface.frame_height as usize * 4;
    let mut frame = vec![0u8; frame_bytes];

    let mut extra_dirs = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            extra_dirs.push(dir.join("resources"));
        }
    }
    let mut ffmpeg_dirs: Vec<PathBuf> = extra_dirs;

    while !signal::should_stop() && !surface.closed.load(Ordering::Relaxed) {
        let mut decoder = match Decoder::spawn(
            &opts.video_path,
            surface.frame_width,
            surface.frame_height,
            opts.fps,
            opts.mute,
            opts.ffmpeg.as_deref(),
            &ffmpeg_dirs,
        ) {
            Ok(d) => d,
            Err(e) => {
                eprintln!("Failed to start ffmpeg decoder: {}", e);
                std::process::exit(1);
            }
        };
        ffmpeg_dirs.clear(); // only probe bundled paths on the first attempt

        loop {
            if signal::should_stop() || surface.closed.load(Ordering::Relaxed) {
                break;
            }
            surface.pump_messages();
            match decoder.read_frame(&mut frame) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
                Err(e) => {
                    eprintln!("Frame read error: {}", e);
                    break;
                }
            }
            surface.frame_buffer().copy_from_slice(&frame);
            surface.present();
        }

        decoder.finish();
        if signal::should_stop() || surface.closed.load(Ordering::Relaxed) {
            break;
        }
        std::thread::sleep(Duration::from_millis(150));
    }

    eprintln!("rustpaper stopped.");
}

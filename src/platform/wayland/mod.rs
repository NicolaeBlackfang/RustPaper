mod shm;
mod state;

use std::time::{Duration, Instant};

use wayland_client::Connection;
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1, zwlr_layer_surface_v1,
};

use crate::cli::Options;
use crate::decoder::Decoder;
use crate::signal;

use self::shm::ShmBuffer;
use self::state::{pick_output, State};

pub fn run(opts: &Options) {
    let conn = Connection::connect_to_env()
        .expect("Failed to connect to Wayland (is WAYLAND_DISPLAY set?)");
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
        "zwlr_layer_shell_v1 not available. This needs a compositor with wlr-layer-shell support (KDE Plasma 6 Wayland supports it).",
    );

    let out_info = pick_output(&state.outputs, &opts.output).cloned().unwrap_or_else(|| {
        let names: Vec<_> = state.outputs.iter().filter_map(|o| o.name.clone()).collect();
        eprintln!("No outputs found. Available: {:?}", names);
        std::process::exit(1);
    });
    if let Some(want) = &opts.output {
        if out_info.name.as_deref() != Some(want.as_str()) {
            let names: Vec<_> = state.outputs.iter().filter_map(|o| o.name.clone()).collect();
            eprintln!("Output '{}' not found; using {:?} (available: {:?})", want, out_info.name, names);
        }
    }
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
    // Negative exclusive zone sizes the surface to the full output (not just the
    // work area left over by panels), keeping the wallpaper at the video's exact size.
    layer_surface.set_exclusive_zone(-1);
    layer_surface.set_keyboard_interactivity(zwlr_layer_surface_v1::KeyboardInteractivity::None);
    let empty_input = compositor.create_region(&qh, ());
    surface.set_input_region(Some(&empty_input));
    empty_input.destroy();
    surface.commit();

    while !state.configured && !state.closed && !signal::should_stop() {
        event_queue.blocking_dispatch(&mut state).unwrap();
    }
    if state.closed || signal::should_stop() {
        eprintln!("Layer surface closed before configure");
        return;
    }

    let mut width = if opts.width > 0 { opts.width } else { state.conf_width };
    let mut height = if opts.height > 0 { opts.height } else { state.conf_height };
    if width == 0 { width = out_info.width.max(1) as u32; }
    if height == 0 { height = out_info.height.max(1) as u32; }
    // Even dimensions avoid issues with some decoders.
    width -= width % 2;
    height -= height % 2;

    let fps_label = if opts.fps == 0 { "original".to_string() } else { opts.fps.to_string() };
    eprintln!("Render: {}x{} @ {} fps, mute={}", width, height, fps_label, opts.mute);
    eprintln!("Video: {}", opts.video_path);
    eprintln!("Press Ctrl+C to stop.");

    let mut shm_buf = ShmBuffer::new(&shm, &qh, width, height);
    // Old SHM buffers are kept alive until the compositor sends wl_buffer.release.
    let mut retired: Vec<ShmBuffer> = Vec::new();
    state.need_resize = false;

    while !signal::should_stop() && !state.closed {
        if state.need_resize {
            let new_w = state.conf_width.max(2) & !1;
            let new_h = state.conf_height.max(2) & !1;
            if new_w != width || new_h != height {
                width = new_w;
                height = new_h;
                retired.push(shm_buf);
                retired.retain(|b| {
                    if b.is_released() {
                        b.buffer.destroy();
                        false
                    } else {
                        true
                    }
                });
                shm_buf = ShmBuffer::new(&shm, &qh, width, height);
                eprintln!("Compositor resized surface: {}x{}", width, height);
            }
            state.need_resize = false;
        }

        let mut decoder = match Decoder::spawn(
            &opts.video_path, width, height, opts.fps, opts.mute,
            opts.ffmpeg.as_deref(), &[],
        ) {
            Ok(d) => d,
            Err(e) => {
                eprintln!("Failed to start decoder (ffmpeg/gst-launch-1.0): {}", e);
                std::process::exit(1);
            }
        };
        loop {
            if signal::should_stop() || state.closed || state.need_resize {
                break;
            }
            event_queue.dispatch_pending(&mut state).ok();
            let _ = conn.flush();
            if state.need_resize {
                break;
            }

            // Wait briefly for the compositor to finish reading the previous frame
            // before decoding into the same SHM buffer. Bounded so a compositor that
            // never sends wl_buffer.release cannot deadlock playback.
            let wait_until = Instant::now() + Duration::from_millis(50);
            while !shm_buf.is_released() && Instant::now() < wait_until {
                event_queue.dispatch_pending(&mut state).ok();
                let _ = conn.flush();
                if state.need_resize || state.closed || signal::should_stop() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(1));
            }
            if state.need_resize || state.closed || signal::should_stop() {
                break;
            }

            // Decode directly into the mapped SHM buffer: no intermediate frame Vec.
            match decoder.read_frame(shm_buf.data_mut()) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => break, // restart loop
                Err(e) => {
                    eprintln!("Frame read error: {}", e);
                    break;
                }
            }

            shm_buf.mark_in_flight();
            surface.attach(Some(&shm_buf.buffer), 0, 0);
            surface.damage_buffer(0, 0, width as i32, height as i32);
            surface.commit();
            let _ = conn.flush();
        }

        decoder.finish();
        if signal::should_stop() || state.closed {
            break;
        }
        std::thread::sleep(Duration::from_millis(150));
    }
    for buf in retired.iter().filter(|b| b.is_released()) {
        buf.buffer.destroy();
    }

    eprintln!("rustpaper stopped.");
}

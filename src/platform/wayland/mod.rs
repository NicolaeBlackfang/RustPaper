mod shm;
mod state;

use std::time::Duration;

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

    while !signal::should_stop() && !state.closed {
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
        let mut frame = vec![0u8; decoder.frame_bytes()];

        loop {
            if signal::should_stop() || state.closed {
                break;
            }
            event_queue.dispatch_pending(&mut state).ok();
            let _ = conn.flush();

            match decoder.read_frame(&mut frame) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => break, // restart loop
                Err(e) => {
                    eprintln!("Frame read error: {}", e);
                    break;
                }
            }

            shm_buf.data_mut().copy_from_slice(&frame);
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

    eprintln!("rustpaper stopped.");
}

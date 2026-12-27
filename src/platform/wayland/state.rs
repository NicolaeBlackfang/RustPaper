use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use wayland_client::protocol::{
    wl_buffer, wl_compositor, wl_output, wl_region, wl_registry, wl_shm, wl_shm_pool, wl_surface,
};
use wayland_client::{delegate_noop, Connection, Dispatch, Proxy, QueueHandle};
use wayland_protocols_wlr::layer_shell::v1::client::{zwlr_layer_shell_v1, zwlr_layer_surface_v1};

#[derive(Clone, Debug)]
pub struct OutputInfo {
    pub wl_output: wl_output::WlOutput,
    pub name: Option<String>,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

pub struct State {
    pub compositor: Option<wl_compositor::WlCompositor>,
    pub shm: Option<wl_shm::WlShm>,
    pub layer_shell: Option<zwlr_layer_shell_v1::ZwlrLayerShellV1>,
    pub outputs: Vec<OutputInfo>,
    pub configured: bool,
    pub closed: bool,
    pub conf_width: u32,
    pub conf_height: u32,
    /// Set when the compositor sends a new layer-surface Configure (resize).
    pub need_resize: bool,
}

impl State {
    pub fn new() -> Self {
        Self {
            compositor: None,
            shm: None,
            layer_shell: None,
            outputs: Vec::new(),
            configured: false,
            closed: false,
            conf_width: 0,
            conf_height: 0,
            need_resize: false,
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
        if let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = event
        {
            match interface.as_str() {
                "wl_compositor" => {
                    state.compositor = Some(registry.bind::<wl_compositor::WlCompositor, _, _>(
                        name,
                        4.min(version),
                        qh,
                        (),
                    ));
                }
                "wl_shm" => {
                    state.shm =
                        Some(registry.bind::<wl_shm::WlShm, _, _>(name, 1.min(version), qh, ()));
                }
                "zwlr_layer_shell_v1" => {
                    state.layer_shell = Some(
                        registry.bind::<zwlr_layer_shell_v1::ZwlrLayerShellV1, _, _>(
                            name,
                            4.min(version),
                            qh,
                            (),
                        ),
                    );
                }
                "wl_output" => {
                    let out =
                        registry.bind::<wl_output::WlOutput, _, _>(name, 4.min(version), qh, name);
                    state.outputs.push(OutputInfo {
                        wl_output: out,
                        name: None,
                        x: 0,
                        y: 0,
                        width: 0,
                        height: 0,
                    });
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
        idx: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let Some(info) = state
            .outputs
            .iter_mut()
            .find(|o| o.wl_output.id() == output.id())
        {
            match event {
                wl_output::Event::Name { name } => info.name = Some(name),
                wl_output::Event::Description { description } => {
                    // Fallback identifier on compositors that omit wl_output.name.
                    if info.name.is_none() && !description.is_empty() {
                        info.name = Some(format!("output-{}", idx + 1));
                    }
                }
                wl_output::Event::Geometry { x, y, .. } => {
                    info.x = x;
                    info.y = y;
                }
                wl_output::Event::Mode {
                    width,
                    height,
                    flags,
                    ..
                } => {
                    if width > 0 && height > 0 {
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
            zwlr_layer_surface_v1::Event::Configure {
                serial,
                width,
                height,
            } => {
                surface.ack_configure(serial);
                if width > 0
                    && height > 0
                    && (width != state.conf_width || height != state.conf_height)
                {
                    state.conf_width = width;
                    state.conf_height = height;
                    state.need_resize = true;
                }
                state.configured = true;
            }
            zwlr_layer_surface_v1::Event::Closed => {
                state.closed = true;
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_buffer::WlBuffer, Arc<AtomicBool>> for State {
    fn event(
        _: &mut Self,
        _: &wl_buffer::WlBuffer,
        event: wl_buffer::Event,
        released: &Arc<AtomicBool>,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if matches!(event, wl_buffer::Event::Release) {
            released.store(true, Ordering::SeqCst);
        }
    }
}

delegate_noop!(State: ignore wl_compositor::WlCompositor);
delegate_noop!(State: ignore wl_region::WlRegion);
delegate_noop!(State: ignore wl_surface::WlSurface);
delegate_noop!(State: ignore wl_shm::WlShm);
delegate_noop!(State: ignore wl_shm_pool::WlShmPool);
delegate_noop!(State: ignore zwlr_layer_shell_v1::ZwlrLayerShellV1);

pub fn pick_output<'a>(outputs: &'a [OutputInfo], want: &Option<String>) -> Option<&'a OutputInfo> {
    if let Some(name) = want {
        outputs
            .iter()
            .find(|o| o.name.as_deref() == Some(name.as_str()))
            .or_else(|| outputs.first())
    } else {
        outputs.first()
    }
}

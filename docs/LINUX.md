# Linux support

RustPaper has two Linux backends, chosen automatically:

| Backend | When used | How it renders |
|---|---|---|
| **KDE Plasma wallpaper plugin** (`org.rustpaper.video`) | KDE Plasma 6 Wayland/X11 session | QtMultimedia video item inside the real desktop wallpaper layer; desktop icons stay above it and left/right-click desktop menus work normally |
| **`zwlr_layer_shell_v1` player** | Any compositor implementing wlr-layer-shell (and as an automatic fallback on KDE if the plugin is unavailable) | `rustpaper` reads raw BGRA frames from `ffmpeg` (or `gst-launch-1.0`) and draws them into a full-output `Background` layer surface with click-through input |

## Compositor matrix

| Desktop / compositor | Status | Notes |
|---|---|---|
| **KDE Plasma 6** | Supported (native plugin) | Install `kpackagetool6`, `qdbus6`, `qt6-multimedia` and `qt6-multimedia-ffmpeg`. Press **Stop** to restore your normal wallpaper. |
| **Hyprland** | Supported (layer-shell) | Standard `Background` layer; if another layer rule covers it, add `layerrule = noanim, rustpaper` or adjust your layer rules. |
| **Sway** | Supported (layer-shell) | Works with default `layer_shell` permissions; use `--output` (or GUI Output field) to target a specific connector name like `eDP-1`. |
| **Wayfire / River / Labwc / other wlroots** | Supported (layer-shell) | Only standard `zwlr_layer_shell_v1` v1–v4 protocol features are used (Background layer, full-output anchors, `exclusive_zone=-1`, no keyboard interactivity, empty input region). |
| **GNOME (Mutter)** | Not supported | Mutter does not implement `zwlr_layer_shell_v1`, and RustPaper has no GNOME Shell extension. |
| **X11 sessions** | Not supported | The player requires `WAYLAND_DISPLAY`; the GUI may use XWayland but the player will not start. |

## Backend override

Set `RUSTPAPER_BACKEND` for the GUI process:

- `RUSTPAPER_BACKEND=layer-shell` — force the generic `rustpaper` layer-shell player even on KDE (also switches autostart to `rustpaper.service` and restores the static Plasma wallpaper so two videos can't play at once). Useful for troubleshooting or testing the wlroots path.
- `RUSTPAPER_BACKEND=plasma` — require the Plasma plugin on KDE and report an error instead of silently falling back to layer-shell.
- unset / `auto` — use the Plasma plugin on KDE, layer-shell everywhere else.

Example:

```bash
RUSTPAPER_BACKEND=layer-shell rustpaper-gui
```

## Runtime behavior

- **Original speed by default** (`fps = 0`); optional FPS cap and resolution downscale apply to the layer-shell player.
- In Plasma plugin mode, playback is handled by QtMultimedia: the selected video, mute and fill mode apply; FPS/resolution caps and output selection apply to the layer-shell player instead.
- On KDE, autostart is persisted by Plasma's wallpaper config; the legacy `rustpaper.service` is disabled so only one video starts at login. On other wlroots compositors, autostart uses a single-user `rustpaper.service` with one `--file` argument.
- The GUI shows the active video with an **ACTIVE** badge and under **Active wallpaper**, lists detected monitors in the **Monitor / Output** dropdown, and fills the resolution fields from the selected video's detected resolution (editable to downscale).
- The layer-shell player handles compositor resize events (e.g. panel show/hide, monitor mode change) by recreating its SHM buffer and restarting the decoder, and waits for `wl_buffer.release` before destroying old buffers.

## Troubleshooting

- **Black desktop on KDE after Apply:** make sure `qt6-multimedia` and `qt6-multimedia-ffmpeg` are installed, then re-run `install.sh` (or `kpackagetool6 --type Plasma/Wallpaper --upgrade ./plasma-wallpaper`) and restart `plasmashell`. Alternatively use `RUSTPAPER_BACKEND=layer-shell` for the click-through layer-shell player.
- **`zwlr_layer_shell_v1 not available`:** your compositor doesn't support wlr-layer-shell (e.g. GNOME/Mutter or an X11 session).
- **`Failed to connect to Wayland`:** the player needs `WAYLAND_DISPLAY` in its environment (login via a Wayland session, not X11).
- **Wrong monitor:** pass `--output <name>` to `rustpaper` or fill the Output field in the GUI; available names are printed on startup.
- **Video is slow / high RAM:** try the GUI's 720p/15 or 20 fps preset (layer-shell/Windows), or lower the source resolution. VA-API hardware decoding was tested and increased RAM on this setup, so RustPaper decodes on the CPU by default.

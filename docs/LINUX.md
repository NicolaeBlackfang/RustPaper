# Linux support

RustPaper has two Linux backends, chosen automatically:

| Backend | When used | How it renders |
|---|---|---|
| **KDE Plasma wallpaper plugin** (`org.rustpaper.video`) | KDE Plasma 6 Wayland/X11 session | QtMultimedia video item inside the real desktop wallpaper layer; desktop icons stay above it and left/right-click desktop menus work normally |
| **`zwlr_layer_shell_v1` player** | Any compositor implementing wlr-layer-shell (and as an automatic fallback on KDE if the plugin is unavailable) | `rustpaper` decodes in-process via libav (`--backend av`, default) straight into a full-output `Background` SHM layer surface with click-through input; legacy `--backend ffmpeg` uses an external `ffmpeg`/`gst-launch-1.0` process |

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
- In Plasma plugin mode, playback is handled by QtMultimedia: the selected video, mute and fill mode apply; FPS/resolution caps, output selection, hardware-decode option, and pause-on-battery apply to the layer-shell player instead.
- On KDE, `backend=plasma/plugin` uses the Plasma wallpaper plugin mode; `backend=av/ffmpeg/mpv` uses the RustPaper layer-shell player (low-RAM path). `RUSTPAPER_BACKEND=layer-shell|plasma` overrides for troubleshooting.
- Autostart: Plasma plugin mode persists via Plasma wallpaper config (`rustpaper.service` disabled). Layer-shell mode uses a single-user `rustpaper.service` with the selected video/options, enabled under `graphical-session.target` (not `default.target`) so systemd starts it *after* the Wayland compositor and `plasmashell` are up. It also stops with the graphical session (`PartOf=graphical-session.target`) and retries a few times if the compositor is still initializing.
- The GUI shows the active video with an **ACTIVE** badge and under **Active wallpaper**, lists detected monitors in the **Monitor / Output** dropdown, and fills the resolution fields from the selected video's detected resolution (editable to downscale).
- The layer-shell player handles compositor resize events (e.g. panel show/hide, monitor mode change) by recreating its SHM buffer and restarting the decoder, and waits for `wl_buffer.release` before destroying old buffers.
- A small KWin script (`rustpaper-policy`) sets a `Paused` key in the Plasma wallpaper config when a fullscreen or maximized window covers the screen; the Plasma plugin pauses playback and the layer-shell player releases its decoder until the desktop is visible again. It is installed by `install.sh` / `install-linux.sh` (or the AUR package) and enabled by the GUI when available.

## Troubleshooting

- **Black desktop on KDE after Apply:** make sure `qt6-multimedia` and `qt6-multimedia-ffmpeg` are installed, then re-run `install.sh` (or `kpackagetool6 --type Plasma/Wallpaper --upgrade ./GUI/linux/plasma-plugin`) and restart `plasmashell`. Alternatively use `RUSTPAPER_BACKEND=layer-shell` for the click-through layer-shell player.
- **`zwlr_layer_shell_v1 not available`:** your compositor doesn't support wlr-layer-shell (e.g. GNOME/Mutter or an X11 session).
- **`Failed to connect to Wayland` / autostart doesn't show the wallpaper:** the player needs `WAYLAND_DISPLAY` in its environment (login via a Wayland session, not X11), and must start *after* the compositor is ready. Check `systemctl --user is-enabled rustpaper.service` (the symlink should be in `~/.config/systemd/user/graphical-session.target.wants/`, not `default.target.wants/`), `systemctl --user status rustpaper.service`, and `journalctl --user -u rustpaper.service -b`. Toggling autostart off and on in the GUI rewrites the unit with the correct ordering.
- **Wrong monitor:** pass `--output <name>` to `rustpaper` or fill the Output field in the GUI; available names are printed on startup.
- **Video is slow / high RAM:** the default `av` backend decodes on the CPU into a single SHM buffer (~59 MB PSS at 1080p original speed, measured). Use the 720p/15 or 20 fps preset, or `--backend ffmpeg` for the legacy external decoder. VA-API/auto hardware decoding was tested and increased RAM on this setup, so it is off by default. `--backend mpv` exists only in `backend-mpv` builds and is not the default.

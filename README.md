<p align="center">
  <img src="gui/assets/icon.png" alt="RustPaper logo" width="140" />
</p>

<h1 align="center">RustPaper</h1>

<p align="center">
  A minimal, low-RAM <b>live video wallpaper</b> for <b>Linux (Wayland)</b>, built with Rust.
</p>

<p align="center">
  <a href="https://github.com/NicolaeBlackfang/RustPaper/releases/latest">
    <img alt="Download" src="https://img.shields.io/badge/Download-Releases-2ea44f?style=for-the-badge&logo=github" />
  </a>
  <a href="LICENSE">
    <img alt="License" src="https://img.shields.io/badge/License-GPL--3.0-blue?style=for-the-badge" />
  </a>
  <img alt="Platform" src="https://img.shields.io/badge/Platform-Linux%20(Wayland)-informational?style=for-the-badge&logo=linux&logoColor=white" />
</p>

<p align="center">
  <a href="#-download">Download</a> •
  <a href="#-features">Features</a> •
  <a href="#-requirements">Requirements</a> •
  <a href="#-build">Build</a> •
  <a href="#-usage">Usage</a> •
  <a href="#-project-structure">Project Structure</a>
</p>

---

## About

**RustPaper** is a lightweight live wallpaper engine for Wayland compositors that support `wlr-layer-shell` (including KDE Plasma Wayland). It focuses on:

- low RAM usage
- simple controls
- native Wayland background rendering

It includes a small Rust player and a Tauri GUI controller.

> **Linux only.** This project is designed for Wayland on Linux (not Windows/macOS).

## Download

<p align="center">
  <a href="https://github.com/NicolaeBlackfang/RustPaper/releases">
    <img alt="Download RustPaper" src="https://img.shields.io/badge/⬇%20Download%20RustPaper-GitHub%20Releases-1f6feb?style=for-the-badge" />
  </a>
</p>

- **Releases page:** https://github.com/NicolaeBlackfang/RustPaper/releases
- **Latest release:** https://github.com/NicolaeBlackfang/RustPaper/releases/latest

When a release is published, download the Linux build from the release assets and run the binaries (`rustpaper-gui` / `rustpaper`).

## Features

- Wayland-native wallpaper rendering (`zwlr_layer_shell_v1`, background layer)
- Low RAM design (roughly one frame buffer + decoder overhead)
- Original video speed by default (`fps = 0` / `--fps 0`)
- Optional FPS cap (for lower CPU/GPU/power use)
- Resolution override (or native output resolution)
- Mute toggle
- Autostart on login (user `systemd` service)
- Minimal Tauri GUI:
  - browse any folder
  - pick a video
  - apply / stop wallpaper
  - save settings

## Requirements

- Linux with a Wayland session
- Compositor support for `wlr-layer-shell` (KDE Plasma Wayland works)
- `ffmpeg` and `ffprobe` (used for decoding)
- Tauri GUI runtime dependencies (WebKitGTK 4.1 / GTK stack)

### Arch Linux (typical)

```bash
sudo pacman -S ffmpeg webkit2gtk-4.1 gtk3
```

## Build

```bash
git clone https://github.com/NicolaeBlackfang/RustPaper.git
cd RustPaper

## Build player
cargo build --release -p rustpaper

## Build GUI (Tauri)
cargo build --release --manifest-path gui/src-tauri/Cargo.toml
```

Built binaries:

- `target/release/rustpaper`
- `target/release/rustpaper-gui`

## Usage

### GUI (recommended)

```bash
./target/release/rustpaper-gui
```

What you can do in the GUI:
- choose a folder containing videos
- select a video (double-click to apply)
- set FPS (`0 = original speed`), resolution, output, mute
- enable/disable autostart
- apply/stop wallpaper

### CLI (player)

```bash
./target/release/rustpaper --file /path/to/video.mp4
./target/release/rustpaper --file /path/to/video.mp4 --fps 0    # original speed
./target/release/rustpaper --file /path/to/video.mp4 --fps 20   # cap FPS
./target/release/rustpaper --file /path/to/video.mp4 --width 1280 --height 720
./target/release/rustpaper --file /path/to/video.mp4 --output HDMI-A-1
```

Stop with `Ctrl+C` or from the GUI.

## Autostart & Config

- Config: `~/.config/rustpaper/config.toml`
- Runtime files (PID/log): `${XDG_RUNTIME_DIR:-/run/user/$UID}/rustpaper/`
- User service (autostart): `~/.config/systemd/user/rustpaper.service`

## Project Structure

```text
.
├── src/                  # rustpaper player (Wayland layer-shell)
├── gui/
│   ├── src-tauri/        # Tauri Rust backend (commands, media scan, player control)
│   ├── ui/               # Frontend UI (HTML/CSS/JS)
│   └── assets/           # App icon/assets
├── Cargo.toml            # Workspace + player package
├── LICENSE               # GPL-3.0
├── CONTRIBUTING.md
├── CODE_OF_CONDUCT.md
└── README.md
```

## Notes

- Single output per player process (run another instance with `--output` for another screen).
- No pause-on-fullscreen/battery behavior yet (kept intentionally minimal).
- On some Wayland/WebKitGTK setups, the GUI may use an XWayland fallback for stability.

## Contributing

Contributions are welcome. Please read:

- [CONTRIBUTING.md](CONTRIBUTING.md)
- [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md)

## License

Licensed under the **GNU General Public License v3.0 (GPL-3.0-only)**. See [LICENSE](LICENSE).

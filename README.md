<p align="center">
  <img src="gui/assets/icon.png" alt="RustPaper logo" width="140" />
</p>

<h1 align="center">RustPaper</h1>

<p align="center">
  A minimal, low-RAM <b>live video wallpaper</b> for <b>Linux (Wayland)</b> and <b>Windows 10/11</b>, built with Rust.
</p>

<p align="center">
  <a href="https://github.com/NicolaeBlackfang/RustPaper/releases/latest">
    <img alt="Download" src="https://img.shields.io/badge/Download-Releases-2ea44f?style=for-the-badge&logo=github" />
  </a>
  <a href="LICENSE">
    <img alt="License" src="https://img.shields.io/badge/License-GPL--3.0-blue?style=for-the-badge" />
  </a>
  <img alt="Platform" src="https://img.shields.io/badge/Platform-Linux%20%7C%20Windows-informational?style=for-the-badge" />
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

**RustPaper** is a lightweight live wallpaper engine with a small Rust player and a minimal Tauri GUI controller.

- **Linux Wayland**: on KDE Plasma, uses a native Plasma wallpaper plugin (`org.rustpaper.video`) so the video behaves like a real desktop wallpaper (icons above, normal desktop menus); on other Wayland compositors, renders on the background layer via `zwlr_layer_shell_v1`.
- **Windows 10/11**: renders into a desktop-window host (`Progman`/`WorkerW`) behind the desktop icons using Win32 GDI, with per-monitor DPI awareness.

It focuses on low RAM usage, simple controls, and native background rendering without replacing your static wallpaper.

## Download

<p align="center">
  <a href="https://github.com/NicolaeBlackfang/RustPaper/releases">
    <img alt="Download RustPaper" src="https://img.shields.io/badge/⬇%20Download%20RustPaper-GitHub%20Releases-1f6feb?style=for-the-badge" />
  </a>
</p>

- **Releases page:** https://github.com/NicolaeBlackfang/RustPaper/releases
- **Latest release:** https://github.com/NicolaeBlackfang/RustPaper/releases/latest

| Platform | Asset | Notes |
| --- | --- | --- |
| Linux x86_64 | `RustPaper-v0.3.0-linux-x86_64.tar.gz` | Includes player, GUI, `install.sh`, icon, Plasma plugin & docs |
| Windows 10/11 x86_64 | `RustPaper_0.3.0_x64-setup.exe` | NSIS installer bundling player + GUI + GPL `ffmpeg.exe` + auto-updater |

The Windows installer is built by [`.github/workflows/windows.yml`](.github/workflows/windows.yml) on `windows-latest`. You can download it from a tagged release or from the workflow run artifacts; verify it with `SHA256SUMS.txt`.

> **Note:** The Windows installer is unsigned, so Windows SmartScreen may show a warning on first run. Choose **More info → Run anyway**.

## Features

- Native wallpaper rendering: Wayland layer-shell on Linux, desktop host window on Windows 10/11
- Low RAM design (~105 MB RSS / ~90 MB PSS at 1080p for player + decoder; single-threaded ffmpeg, zero-copy frame decode, mmap-backed frame buffers)
- Original video speed by default (`fps = 0` / `--fps 0`)
- Optional FPS cap (for lower CPU/GPU/power use)
- Resolution override (or native screen resolution)
- Output / monitor selection (`--output`; on Windows: device name, 1-based index, or `all`)
- Autostart on login:
  - Linux: user `systemd` service
  - Windows: `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`
- Minimal Tauri GUI with a sidebar for **Wallpaper**, **About** (builder & backend details) and **License** (GPL-3.0-only):
  - browse any folder (folder picker only; pick videos from the list)
  - monitor dropdown listing detected displays with resolutions, plus Auto (and All monitors on Windows)
  - resolution fields auto-filled from the video's detected resolution, editable to downscale
  - apply / stop wallpaper, active-video indicator
  - save settings & toggle autostart
  - wallpaper keeps running when the GUI is minimized or closed
- **Windows auto-updater:** checks GitHub Releases on startup, verifies `SHA256SUMS.txt`, installs the latest NSIS setup silently, and relaunches the app (resuming the player if it was running)
- **Linux updates:** manual via `install.sh` or `git pull` + rebuild (see [Updating](#updating))

## Requirements

### Linux

- Linux with a Wayland session
- `ffmpeg` and `ffprobe` (or `gst-launch-1.0` as a fallback)
- On KDE Plasma: `kpackagetool6`, `qdbus6`, and QtMultimedia with its FFmpeg backend (`qt6-multimedia` + `qt6-multimedia-ffmpeg` on Arch) for the native video wallpaper plugin
- On other Wayland compositors: compositor support for `wlr-layer-shell`
- Tauri GUI runtime dependencies (WebKitGTK 4.1 / GTK stack)

Arch Linux (typical, KDE Plasma):

```bash
sudo pacman -S ffmpeg webkit2gtk-4.1 gtk3 qt6-multimedia qt6-multimedia-ffmpeg
```

### Windows 10/11

- Windows 10 (1809+) or Windows 11, x86_64
- WebView2 runtime (installed by the NSIS installer if missing; already present on Windows 11 and most Windows 10 systems)
- `ffmpeg.exe` — bundled in the official installer, or provide your own via `--ffmpeg`

## Build

```bash
git clone https://github.com/NicolaeBlackfang/RustPaper.git
cd RustPaper

# Build player
cargo build --release -p rustpaper

# Build GUI (Tauri)
cargo build --release --manifest-path gui/src-tauri/Cargo.toml
```

Built binaries:

- `target/release/rustpaper` (or `rustpaper.exe` on Windows)
- `target/release/rustpaper-gui` (or `rustpaper-gui.exe` on Windows)

To produce the Windows NSIS installer locally on Windows:

```powershell
# Place ffmpeg.exe and rustpaper.exe in gui/src-tauri/resources/, then:
cd gui/src-tauri
npx @tauri-apps/cli@2 build
```

## Usage

### GUI (recommended)

```bash
./target/release/rustpaper-gui      # Linux
.\target\release\rustpaper-gui.exe  # Windows
```

What you can do in the GUI:
- switch sidebar modules: **Wallpaper** (settings), **About** (builder, version, platform/backend, links), **License** (GPL-3.0-only summary and full text link)
- choose a folder containing videos and select a video from the list (double-click to apply)
- pick a detected monitor from the **Monitor / Output** dropdown (Auto, or All monitors on Windows)
- review the auto-filled video resolution and change width/height to downscale (or click **Native** for 0 = native)
- set FPS (`0 = original speed`), mute, quick presets, autostart
- apply/stop wallpaper and see which video is currently active

### CLI (player)

```bash
./target/release/rustpaper --file /path/to/video.mp4
./target/release/rustpaper --file /path/to/video.mp4 --fps 0    # original speed
./target/release/rustpaper --file /path/to/video.mp4 --fps 20   # cap FPS
./target/release/rustpaper --file /path/to/video.mp4 --width 1280 --height 720
./target/release/rustpaper --file /path/to/video.mp4 --output HDMI-A-1          # Linux
rustpaper.exe --file "C:\Videos\loop.mp4" --output "\\.\DISPLAY1" --ffmpeg "C:\ffmpeg\bin\ffmpeg.exe"  # Windows
rustpaper.exe --file "C:\Videos\loop.mp4" --output all  # span all monitors
```

Stop with `Ctrl+C` or from the GUI.

## Updating

### Windows 10/11 (automatic)

Open RustPaper — if a newer release is available, an **Update available: vX.Y.Z** banner appears in the top bar. Click **Update now**: the app downloads the installer from GitHub Releases, verifies its SHA256 against `SHA256SUMS.txt`, stops the player, installs silently after the GUI closes, and relaunches RustPaper (resuming playback if it was running).

### Linux (manual)

No automatic updater — replace the installed binaries from a release or rebuild from git:

```bash
# From a release tarball:
tar -xzf RustPaper-vX.Y.Z-linux-x86_64.tar.gz
cd RustPaper-vX.Y.Z-linux-x86_64
./install.sh

# Or from a git checkout:
cd RustPaper && git pull
cargo build --release -p rustpaper -p rustpaper-gui
install -m 755 target/release/rustpaper target/release/rustpaper-gui ~/.local/bin/
```

Restart `rustpaper-gui` afterwards; your config and autostart service remain intact.

## Autostart & Config

| Item | Linux | Windows |
| --- | --- | --- |
| Config | `~/.config/rustpaper/config.toml` | `%APPDATA%\rustpaper\config.toml` |
| Runtime (PID/log) | `${XDG_RUNTIME_DIR:-/run/user/$UID}/rustpaper/` | `%LOCALAPPDATA%\rustpaper\` |
| Autostart | `~/.config/systemd/user/rustpaper.service` | `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` (`RustPaper`) |

## Project Structure

```text
.
├── src/                          # rustpaper player
│   ├── main.rs                   # thin entrypoint
│   ├── cli.rs                    # CLI args & resolved options
│   ├── config.rs                 # config.toml loader
│   ├── decoder.rs                # ffmpeg / gstreamer BGRA frame stream
│   ├── signal.rs                 # stop signal handling
│   └── platform/
│       ├── wayland/              # Linux: layer-shell, WlOutput, SHM buffers
│       └── windows/              # Windows: WorkerW host, monitors, GDI DIB
├── gui/
│   ├── src-tauri/
│   │   ├── src/
│   │   │   ├── main.rs           # Tauri app setup
│   │   │   ├── config.rs         # Config, media scan, shared state
│   │   │   ├── commands.rs       # Tauri invoke commands
│   │   │   └── player/
│   │   │       ├── mod.rs        # common player lifecycle
│   │   │       ├── linux.rs      # systemd / signals
│   │   │       └── windows.rs    # registry Run / process control
│   │   ├── tauri.conf.json       # base config
│   │   ├── tauri.windows.conf.json  # NSIS bundle config
│   │   ├── icons/                # app icons (.png, .ico)
│   │   └── resources/            # staged player + ffmpeg for Windows installer
│   ├── ui/                       # Frontend UI (HTML/CSS/JS)
│   └── assets/                   # Source logo/icon assets
├── .github/workflows/windows.yml # Windows installer CI
├── Cargo.toml                    # Workspace + player package
├── LICENSE                       # GPL-3.0-only
├── CONTRIBUTING.md
├── CODE_OF_CONDUCT.md
└── README.md
```

## Notes

- Single output per player process (run another instance with `--output` for another screen; on Windows use `--output all` to span all screens).
- Stopping the wallpaper destroys the desktop overlay window; your original static wallpaper is untouched.
- No pause-on-fullscreen/battery behavior yet (kept intentionally minimal).
- On some Wayland/WebKitGTK setups, the GUI may use an XWayland fallback for stability.
- On KDE Plasma Wayland, RustPaper installs and uses a **Plasma wallpaper plugin** (`org.rustpaper.video`) so the video sits in the real desktop layer: desktop icons stay above it and right/left-click desktop menus work normally (requires `qt6-multimedia` + `qt6-multimedia-ffmpeg`). On other Wayland compositors it falls back to a `wlr-layer-shell` background surface (click-through).
- Autostart always launches the single selected video; on Plasma the plugin itself persists across logins and the legacy layer-shell service is disabled so two wallpapers cannot start at once. The GUI highlights the currently active video with an **ACTIVE** badge and shows its name under **Active wallpaper**.
- On KDE Plasma the native plugin uses its own QtMultimedia playback, so FPS/resolution caps and output selection apply to the `wlr-layer-shell` / Windows player instead.
- See [docs/LINUX.md](docs/LINUX.md) for the full compositor matrix (KDE Plasma, Hyprland, Sway, Wayfire, River, Labwc, GNOME/X11 status), the `RUSTPAPER_BACKEND` override, and troubleshooting.
- The Windows installer bundles a GPL build of `ffmpeg`; see [LICENSE](LICENSE) and ffmpeg's own license notices.

## Contributing

Contributions are welcome. Please read:

- [CONTRIBUTING.md](CONTRIBUTING.md)
- [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md)

## License

Licensed under the **GNU General Public License v3.0 (GPL-3.0-only)**. See [LICENSE](LICENSE).

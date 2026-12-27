<p align="center">
  <img src="GUI/src-tauri/icons/icon.png" alt="RustPaper logo" width="140" />
</p>

<h1 align="center">RustPaper</h1>

<p align="center">
  A minimal, low-RAM <b>live video wallpaper</b> for <b>Linux (Wayland)</b>, built with Rust.<br/>
  <sub>Windows 10/11 support is <b>experimental</b> (untested on real hardware).</sub>
</p>

<p align="center">
  <a href="https://github.com/NicolaeBlackfang/RustPaper/releases/latest">
    <img alt="Download" src="https://img.shields.io/badge/Download-Releases-2ea44f?style=for-the-badge&logo=github" />
  </a>
  <a href="LICENSE">
    <img alt="License" src="https://img.shields.io/badge/License-GPL--3.0-blue?style=for-the-badge" />
  </a>
  <img alt="Platform" src="https://img.shields.io/badge/Platform-Linux%20(primary)%20%7C%20Windows%20(experimental)-informational?style=for-the-badge" />
</p>

<p align="center">
  <a href="#download">Download</a> •
  <a href="#features">Features</a> •
  <a href="#supported-formats">Formats</a> •
  <a href="#requirements">Requirements</a> •
  <a href="#usage">Usage</a> •
  <a href="#updating">Updating</a> •
  <a href="#security">Security</a>
</p>

---

## About

**RustPaper** is a lightweight live wallpaper engine with a small Rust player and a minimal Tauri GUI controller.

- **Linux Wayland (primary)**: on KDE Plasma, uses a native Plasma wallpaper plugin (`org.rustpaper.video`) so the video behaves like a real desktop wallpaper (icons above, normal desktop menus); on other Wayland compositors, renders on the background layer via `zwlr_layer_shell_v1`.
- **Windows 10/11 (experimental)**: renders into a desktop-window host (`Progman`/`WorkerW`) behind the desktop icons using Win32 GDI, with per-monitor DPI awareness. Windows builds are provided but not yet runtime-validated on real hardware.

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
| Windows 10/11 x86_64 (experimental) | `RustPaper_0.3.0_x64-setup.exe` | NSIS installer bundling player + GUI + GPL `ffmpeg.exe` + auto-updater. **Experimental / untested on real hardware.** |

Verify your download against `SHA256SUMS.txt` from the same release.

> **Note:** Windows support is experimental and currently untested on real hardware. The Windows installer is unsigned, so Windows SmartScreen may show a warning on first run. Choose **More info → Run anyway**.

## Features

- Native wallpaper rendering: Wayland layer-shell player on Linux (low-RAM av/ffmpeg/mpv backends) plus an optional KDE Plasma wallpaper plugin mode (keeps desktop icons/context menu). Windows desktop-host rendering is experimental.
- Low RAM design (in-process single-threaded libav decode straight into mmap-backed SHM, no intermediate frame). Player RAM (GUI closed) is the metric that matters: layer-shell/player ~83 MB RSS / ~59 MB PSS at 1080p original speed (CPU-only), down from ~200 MB RSS / ~150 MB PSS with the external-ffmpeg backend — see [docs/PERFORMANCE.md](docs/PERFORMANCE.md)
- Original video speed by default (`fps = 0` / `--fps 0`)
- Optional FPS cap (for lower CPU/GPU/power use)
- Pause on fullscreen/lock (and optional battery) with decoder released while hidden (Linux/KDE best supported)
- Resolution override (or native screen resolution)
- Output / monitor selection (`--output`; on Windows: device name, 1-based index, or `all`)
- Autostart on login:
  - Linux: user `systemd` service
  - Windows (experimental): `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`
- Minimal Tauri GUI with a sidebar for **Wallpaper**, **About** (builder & backend details) and **License** (GPL-3.0-only):
  - browse any folder (folder picker only; pick videos from the list)
  - monitor dropdown listing detected displays with resolutions, plus Auto (and All monitors on Windows, experimental)
  - resolution fields auto-filled from the video's detected resolution, editable to downscale
  - apply / stop wallpaper, active-video indicator
  - save settings & toggle autostart
  - wallpaper keeps running when the GUI is minimized or closed
- **Windows auto-updater (experimental):** checks GitHub Releases on startup, verifies `SHA256SUMS.txt`, installs the latest NSIS setup silently, and relaunches the app (resuming the player if it was running)
- **Linux updates:** manual via `install.sh` (see [Updating](#updating))

## Supported formats

In the GUI, browse any folder and choose from:

| Category | Extensions |
| --- | --- |
| Video | `mp4`, `mkv`, `webm`, `mov`, `avi`, `m4v`, `mpg`, `mpeg` |
| Images / animated | `gif`, `webp`, `png`, `jpg`, `jpeg`, `bmp` |

The player itself is not limited to that list: any video container/codec supported by libavcodec (or `ffmpeg` / `gst-launch-1.0` on Linux) can be passed directly with `--file`, including `flv`, `wmv`, `ts`, `ogv`, and more. On KDE Plasma, playback is handled by QtMultimedia with its FFmpeg backend, so coverage depends on your installed Qt6 multimedia plugins. Only video is played — audio is not output.

## Requirements

### Linux

- Linux with a Wayland session
- `ffmpeg` and `ffprobe` (or `gst-launch-1.0` as a fallback)
- On KDE Plasma: `kpackagetool6`, `qdbus6`, and QtMultimedia with its FFmpeg backend (`qt6-multimedia` + `qt6-multimedia-ffmpeg` on Arch) for the native video wallpaper plugin
- On other Wayland compositors: compositor support for `wlr-layer-shell`
- GUI: Tauri 2 (WebKitGTK on Linux, WebView2 on Windows). GUI RAM is excluded from the wallpaper metric — it is setup-only and closes while the player keeps running.

Arch Linux (typical, KDE Plasma):

```bash
sudo pacman -S ffmpeg qt6-multimedia qt6-multimedia-ffmpeg webkit2gtk-4.1
```

### Windows 10/11 (experimental)

- Windows 10 (1809+) or Windows 11, x86_64
- `ffmpeg.exe` — bundled in the official installer, or provide your own via `--ffmpeg`
- Note: Windows support is experimental and has not been runtime-validated on real hardware yet.

## Linux packaging

- **AUR (Arch, recommended):** `packaging/aur/PKGBUILD` (source) and `packaging/aur/PKGBUILD-bin` (prebuilt). These install runtime deps automatically.
- **Flatpak (local/WIP):** `packaging/flatpak/com.sajidasim.rustpaper.yml`. Good for bundling deps, but Linux desktop integration (systemd user service / KDE tools) is limited by sandboxing.

## Usage

### GUI (recommended)

Launch **RustPaper** from your application menu (installed by `install.sh` on Linux or the NSIS installer on Windows), or run `rustpaper-gui` from a terminal.

What you can do in the GUI:
- switch sidebar modules: **Wallpaper** (settings), **About** (builder, version, platform/backend, links), **License** (GPL-3.0-only summary and full text link)
- choose a folder containing videos and select a video from the list (double-click to apply)
- pick a detected monitor from the **Monitor / Output** dropdown (Auto, or All monitors on Windows)
- review the auto-filled video resolution and change width/height to downscale (or click **Native** for 0 = native)
- set FPS (`0 = original speed`), mute, quick presets, autostart
- apply/stop wallpaper and see which video is currently active

### CLI (player)

```bash
rustpaper --file /path/to/video.mp4
rustpaper --file /path/to/video.mp4 --fps 0    # original speed
rustpaper --file /path/to/video.mp4 --fps 20   # cap FPS
rustpaper --file /path/to/video.mp4 --width 1280 --height 720
rustpaper --file /path/to/video.mp4 --output HDMI-A-1          # Linux
rustpaper.exe --file "C:\Videos\loop.mp4" --output "\\.\DISPLAY1" --ffmpeg "C:\ffmpeg\bin\ffmpeg.exe"  # Windows
rustpaper.exe --file "C:\Videos\loop.mp4" --output all  # span all monitors
```

Stop with `Ctrl+C` or from the GUI.

## Updating

### Windows 10/11 (automatic)

Open RustPaper — if a newer release is available, an **Update available: vX.Y.Z** banner appears in the top bar. Click **Update now**: the app downloads the installer from GitHub Releases, verifies its SHA256 against `SHA256SUMS.txt`, stops the player, installs silently after the GUI closes, and relaunches RustPaper (resuming playback if it was running).

### Linux (manual / AUR / one-command installer)

No automatic updater. Options:

- **Arch Linux (recommended):** AUR templates in `packaging/aur/` (`rustpaper` source build or `rustpaper-bin` prebuilt). They install runtime deps automatically.
- **One-command Linux installer (downloads latest GitHub release):**

```bash
curl -fsSL https://raw.githubusercontent.com/NicolaeBlackfang/RustPaper/main/install-linux.sh | bash
```

This installs the RustPaper binaries/files to `~/.local` but **does not install system deps** (ffmpeg/libav, webkit2gtk/gtk). On Arch install deps with:

```bash
sudo pacman -S ffmpeg webkit2gtk-4.1 gtk3 qt6-multimedia qt6-multimedia-ffmpeg
```

- **Manual release tarball:**

```bash
tar -xzf RustPaper-vX.Y.Z-linux-x86_64.tar.gz
cd RustPaper-vX.Y.Z-linux-x86_64
sha256sum -c SHA256SUMS.txt   # optional, if you downloaded the checksums file
./install.sh
```

Restart `rustpaper-gui` afterwards; your config and autostart service remain intact.

## Autostart & Config

| Item | Linux | Windows |
| --- | --- | --- |
| Config | `~/.config/rustpaper/config.toml` | `%APPDATA%\rustpaper\config.toml` |
| Runtime (PID/log) | `${XDG_RUNTIME_DIR:-/run/user/$UID}/rustpaper/` | `%LOCALAPPDATA%\rustpaper\` |
| Autostart | `~/.config/systemd/user/rustpaper.service` | `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` (`RustPaper`) |

## Notes

- Single output per player process (run another instance with `--output` for another screen; on Windows use `--output all` to span all screens).
- Stopping the wallpaper destroys the desktop overlay window; your original static wallpaper is untouched.
- On KDE Plasma, an event-driven KWin watcher (`rustpaper-policy`) pauses the wallpaper when a fullscreen or maximized window covers the desktop (or while the screen is locked) and resumes it automatically. The layer-shell/Windows player also pauses on lock/battery (optional) and releases its decoder while hidden. See [docs/PERFORMANCE.md](docs/PERFORMANCE.md).
- Linux (Phase 3): the default `av` backend decodes in-process with single-threaded libav and writes BGRA directly into the Wayland SHM buffer (measured ~59 MB PSS at 1080p original speed with the GUI closed; see [docs/PERFORMANCE.md](docs/PERFORMANCE.md)). Use `--backend ffmpeg` for the legacy external-process decoder, with optional `--hwaccel auto|vaapi|vulkan` (default off, best-effort).
- The GUI is a Tauri window (WebKitGTK/WebView2). Its RAM usage does not count as wallpaper RAM because it is only used for setup; closing it exits the GUI only and the wallpaper keeps running.
- On KDE Plasma Wayland, RustPaper installs and uses a **Plasma wallpaper plugin** (`org.rustpaper.video`) so the video sits in the real desktop layer: desktop icons stay above it and right/left-click desktop menus work normally (requires `qt6-multimedia` + `qt6-multimedia-ffmpeg`). On other Wayland compositors it falls back to a `wlr-layer-shell` background surface (click-through).
- Autostart always launches the single selected video; on Plasma the plugin itself persists across logins and the legacy layer-shell service is disabled so two wallpapers cannot start at once. The GUI highlights the currently active video with an **ACTIVE** badge and shows its name under **Active wallpaper**.
- On KDE Plasma the native plugin uses its own QtMultimedia playback, so FPS/resolution caps and output selection apply to the `wlr-layer-shell` / Windows player instead.
- See [docs/LINUX.md](docs/LINUX.md) for the full compositor matrix (KDE Plasma, Hyprland, Sway, Wayfire, River, Labwc, GNOME/X11 status), the `RUSTPAPER_BACKEND` override, and troubleshooting.
- See [docs/WINDOWS.md](docs/WINDOWS.md) for Windows-specific issues (SmartScreen, antivirus, WebView2, Explorer restarts, multi-monitor DPI, auto-updater, CPU usage).
- The Windows installer bundles a GPL build of `ffmpeg`; see [LICENSE](LICENSE) and ffmpeg's own license notices.

## Security

RustPaper runs with normal user privileges, collects no telemetry, and verifies checksums on Windows updates. Like any media app, it depends on third-party decoders and webview runtimes, so it cannot be guaranteed "fully secure". See [SECURITY.md](SECURITY.md) for supported versions, security design, known limitations, and how to report a vulnerability privately.

## Contributing

Contributions are welcome. Please read:

- [CONTRIBUTING.md](CONTRIBUTING.md)
- [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md)
- [SECURITY.md](SECURITY.md)

## License

Licensed under the **GNU General Public License v3.0 (GPL-3.0-only)**. See [LICENSE](LICENSE).

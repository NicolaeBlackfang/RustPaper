# Contributing to RustPaper

Thanks for your interest in improving RustPaper.

## Project scope

RustPaper is a low-RAM live video wallpaper for **Linux (Wayland, `wlr-layer-shell`)** and **Windows 10/11 (desktop host window)**, with a small Rust player and a Tauri GUI controller.

Please keep changes focused, lightweight, and compatible with the project's low-RAM goal.

## Code layout

- Backend/player (`Backend/src/`): `main.rs` is only the entrypoint. CLI parsing, config, decoding, signal handling, and platform backends live in separate modules (`cli.rs`, `config.rs`, `decoder.rs`, `signal.rs`, `platform/linux/`, `platform/windows/`).
- GUI host (`GUI/src-tauri/src/`): split into `config.rs`, `commands.rs`, `player/{mod,linux,windows}.rs`, and `updater.rs` (Windows). Keep platform-specific code behind `#[cfg(...)]` modules.
- GUI frontend (`GUI/ui/`): plain HTML/CSS/JS, no build step.
- Linux desktop integrations (`GUI/linux/`): KDE Plasma wallpaper plugin and KWin policy script.

## Before opening an issue

- Search existing issues first.
- Include your OS, version, desktop environment/session (Wayland on Linux), GPU, and logs.
- For wallpaper playback issues, include:
  - the video format/codec
  - the command you used
  - Linux: output of `systemctl --user status rustpaper.service --no-pager` (if using the service) and `${XDG_RUNTIME_DIR:-/run/user/$UID}/rustpaper/player.log`
  - Windows: `%LOCALAPPDATA%\rustpaper\player.log` and whether the bundled `ffmpeg.exe` was used

## Development setup

### Requirements

- Rust toolchain (`cargo`, `rustc`)
- `ffmpeg` and `ffprobe` (on Windows, `ffmpeg.exe` can be bundled in `GUI/src-tauri/resources/`)
- For Linux GUI builds: Wayland session with `wlr-layer-shell` support and Tauri Linux dependencies (WebKitGTK 4.1 / GTK stack)
- For KDE Plasma plugin testing: `qt6-multimedia`, `qt6-multimedia-ffmpeg`, `kpackagetool6`, `qdbus6`/`kwriteconfig6`
- For Windows GUI bundling: Windows 10/11 + [Tauri CLI v2](https://v2.tauri.app/start/prerequisites/)

Arch Linux (typical):

```bash
sudo pacman -S ffmpeg webkit2gtk-4.1 gtk3 base-devel qt6-multimedia qt6-multimedia-ffmpeg
```

### Build

```bash
# player
cargo build --release -p rustpaper

# GUI (Tauri)
cargo build --release --manifest-path GUI/src-tauri/Cargo.toml
```

Cross-checking the Windows player from Linux:

```bash
rustup target add x86_64-pc-windows-gnu
cargo check -p rustpaper --target x86_64-pc-windows-gnu
```

### Run locally

```bash
./target/release/rustpaper-gui
# or player only
./target/release/rustpaper --file /path/to/video.mp4
```

## Pull requests

- Keep PRs small and focused.
- Explain the problem and the fix.
- Test on the relevant platform(s) when possible.
- Do not commit build artifacts (`target/`, `dist/`, or staged `GUI/src-tauri/resources/` are ignored).
- Update `README.md` when behavior/options change.

## Commit style

Clear commit messages are appreciated, for example:

- `fix: handle ffmpeg decode failure gracefully`
- `windows: add WorkerW desktop host window`
- `refactor: split player main.rs into modules`
- `docs: update install instructions`

## Code of Conduct

By participating, you agree to follow the [Code of Conduct](CODE_OF_CONDUCT.md).

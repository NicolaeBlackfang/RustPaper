# Contributing to RustPaper

Thanks for your interest in improving RustPaper.

## Project scope

RustPaper is a **Linux-only** live video wallpaper for **Wayland** (KDE Plasma / wlroots `wlr-layer-shell`) with a low-RAM Rust player and a Tauri GUI controller.

Please keep changes focused, lightweight, and compatible with the project's low-RAM goal.

## Before opening an issue

- Search existing issues first.
- Include your distro, desktop environment/session (Wayland), GPU, and logs when reporting bugs.
- For wallpaper playback issues, include:
  - the video format/codec
  - the command you used
  - output of `systemctl --user status rustpaper.service --no-pager` (if using the service)
  - logs from `${XDG_RUNTIME_DIR:-/run/user/$UID}/rustpaper/player.log`

## Development setup

### Requirements

- Linux + Wayland session with `wlr-layer-shell` support
- Rust toolchain (`cargo`, `rustc`)
- `ffmpeg` and `ffprobe`
- Tauri Linux dependencies (WebKitGTK 4.1 / GTK stack)

Arch Linux (typical):

```bash
sudo pacman -S ffmpeg webkit2gtk-4.1 gtk3 base-devel
```

### Build

```bash
# player
cargo build --release -p rustpaper

# GUI (Tauri)
cargo build --release --manifest-path gui/src-tauri/Cargo.toml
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
- Test on a real Wayland session when possible.
- Do not commit build artifacts (`target/` is ignored).
- Update `README.md` when behavior/options change.

## Commit style

Clear commit messages are appreciated, for example:

- `fix: handle ffmpeg decode failure gracefully`
- `gui: improve settings layout`
- `docs: update install instructions`

## Code of Conduct

By participating, you agree to follow the [Code of Conduct](CODE_OF_CONDUCT.md).

# Packaging

This folder contains Linux packaging/install helpers. Keep these in sync with `README.md` and `docs/LINUX.md`.

## Arch Linux (AUR)

Two templates are provided:

- `packaging/aur/PKGBUILD` - builds from a release source tag (`vX.Y.Z`).
- `packaging/aur/PKGBUILD-bin` - installs a prebuilt Linux release tarball.

### Local build/install (source PKGBUILD)

```bash
cd packaging/aur
# update pkgver and sha256sums first
makepkg -si
```

For AUR publishing, copy the chosen PKGBUILD to an AUR repo (`rustpaper` or `rustpaper-bin`), generate `.SRCINFO` with `makepkg --printsrcinfo > .SRCINFO`, and push.

Notes:
- The player uses the in-process `av` backend by default and links to system FFmpeg/libav.
- GUI depends on `webkit2gtk-4.1`.
- KDE Plasma plugin mode needs `qt6-multimedia` + `qt6-multimedia-ffmpeg` (optional deps).
- `-bin` packages are the easiest for end users; source packages must track local FFmpeg/ABI changes.

## Flatpak (local/WIP)

A local manifest is provided at `packaging/flatpak/com.sajidasim.rustpaper.yml`.

Build locally:

```bash
flatpak install flathub org.gnome.Platform//47 org.gnome.Sdk//47 \
  org.freedesktop.Sdk.Extension.rust-stable//24.08 org.freedesktop.Sdk.Extension.llvm18//24.08

# For offline/reproducible builds, vendor Cargo deps and include generated sources.
flatpak-builder --user --install --force-clean build-dir packaging/flatpak/com.sajidasim.rustpaper.yml
flatpak run com.sajidasim.rustpaper
```

Caveats:
- Flatpak sandboxing conflicts with RustPaper's Linux integration features (systemd user service, `kpackagetool6`, `qdbus`/`kwriteconfig6`, Plasma/KWin scripts). The manifest includes permissive overrides for local use, but native packaging (AUR/.deb/.rpm) gives better desktop integration.
- The manifest is a starting point; Flathub submission needs vendored dependencies and sandbox/permission review.


## Universal Linux installer (GitHub release)

`install-linux.sh` downloads the latest Linux release tarball from GitHub, verifies SHA256 when available, and installs binaries/files into `~/.local`.

```bash
curl -fsSL https://raw.githubusercontent.com/NicolaeBlackfang/RustPaper/main/install-linux.sh | bash
```

It does **not** install system dependencies. Use AUR/native packages for automatic dependency installation.

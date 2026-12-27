#!/usr/bin/env bash
set -euo pipefail

REPO="NicolaeBlackfang/RustPaper"
PREFIX="${PREFIX:-$HOME/.local}"
BIN_DIR="$PREFIX/bin"
APP_DIR="$PREFIX/share/applications"
ICON_DIR="$PREFIX/share/icons/hicolor/256x256/apps"

need() { command -v "$1" >/dev/null 2>&1 || { echo "Missing required command: $1" >&2; exit 1; }; }
need curl
need tar
need sha256sum

ARCH="$(uname -m)"
case "$ARCH" in
  x86_64|amd64) ASSET_ARCH="x86_64" ;;
  *) echo "Unsupported Linux arch: $ARCH (only x86_64 release is currently packaged)" >&2; exit 1 ;;
esac

TMP="$(mktemp -d)"
cleanup() { rm -rf "$TMP"; }
trap cleanup EXIT

echo "==> Finding latest RustPaper Linux release..."
API="https://api.github.com/repos/${REPO}/releases/latest"
# Avoid jq dependency.
TAG="$(curl -fsSL "$API" | grep -m1 '"tag_name"' | sed -E 's/.*"tag_name"[[:space:]]*:[[:space:]]*"([^"]+)".*/\1/')"
if [[ -z "$TAG" ]]; then
  echo "Could not determine latest release tag from GitHub." >&2
  exit 1
fi
VER="${TAG#v}"
ASSET="RustPaper-v${VER}-linux-${ASSET_ARCH}.tar.gz"
BASE="https://github.com/${REPO}/releases/download/${TAG}"
echo "==> Latest release: $TAG"

echo "==> Downloading $ASSET"
curl -fL --progress-bar -o "$TMP/$ASSET" "$BASE/$ASSET"
if curl -fsSL -o "$TMP/SHA256SUMS.txt" "$BASE/SHA256SUMS.txt"; then
  echo "==> Verifying checksum"
  (cd "$TMP" && grep " $ASSET$" SHA256SUMS.txt | sha256sum -c -)
else
  echo "==> SHA256SUMS.txt not found for this release; skipping checksum verification."
fi

echo "==> Extracting"
mkdir -p "$TMP/extract"
tar -xzf "$TMP/$ASSET" -C "$TMP/extract"

# Find binaries in the extracted tarball (layout may vary by release).
ROOT="$(find "$TMP/extract" -type f -name rustpaper-gui -printf '%h\n' | head -n1)"
if [[ -z "$ROOT" ]]; then
  echo "Could not find rustpaper-gui in the release archive." >&2
  exit 1
fi

echo "==> Installing to $PREFIX"
install -Dm755 "$ROOT/rustpaper" "$BIN_DIR/rustpaper"
install -Dm755 "$ROOT/rustpaper-gui" "$BIN_DIR/rustpaper-gui"

# Icon (optional)
ICON=""
for c in "$ROOT/rustpaper.png" "$ROOT/GUI/src-tauri/icons/icon.png" "$ROOT/gui/src-tauri/icons/icon.png" "$ROOT/icon.png"; do
  if [[ -f "$c" ]]; then ICON="$c"; break; fi
done
if [[ -n "$ICON" ]]; then
  install -Dm644 "$ICON" "$ICON_DIR/rustpaper.png"
fi

mkdir -p "$APP_DIR"
cat > "$APP_DIR/rustpaper.desktop" <<DESK
[Desktop Entry]
Type=Application
Name=RustPaper
Comment=Low-RAM live video wallpaper
Exec=$BIN_DIR/rustpaper-gui
Icon=rustpaper
Terminal=false
Categories=Utility;Settings;
StartupWMClass=RustPaper
DESK

# Install KDE Plasma plugin/KWin script if present in archive (best effort).
PLASMA_SRC=""
for c in "$ROOT/GUI/linux/plasma-plugin" "$ROOT/plasma-wallpaper" "$ROOT/plasma/wallpaper/org.rustpaper.video"; do
  if [[ -d "$c" ]]; then PLASMA_SRC="$c"; break; fi
done
KWIN_SRC=""
for c in "$ROOT/GUI/linux/kwin-policy" "$ROOT/kwin-policy" "$ROOT/plasma/kwin-policy"; do
  if [[ -d "$c" ]]; then KWIN_SRC="$c"; break; fi
done
if command -v kpackagetool6 >/dev/null 2>&1; then
  PLASMA_DST="$HOME/.local/share/plasma/wallpapers/org.rustpaper.video"
  KWIN_DST="$HOME/.local/share/kwin/scripts/rustpaper-policy"
  if [[ -n "$PLASMA_SRC" ]]; then
    if [[ -d "$PLASMA_DST" ]]; then kpackagetool6 --type Plasma/Wallpaper -u "$PLASMA_SRC" >/dev/null 2>&1 || true
    else kpackagetool6 --type Plasma/Wallpaper -i "$PLASMA_SRC" >/dev/null 2>&1 || true; fi
  fi
  if [[ -n "$KWIN_SRC" ]]; then
    if [[ -d "$KWIN_DST" ]]; then kpackagetool6 --type KWin/Script -u "$KWIN_SRC" >/dev/null 2>&1 || true
    else kpackagetool6 --type KWin/Script -i "$KWIN_SRC" >/dev/null 2>&1 || true; fi
  fi
  if command -v kwriteconfig6 >/dev/null 2>&1; then
    kwriteconfig6 --file kwinrc --group Plugins --key rustpaper-policyEnabled true >/dev/null 2>&1 || true
  fi
fi

echo
echo "==> RustPaper $TAG installed."
echo "    Run: $BIN_DIR/rustpaper-gui"
echo
echo "==> Runtime dependencies (must be installed by your system package manager):"
echo "    - ffmpeg (and libavcodec/libavformat/libavutil/libswscale for this build)"
echo "    - webkit2gtk-4.1 + gtk3 (for the GUI)"
echo "    - KDE Plasma plugin mode (optional): qt6-multimedia + qt6-multimedia-ffmpeg"
echo
if command -v pacman >/dev/null 2>&1; then
  echo "Arch Linux detected. Install deps with:"
  echo "  sudo pacman -S ffmpeg webkit2gtk-4.1 gtk3 qt6-multimedia qt6-multimedia-ffmpeg"
elif command -v apt >/dev/null 2>&1; then
  echo "Debian/Ubuntu detected. Install deps with (package names may vary):"
  echo "  sudo apt install ffmpeg libwebkit2gtk-4.1-0 libgtk-3-0"
elif command -v dnf >/dev/null 2>&1; then
  echo "Fedora detected. Install deps with (package names may vary):"
  echo "  sudo dnf install ffmpeg webkit2gtk4.1 gtk3"
fi
echo
echo "Note: this installs RustPaper files only. It does not install system dependencies."

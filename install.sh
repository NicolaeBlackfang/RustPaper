#!/usr/bin/env bash
set -euo pipefail

PREFIX="${PREFIX:-$HOME/.local}"
BIN_DIR="$PREFIX/bin"
APP_DIR="$PREFIX/share/applications"
ICON_DIR="$PREFIX/share/icons/hicolor/256x256/apps"
PLASMA_DIR="$PREFIX/share/plasma/wallpapers/org.rustpaper.video"
KWIN_DIR="$PREFIX/share/kwin/scripts/rustpaper-policy"

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
cd "$SCRIPT_DIR"

if [[ ! -f ./target/release/rustpaper || ! -f ./target/release/rustpaper-gui ]]; then
  echo "Missing release binaries. Build first:"
  echo "  cargo build --release -p rustpaper -p rustpaper-gui"
  exit 1
fi

install -Dm755 ./target/release/rustpaper "$BIN_DIR/rustpaper"
install -Dm755 ./target/release/rustpaper-gui "$BIN_DIR/rustpaper-gui"
install -Dm644 ./GUI/src-tauri/icons/icon.png "$ICON_DIR/rustpaper.png"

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

# Install KDE Plasma plugin/KWin script for the current user (best effort).
if command -v kpackagetool6 >/dev/null 2>&1; then
  if [[ -d "$PLASMA_DIR" ]]; then
    kpackagetool6 --type Plasma/Wallpaper -u ./GUI/linux/plasma-plugin >/dev/null 2>&1 || true
  else
    kpackagetool6 --type Plasma/Wallpaper -i ./GUI/linux/plasma-plugin >/dev/null 2>&1 || true
  fi
  if [[ -d "$KWIN_DIR" ]]; then
    kpackagetool6 --type KWin/Script -u ./GUI/linux/kwin-policy >/dev/null 2>&1 || true
  else
    kpackagetool6 --type KWin/Script -i ./GUI/linux/kwin-policy >/dev/null 2>&1 || true
  fi
fi

if command -v kwriteconfig6 >/dev/null 2>&1; then
  kwriteconfig6 --file kwinrc --group Plugins --key rustpaper-policyEnabled true >/dev/null 2>&1 || true
fi

echo "Installed RustPaper to $PREFIX"
echo "Run: $BIN_DIR/rustpaper-gui"

#!/usr/bin/env bash
# Installs Fog of Command as an AppImage with a start menu entry (Linux).
# The installed game checks GitHub for updates at start and updates itself.
#   scripts/install-launcher.sh            build here and install
#   scripts/install-launcher.sh --release  download the latest release instead
#   scripts/install-launcher.sh --remove   uninstall the launcher
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
BIN_DIR="$HOME/.local/bin"
ICON_DIR="$HOME/.local/share/icons/hicolor/128x128/apps"
APP_DIR="$HOME/.local/share/applications"
NAME="fog-of-command"
REPO="M4XM77R/fog-of-command"
KEY="$HOME/.tauri/fog-of-command.key"
TARGET="$BIN_DIR/$NAME.AppImage"

if [[ "${1:-}" == "--remove" ]]; then
  rm -f "$TARGET" "$BIN_DIR/$NAME" "$ICON_DIR/$NAME.png" "$APP_DIR/$NAME.desktop"
  echo "Launcher removed. Save game stays in ~/.local/share/local.fogofcommand.app/"
  exit 0
fi

mkdir -p "$BIN_DIR" "$ICON_DIR" "$APP_DIR"
cd "$ROOT"
# linuxdeploy refuses icons other users cannot read.
chmod -R a+rX src-tauri/icons

if [[ "${1:-}" == "--release" ]]; then
  echo "Downloading the latest release..."
  url="$(curl -fsSL "https://api.github.com/repos/$REPO/releases/latest" \
    | grep -o '"browser_download_url": *"[^"]*\.AppImage"' | head -n1 | cut -d'"' -f4)"
  [[ -n "$url" ]] || { echo "No release found on GitHub yet."; exit 1; }
  curl -fL "$url" -o "$TARGET.part"
  mv "$TARGET.part" "$TARGET"
else
  echo "Building release (takes a few minutes the first time)..."
  if [[ -f "$KEY" ]]; then
    # Signs the update files too, so a local build can publish a release.
    TAURI_SIGNING_PRIVATE_KEY="$(cat "$KEY")" TAURI_SIGNING_PRIVATE_KEY_PASSWORD="" \
      npm run tauri build -- --bundles appimage
  else
    npm run tauri build -- --bundles appimage \
      --config '{"bundle":{"createUpdaterArtifacts":false}}'
  fi
  image="$(ls -t "$ROOT"/target/release/bundle/appimage/*.AppImage | head -n1)"
  install -m 755 "$image" "$TARGET"
fi
chmod 755 "$TARGET"
rm -f "$BIN_DIR/$NAME" # the plain binary of older launchers

install -m 644 "$ROOT/src-tauri/icons/128x128.png" "$ICON_DIR/$NAME.png"
cat > "$APP_DIR/$NAME.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Fog of Command
Comment=Lead your unit by radio. Hold the front. Never quite know.
Exec=$TARGET
Icon=$NAME
Terminal=false
Categories=Game;StrategyGame;
StartupWMClass=fog-app
DESKTOP
update-desktop-database "$APP_DIR" 2>/dev/null || true
echo "Installed: look for \"Fog of Command\" in your app launcher."

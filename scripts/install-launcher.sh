#!/usr/bin/env bash
# Builds Fog of Command in release mode and installs a start menu entry
# (Linux desktop file). Run it again after changes to update the installed game.
#   scripts/install-launcher.sh            build + install
#   scripts/install-launcher.sh --remove   uninstall the launcher
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
BIN_DIR="$HOME/.local/bin"
ICON_DIR="$HOME/.local/share/icons/hicolor/128x128/apps"
APP_DIR="$HOME/.local/share/applications"
NAME="fog-of-command"

if [[ "${1:-}" == "--remove" ]]; then
  rm -f "$BIN_DIR/$NAME" "$ICON_DIR/$NAME.png" "$APP_DIR/$NAME.desktop"
  echo "Launcher removed. Save game stays in ~/.local/share/local.fogofcommand.app/"
  exit 0
fi

cd "$ROOT"
echo "Building release (takes a few minutes the first time)..."
npm run tauri build -- --no-bundle

mkdir -p "$BIN_DIR" "$ICON_DIR" "$APP_DIR"
install -m 755 "$ROOT/target/release/fog-app" "$BIN_DIR/$NAME"
install -m 644 "$ROOT/src-tauri/icons/128x128.png" "$ICON_DIR/$NAME.png"
cat > "$APP_DIR/$NAME.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Fog of Command
Comment=Lead your unit by radio. Build the base. Never quite know.
Exec=$BIN_DIR/$NAME
Icon=$NAME
Terminal=false
Categories=Game;StrategyGame;
StartupWMClass=fog-app
DESKTOP
update-desktop-database "$APP_DIR" 2>/dev/null || true
echo "Installed: look for \"Fog of Command\" in your app launcher."

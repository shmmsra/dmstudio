#!/usr/bin/env bash
# DM Studio installer and updater for macOS (Apple Silicon).
#
#   curl -fsSL https://raw.githubusercontent.com/shmmsra/dmstudio/main/scripts/install.sh | bash
#
# Re-run to update. Installs the latest GitHub Release unless DMSTUDIO_VERSION
# (for example v0.2.0) is set. Models, settings, and images live in the user's
# app-data folder and are never touched.
set -euo pipefail

REPO="${DMSTUDIO_REPO:-shmmsra/dmstudio}"
VERSION="${DMSTUDIO_VERSION:-latest}"
ASSET="DMStudio-macos-arm64.zip"
APP="DM Studio.app"

fail() {
  echo "error: $*" >&2
  exit 1
}

[ "$(uname -s)" = "Darwin" ] || fail "this installer is for macOS; on Windows use install.ps1"
[ "$(uname -m)" = "arm64" ] || fail "DM Studio requires an Apple Silicon Mac"

if [ -n "${DMSTUDIO_INSTALL_DIR:-}" ]; then
  INSTALL_DIR="$DMSTUDIO_INSTALL_DIR"
elif [ -d "$HOME/Applications/$APP" ]; then
  INSTALL_DIR="$HOME/Applications"
elif [ -w /Applications ]; then
  INSTALL_DIR="/Applications"
else
  INSTALL_DIR="$HOME/Applications"
fi

if pgrep -f "/$APP/Contents/MacOS/" >/dev/null 2>&1; then
  fail "DM Studio is running; quit it and run the installer again"
fi

if [ "$VERSION" = "latest" ]; then
  URL="https://github.com/$REPO/releases/latest/download/$ASSET"
else
  URL="https://github.com/$REPO/releases/download/$VERSION/$ASSET"
fi

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

echo "Downloading $URL"
curl -fL --progress-bar -o "$WORK/$ASSET" "$URL" || fail "download failed"
ditto -x -k "$WORK/$ASSET" "$WORK/unpacked"
[ -d "$WORK/unpacked/$APP" ] || fail "the download does not contain $APP"

# Builds are unsigned (ad-hoc signed); clear quarantine so Gatekeeper allows launch.
xattr -dr com.apple.quarantine "$WORK/unpacked/$APP" 2>/dev/null || true

mkdir -p "$INSTALL_DIR"
if [ -d "$INSTALL_DIR/$APP" ]; then
  echo "Replacing $INSTALL_DIR/$APP"
  mv "$INSTALL_DIR/$APP" "$WORK/previous.app"
fi
if ! mv "$WORK/unpacked/$APP" "$INSTALL_DIR/$APP"; then
  [ -d "$WORK/previous.app" ] && mv "$WORK/previous.app" "$INSTALL_DIR/$APP"
  fail "could not install into $INSTALL_DIR"
fi

INSTALLED="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "$INSTALL_DIR/$APP/Contents/Info.plist" 2>/dev/null || echo unknown)"
echo "DM Studio $INSTALLED installed in $INSTALL_DIR"
echo "Open it with: open \"$INSTALL_DIR/$APP\""

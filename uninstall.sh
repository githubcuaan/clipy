#!/usr/bin/env bash
set -euo pipefail

PREFIX="${PREFIX:-$HOME/.local}"
BIN="$PREFIX/bin/clipy"
HYPR_DIR="$HOME/.config/hypr"

if [ -e "$BIN" ] || [ -L "$BIN" ]; then
  rm "$BIN"
  echo "Removed $BIN"
fi

# Clean up files from older script-based installations too.
if [ -d "$PREFIX/share/clipy" ]; then
  rm -r "$PREFIX/share/clipy"
fi

if [ -f "$HYPR_DIR/clipy.lua" ]; then
  rm "$HYPR_DIR/clipy.lua"
  if [ -f "$HYPR_DIR/hyprland.lua" ]; then
    sed -i '/^-- clipy$/d; /^require("clipy")$/d' "$HYPR_DIR/hyprland.lua"
  fi
fi
echo "clipy uninstalled."

#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")" && pwd)"
PREFIX="${PREFIX:-$HOME/.local}"
BIN_DIR="$PREFIX/bin"

stop_old_clipy() {
  local installed_path running_path pid
  installed_path="$(readlink -f "$BIN_DIR/clipy")"
  while IFS= read -r pid; do
    running_path="$(readlink "/proc/$pid/exe" 2>/dev/null || true)"
    if [ "$running_path" = "$installed_path" ] ||
       [ "$running_path" = "$installed_path (deleted)" ]; then
      kill -TERM "$pid" 2>/dev/null || true
      echo "Stopped running clipy ($pid) so the next launch uses the new version."
    fi
  done < <(pgrep -u "$(id -u)" -x clipy || true)
}

install_clipy() {
  cd "$SCRIPT_DIR"
  npm install
  npm run build
  mkdir -p "$BIN_DIR"
  # Replace the legacy script symlink without writing through it.
  if [ -L "$BIN_DIR/clipy" ]; then
    rm "$BIN_DIR/clipy"
  fi
  install -m 755 "$SCRIPT_DIR/src-tauri/target/release/clipy" "$BIN_DIR/clipy"
  stop_old_clipy
  echo "Installed $BIN_DIR/clipy"
  echo "Set keybind: exec $BIN_DIR/clipy"
}

install_config() {
  local hypr_dir="$HOME/.config/hypr"
  local hypr_conf="$hypr_dir/hyprland.lua"
  local clipy_conf="$hypr_dir/clipy.lua"
  mkdir -p "$hypr_dir"
  cp "$SCRIPT_DIR/examples/hyprland.lua" "$clipy_conf"
  echo "Copied config to $clipy_conf"

  if [ ! -f "$hypr_conf" ]; then
    echo "Warning: $hypr_conf not found; add require(\"clipy\") manually." >&2
    return
  fi
  if ! grep -q 'require("clipy")' "$hypr_conf"; then
    cat >> "$hypr_conf" <<'EOF'

-- clipy
require("clipy")
EOF
  fi
  echo "Run hyprctl reload to apply."
}

install_clipy
if [ "${1:-}" = "--install-config" ]; then
  install_config
fi

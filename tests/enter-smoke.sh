#!/usr/bin/env bash
set -euo pipefail

# Exercise the real Tauri window without changing the user's clipboard.
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BIN="${CLIPY_BIN:-$ROOT/src-tauri/target/release/clipy}"
TMP="$(mktemp -d /tmp/opencode/clipy-enter.XXXXXX)"
PID=""
cleanup() {
  if [ -n "$PID" ]; then
    kill "$PID" 2>/dev/null || true
    wait "$PID" 2>/dev/null || true
  fi
  if [ "${CLIPY_TEST_REAL_COPY:-false}" = true ]; then
    /usr/bin/wl-copy --primary --clear 2>/dev/null || true
  fi
  rm -r "$TMP"
}
trap cleanup EXIT

cat > "$TMP/cliphist" <<'EOF'
#!/usr/bin/env bash
case "$1" in
  list) printf '1\tfn main() { println!("hello"); }\n' ;;
  decode) cat >/dev/null; printf 'fn main() { println!("hello"); }' ;;
  *) exit 2 ;;
esac
EOF
cat > "$TMP/wtype" <<'EOF'
#!/usr/bin/env bash
printf '%s\n' "$*" > "$CLIPY_TEST_PASTE"
EOF
cat > "$TMP/hyprctl" <<'EOF'
#!/usr/bin/env bash
if [ "${1:-}" = activewindow ] && [ "${2:-}" = -j ]; then
  printf '{"class":"%s","pid":%s,"address":"%s"}\n' \
    "$CLIPY_TEST_TARGET_CLASS" "$CLIPY_TEST_TARGET_PID" "$CLIPY_TEST_TARGET_ADDRESS"
else
  exec /usr/bin/hyprctl "$@"
fi
EOF
if [ "${CLIPY_TEST_REAL_COPY:-false}" = true ]; then
  cat > "$TMP/wl-copy" <<'EOF'
#!/usr/bin/env bash
/usr/bin/wl-copy --primary "$@"
printf 'done' > "$CLIPY_TEST_COPY"
EOF
else
  cat > "$TMP/wl-copy" <<'EOF'
#!/usr/bin/env bash
cat > "$CLIPY_TEST_COPY"
EOF
fi
chmod +x "$TMP/cliphist" "$TMP/wl-copy" "$TMP/wtype" "$TMP/hyprctl"

read -r target_pid target_address <<< "$(hyprctl activewindow -j | python3 -c '
import json, sys
w = json.load(sys.stdin)
print(w["pid"], w["address"])
')"
PATH="$TMP:$PATH" CLIPY_AUTOPASTE=true CLIPY_TEST_COPY="$TMP/copied" \
  CLIPY_TEST_PASTE="$TMP/pasted" \
  CLIPY_TEST_TARGET_CLASS="${CLIPY_TEST_TARGET_CLASS:-kitty}" \
  CLIPY_TEST_TARGET_PID="$target_pid" CLIPY_TEST_TARGET_ADDRESS="$target_address" \
  "$BIN" >"$TMP/stdout" 2>"$TMP/stderr" &
PID=$!
for _ in {1..40}; do
  if hyprctl clients -j | python3 -c '
import json, sys
pid = int(sys.argv[1])
sys.exit(0 if any(w.get("pid") == pid for w in json.load(sys.stdin)) else 1)
' "$PID"; then
    break
  fi
  if ! kill -0 "$PID" 2>/dev/null; then
    cat "$TMP/stderr" >&2
    exit 1
  fi
  sleep 0.1
done
address="$(hyprctl clients -j | python3 -c '
import json, sys
pid = int(sys.argv[1])
print(next(w["address"] for w in json.load(sys.stdin) if w.get("pid") == pid))
' "$PID")"
hyprctl dispatch "hl.dsp.focus({ window = 'address:$address' })" >/dev/null
if ! hyprctl activewindow -j | python3 -c '
import json, sys
sys.exit(0 if json.load(sys.stdin).get("pid") == int(sys.argv[1]) else 1)
' "$PID"; then
  echo "clipy window did not receive focus" >&2
  exit 1
fi
sleep 2
wtype -k Return
sleep 0.3
if ! kill -0 "$PID" 2>/dev/null; then
  cat "$TMP/stderr" >&2
  echo "clipy exited after Enter" >&2
  exit 1
fi
if [ ! -f "$TMP/copied" ]; then
  cat "$TMP/stderr" >&2
  echo "Enter did not copy an entry" >&2
  exit 1
fi
sleep 1
if [ ! -f "$TMP/pasted" ]; then
  cat "$TMP/stderr" >&2
  echo "auto-paste did not run" >&2
  exit 1
fi
if [ "${CLIPY_TEST_TARGET_CLASS:-kitty}" = firefox ]; then
  expected="-M ctrl v -m ctrl"
else
  expected="-M ctrl -M shift v -m shift -m ctrl"
fi
if [ "$(cat "$TMP/pasted")" != "$expected" ]; then
  echo "Wrong paste shortcut: $(cat "$TMP/pasted") (expected $expected)" >&2
  exit 1
fi
echo "Enter copied, triggered paste, and clipy stayed running"

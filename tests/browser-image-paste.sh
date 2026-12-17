#!/usr/bin/env bash
set -euo pipefail

# Manual end-to-end regression: CLIPY_TEST_WITH_APP=true replaces and restores
# the current clipboard; do not change the clipboard while this test runs.
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
TMP="$(mktemp -d /tmp/opencode/clipy-browser-paste.XXXXXX)"
PID=""
APP_PID=""
cleanup() {
  if [ -n "$APP_PID" ]; then
    kill "$APP_PID" 2>/dev/null || true
    wait "$APP_PID" 2>/dev/null || true
  fi
  if [ -n "$PID" ]; then
    kill "$PID" 2>/dev/null || true
    wait "$PID" 2>/dev/null || true
  fi
  if [ -f "$TMP/backup" ]; then
    wl-copy --type "$(cat "$TMP/backup-type")" \
      < "$TMP/backup" >/dev/null 2>&1
  fi
  rm -rf -- "$TMP"
}
trap cleanup EXIT
if [ "${CLIPY_TEST_WITH_APP:-false}" = true ]; then
  types="$(wl-paste --list-types)"
  if grep -qx 'image/png' <<< "$types"; then
    backup_type=image/png
  elif grep -qx 'text/plain;charset=utf-8' <<< "$types"; then
    backup_type='text/plain;charset=utf-8'
  elif grep -qx 'text/plain' <<< "$types"; then
    backup_type=text/plain
  else
    echo "Cannot safely restore this clipboard type." >&2
    exit 1
  fi
  printf '%s' "$backup_type" > "$TMP/backup-type"
  wl-paste --no-newline --type "$backup_type" > "$TMP/backup"
fi
cat > "$TMP/paste.html" <<'EOF'
<!doctype html>
<title>CLIPY-PASTE-PROBE</title>
<div id="target" contenteditable style="height:200px;padding:30px">
  Paste here
</div>
<script>
  target.focus();
  document.addEventListener("paste", event => {
    document.title = "CLIPY-PASTE-PROBE:" +
      [...event.clipboardData.items].map(item => item.kind + "/" + item.type)
        .join(",");
    event.preventDefault();
  });
</script>
EOF
chromium --user-data-dir="$TMP/profile" --no-first-run --disable-extensions \
  --ozone-platform=wayland --app="file://$TMP/paste.html" \
  >"$TMP/chromium.log" 2>&1 &
PID=$!
for _ in {1..50}; do
  address="$(hyprctl clients -j | python3 -c '
import json, sys
print(next((w["address"] for w in json.load(sys.stdin)
            if (w.get("title") or "").startswith("CLIPY-PASTE-PROBE")), ""))
')"
  [ -n "$address" ] && break
  sleep 0.1
done
[ -n "$address" ] || { echo "Browser test window did not open" >&2; exit 1; }
hyprctl dispatch "hl.dsp.focus({ window = 'address:$address' })" >/dev/null
if [ "${CLIPY_TEST_WITH_APP:-false}" = true ]; then
  cp docs/clipy-logo-removebg-preview.png "$TMP/image.png"
  cat > "$TMP/cliphist" <<'EOF'
#!/usr/bin/env bash
case "$1" in
  list) printf '1\t[[ binary data png ]]\n' ;;
  decode) cat >/dev/null; cat "$CLIPY_TEST_IMAGE" ;;
  *) exit 2 ;;
esac
EOF
  chmod +x "$TMP/cliphist"
  cat > "$TMP/wtype" <<'EOF'
#!/usr/bin/env bash
{
  printf 'args=%s\n' "$*"
  /usr/bin/hyprctl activewindow -j | python3 -c '
import json, sys
w = json.load(sys.stdin)
print("class=", w.get("class"), "pid=", w.get("pid"))
'
  printf 'types='
  /usr/bin/wl-paste --list-types | tr '\n' ','
  printf '\n'
} > "$CLIPY_TEST_WTYPE_LOG"
exec /usr/bin/wtype "$@"
EOF
  chmod +x "$TMP/wtype"
  PATH="$TMP:$PATH" CLIPY_TEST_IMAGE="$TMP/image.png" \
    CLIPY_TEST_WTYPE_LOG="$TMP/wtype.log" \
    "${CLIPY_BIN:-src-tauri/target/release/clipy}" \
    >"$TMP/app.log" 2>&1 &
  APP_PID=$!
  for _ in {1..50}; do
    app_address="$(hyprctl clients -j | python3 -c '
import json, sys
print(next((w["address"] for w in json.load(sys.stdin)
            if w.get("pid") == int(sys.argv[1])), ""))
' "$APP_PID")"
    [ -n "$app_address" ] && break
    sleep 0.1
  done
  [ -n "$app_address" ] || { echo "clipy did not open" >&2; exit 1; }
  hyprctl dispatch "hl.dsp.focus({ window = 'address:$app_address' })" >/dev/null
  sleep 2
  wtype -k Return
else
  wtype -M ctrl v -m ctrl
fi
for _ in {1..20}; do
  title="$(hyprctl clients -j | python3 -c '
import json, sys
print(next((w.get("title", "") for w in json.load(sys.stdin)
            if w.get("address") == sys.argv[1]), ""))
' "$address")"
  [[ "$title" != "CLIPY-PASTE-PROBE" ]] && break
  sleep 0.1
done
echo "$title"
if [ "${CLIPY_TEST_WITH_APP:-false}" = true ] && [[ "$title" == "CLIPY-PASTE-PROBE" ]]; then
  if [ -f "$TMP/wtype.log" ]; then
    cat "$TMP/wtype.log"
  else
    echo "wtype was not called"
  fi
  hyprctl dispatch "hl.dsp.focus({ window = 'address:$address' })" >/dev/null
  wtype -M ctrl v -m ctrl
  sleep 0.2
  echo "Manual paste: $(hyprctl clients -j | python3 -c '
import json, sys
print(next((w.get("title", "") for w in json.load(sys.stdin)
            if w.get("address") == sys.argv[1]), ""))
' "$address")"
fi
[[ "$title" == *"file/image/png"* ]]

#!/usr/bin/env bash
SCRIPT_DIR="$(cd "$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")" && pwd)"
source "$SCRIPT_DIR/backend.sh"
source "$SCRIPT_DIR/autopaste.sh"

items=$(cliphist list)
[ -z "$items" ] && exit 1

preview_cmd="$CLIPY_DIR/clipy-preview.sh {}"

chosen=$(echo "$items" | fzf \
  --prompt="$CLIPY_FZF_PROMPT" \
  --preview="$preview_cmd" \
  --preview-window="$CLIPY_FZF_PREVIEW_OPTS" \
  --bind='ctrl-d:execute(echo {} | cliphist delete)+reload(cliphist list)' \
  --header '󱫊 Ctrl-D: delete entry | 󱫆 Enter: copy')

[ -z "$chosen" ] && exit 0

decoded=$(echo "$chosen" | cliphist decode)
printf '$s' "$decoded" | wl-copy >/dev/null 2>&1

wl-paste -l >/dev/null

auto_paste

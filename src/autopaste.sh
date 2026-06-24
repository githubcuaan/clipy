#!/usr/bin/env bash

auto_paste() {
  if [ "$CLIPY_AUTOPASTE" != true ]; then
    return 0
  fi

  systemd-run --user --no-block bash -c "
    sleep '${CLIPY_AUTOPASTE_DELAY:-0.2}'
    wtype -M ctrl -M shift v -m shift -m ctrl
  " </dev/null >/dev/null 2>&1
}

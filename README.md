# clipy

<p align="center">
  <img src="docs/clipy-logo-removebg-preview.png" alt="clipy logo"
    width="200">
</p>

Clipboard history picker for Wayland/Hyprland, now using Tauri instead of
Kitty and fzf. Search history, preview text and images, delete entries, copy
and auto-paste. Code previews are detected and colored with Tree-sitter
(Rust, JavaScript, TypeScript, Python, JSON, Bash, HTML, CSS). Clipboard
history remains in `cliphist`; existing entries are preserved.

## Requirements

- Hyprland on Wayland; `cliphist` and `wl-clipboard` (`wl-copy`).
- `wtype` for optional auto-paste.
- To build: Rust, Node.js/npm, and the [Tauri Linux prerequisites][tauri-linux]
  (WebKitGTK, GTK, etc.).
- Start `wl-paste --watch cliphist store` for text and
  `wl-paste --type image --watch cliphist store` for images in your session
  if you haven't already. clipy reads history; it doesn't record it.

## Install

```sh
git clone https://github.com/githubcuaan/clipy
cd clipy
./install.sh
```

Installs `clipy` to `~/.local/bin`. Override with `PREFIX=/usr ./install.sh`.
An update stops the running clipy instance so the next launch uses the new
binary.
To also copy `examples/hyprland.lua` and add `require("clipy")` to
`~/.config/hypr/hyprland.lua`, use `./install.sh --install-config`, then run
`hyprctl reload`. Or add `bind = SUPER, V, exec, clipy` to a normal
`hyprland.conf` manually.

To uninstall, run `./uninstall.sh` (with the same `PREFIX` if overridden).

## Usage

```sh
clipy            # show/hide the picker
clipy --version  # print version
```

Type to fuzzy-search, use ↑/↓ or Ctrl-P/Ctrl-N to navigate, Enter to copy
and paste, Ctrl-D or × to delete, and Escape to hide. Clicking an entry
also copies it. Opening clipy again refreshes the list.

| Variable | Default | Description |
| --- | --- | --- |
| `CLIPY_AUTOPASTE` | `true` | Set to `false` to only copy. |
| `CLIPY_AUTOPASTE_DELAY` | `0.5` | Seconds before paste (0–30). |
| `CLIPY_PASTE_SHORTCUT` | `auto` | `auto`, `ctrl-v` or `ctrl-shift-v`. |
| `CLIPY_TERMINAL_CLASSES` | empty | Extra terminal classes, comma-separated. |
| `CLIPY_MONITOR_RATIO` | `0.5` | Picker size relative to the monitor. |

In `auto` mode, clipy remembers the focused Hyprland window before opening,
restores focus to it after selection, then uses Ctrl-Shift-V for known
terminals and Ctrl-V elsewhere. If your terminal is not recognized, set
`CLIPY_TERMINAL_CLASSES` to its Hyprland class (for example,
`CLIPY_TERMINAL_CLASSES=MyTerminal,OtherTerminal`). You can force one
shortcut with `CLIPY_PASTE_SHORTCUT`. If the original window is gone or
focus changes before paste, clipy only copies and does not send a shortcut.

## Development

```sh
npm install
npm run dev
npm test
cd src-tauri && cargo test
```

For the manual Chromium image-paste regression, run from the project root:

```sh
dbus-run-session -- env CLIPY_TEST_WITH_APP=true \
  tests/browser-image-paste.sh
```

It temporarily replaces and restores the clipboard; do not change it while
the test runs.

## License

MIT

[tauri-linux]: https://v2.tauri.app/start/prerequisites/#linux

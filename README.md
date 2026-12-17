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
| `CLIPY_AUTOPASTE_DELAY` | `0.5` | Seconds before Ctrl-Shift-V (0–30). |
| `CLIPY_MONITOR_RATIO` | `0.5` | Picker size relative to the monitor. |

The Wayland compositor must return focus to the previous application when
clipy hides for auto-paste to work. If the target application uses Ctrl-V
instead, disable auto-paste and paste manually.

## Development

```sh
npm install
npm run dev
npm test
cd src-tauri && cargo test
```

## License

MIT

[tauri-linux]: https://v2.tauri.app/start/prerequisites/#linux

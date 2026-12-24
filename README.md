# clipy

<p align="center">
  <img src="docs/clipy-logo-removebg-preview.png" alt="clipy logo"
    width="200">
</p>

Clipboard history picker for Wayland/Hyprland, now using Tauri instead of
Kitty and fzf. Search history, preview text and images, delete entries, copy
and auto-paste. Code previews are detected and colored with Tree-sitter
(Rust, JavaScript, TypeScript, Python, JSON, Bash, HTML, CSS, PHP, Java,
Markdown, Go, C, C++, YAML, TOML, Lua, SQL). Clipboard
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
clipy --watch    # record when and from where entries are copied (see below)
```

Type to fuzzy-search, use ↑/↓ or Ctrl-P/Ctrl-N to navigate, and Escape to
hide. Opening clipy again refreshes the list. The footer shows the main keys;
press `?` on an empty search (or F1) for all of them.

Start the search with `img:`, `code:`, `url:` or `text:` to show only that
type of entry, for example `code: fetch`. The type comes from the first ~100
characters that `cliphist list` shows, so code that only starts on a later
line counts as text, and copied Markdown counts as text.

| Key | Action |
| --- | --- |
| Enter (or click) | Copy and paste the selected entry. |
| Shift-Enter | Paste as plain text: HTML entries lose their markup. |
| Alt-Enter | Copy only, without pasting. |
| Alt-1 … Alt-9 | Copy and paste the numbered row. |
| Tab / Shift-Tab | Mark or unmark the entry and move down / up. |
| Ctrl-K | Actions for the entry (see below). |
| Ctrl-S | Pin the entry to the top, or unpin it. |
| Ctrl-D or × | Delete the entry; on a pinned entry, unpin it. With entries marked, Ctrl-D deletes all of them. |
| Ctrl-Z | Undo the last deletion, while its message is on screen. |
| Ctrl-Shift-D | Clean up: delete everything, old entries or duplicates (see below). |

With entries marked, Enter uses all of them in the order they were marked.
Text-only selections are joined one per line and pasted once. When images are
included, entries are pasted one at a time because the clipboard holds one
image at a time. Shift-Enter uses plain text for text entries; Alt-Enter only
copies (with several images, only the first stays on the clipboard). Marks
stay while you change the search and are cleared when the picker opens again.

### Deleting and undo

Ctrl-D deletes the selected entry, or every marked entry at once. A message
at the bottom says what was deleted and offers Ctrl-Z for 8 seconds; after
that the deletion is final. Undo puts the entries back as the newest ones, in
their old order and with their copy time, and pinned entries return to their
old place. Only the last deletion can be undone, and one over 64 MiB is
deleted without undo (the message says so).

Ctrl-Shift-D opens the clean-up menu. Each choice shows how many entries it
would delete, and you confirm before anything is removed:

- **Delete all history.** Asks with Cancel selected.
- **Delete entries older than** 1, 7, 30 or 90 days. It uses the copy time
  recorded by `clipy --watch` (see below), so entries without one are never
  deleted; the menu says how many are skipped.
- **Delete duplicates.** Text that is the same once spaces and line breaks at
  its ends are removed counts as a duplicate; the newest copy stays. cliphist
  itself only removes exact repeats among the last 100 entries. Images are
  not compared.

Pinned entries are never deleted by clean-up. All three can be undone with
Ctrl-Z like any deletion.

Ctrl-K opens a menu with the actions that fit the selected entry. Text
actions copy and paste the result like Enter (Alt-Enter in the menu only
copies):

| Entry | Actions |
| --- | --- |
| URL | Open in the browser (`xdg-open`); remove tracking parameters (`utm_*`, `fbclid`, `gclid`, …) when it has any. |
| JSON | Format, minify. |
| Base64 text | Decode, when it decodes to readable text. |
| Any text | UPPERCASE, lowercase, snake_case, trim whitespace, remove blank lines, base64 encode. |
| Image | Save to your Pictures folder, save and paste the file path, open in the image viewer (`xdg-open`). |

Pinned entries are listed above the history and are stored with their content
in `~/.local/share/clipy/pins.json` (`$XDG_DATA_HOME/clipy/pins.json`), so
they stay after cliphist forgets the original. Pinning content that is
already pinned unpins it instead of adding a duplicate.

clipy remembers the focused Hyprland window before opening, restores focus
to it after selection, then sends the paste shortcut. In `auto` mode that is
Ctrl-Shift-V for known terminals and Ctrl-V elsewhere. If the original window
is gone or focus changes before paste, clipy only copies and does not send a
shortcut.

### Copy time and source app

The preview header shows when the selected entry was copied ("2 min ago",
hover for the exact time) and the window class that had focus at that moment
(`firefox`, `kitty`, …). cliphist keeps neither, so `clipy --watch` records
them: it follows `wl-paste --watch`, finds the entry cliphist just stored and
writes the time and app to `~/.local/share/clipy/meta.json`
(`$XDG_DATA_HOME/clipy/meta.json`). Start it with your session, next to the
`cliphist store` watchers:

```lua
hl.on("hyprland.start", function() hl.exec_cmd("clipy --watch") end)
```

or `exec-once = clipy --watch` in `hyprland.conf`. `./install.sh
--install-config` adds the Lua version through `examples/hyprland.lua`.
Entries copied while the watcher was not running show nothing. The app is the
focused window, which is usually, not always, where the text came from;
copies made from the picker itself have no app. Records of entries that
cliphist has dropped are removed as new ones arrive.

### OCR

With OCR on, clipy reads the text in clipboard images with `tesseract`, so
typing a few words from a screenshot finds it (`img: words` searches only
images). It is off by default; turn it on with `CLIPY_OCR=true` or in the
config file:

```toml
[ocr]
enabled = true
languages = "eng+vie"   # tesseract language codes
```

Install `tesseract` and the language data you need (on Arch:
`tesseract tesseract-data-eng tesseract-data-vie`). Images are read in the
background, newest first, and the text is cached in `~/.cache/clipy/ocr.json`,
so each image is read once. Search matches whole words in the image text and
lists those matches after entries whose label matches. If tesseract or a
language is missing, the banner under the search bar says so.

## Configuration

clipy reads `~/.config/clipy/config.toml` (`$XDG_CONFIG_HOME/clipy/config.toml`,
or the path in `CLIPY_CONFIG`). Every key is optional. The file is reread each
time the picker opens, so changes apply without restarting clipy. Problems in
the file are shown in a banner under the search bar; clipy uses the defaults
for anything it cannot read. See [`examples/config.toml`](examples/config.toml)
for a commented copy.

| Key | Default | Environment override | Description |
| --- | --- | --- | --- |
| `paste.autopaste` | `true` | `CLIPY_AUTOPASTE` | `false` only copies. |
| `paste.delay` | `0.5` | `CLIPY_AUTOPASTE_DELAY` | Seconds before paste (0–30). |
| `paste.shortcut` | `"auto"` | `CLIPY_PASTE_SHORTCUT` | `"auto"`, `"ctrl-v"` or `"ctrl-shift-v"`. |
| `paste.terminal_classes` | `[]` | `CLIPY_TERMINAL_CLASSES` | Extra terminal classes (comma-separated in the variable). |
| `window.monitor_ratio` | `0.5` | `CLIPY_MONITOR_RATIO` | Picker size relative to the monitor. |
| `theme.scheme_file` | `$XDG_STATE_HOME/caelestia/scheme.json` | `CLIPY_SCHEME_FILE` | Caelestia scheme for the app colours. |
| `ocr.enabled` | `false` | `CLIPY_OCR` | Read text in images with tesseract for search. |
| `ocr.languages` | `"eng"` | `CLIPY_OCR_LANGUAGES` | Tesseract language codes joined with `+`. |

An environment variable, when set, wins over the file. If your terminal is not
recognized, add its Hyprland class (from `hyprctl activewindow`) to
`paste.terminal_classes`.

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

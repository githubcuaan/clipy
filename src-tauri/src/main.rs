#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
mod cleanup;
mod cliphist;
mod config;
mod highlight;
mod meta;
mod ocr;
mod paste;
mod pins;
mod plain;
mod preview;
mod process;
mod theme;
mod trash;

use actions::Action;
use cliphist::{Entry, Kind};
use config::Config;
use meta::Meta;
use ocr::Ocr;
use paste::PasteTarget;
use pins::{PinEntry, Pins};
use preview::Preview;
use trash::{Cliphist, Undo};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    env, fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use tauri::{AppHandle, Emitter, LogicalSize, Manager, Size, State, WebviewWindow};

struct AppState {
    /// The window to paste into, captured each time the picker opens.
    target: Mutex<Option<PasteTarget>>,
    /// Reloaded each time the picker opens, so edits apply without a restart.
    config: Mutex<config::Loaded>,
    /// None when there is no data directory to keep pins in.
    pins: Option<Pins>,
    /// None when there is no cache directory; only used when OCR is on.
    ocr: Option<Arc<Ocr>>,
    /// None when there is no data directory; written by `clipy --watch`.
    meta: Option<Meta>,
    /// The last deletion, until the next one or until it is discarded.
    undo: Undo,
}

impl AppState {
    fn config(&self) -> Result<Config, String> {
        Ok(self.lock_config()?.config.clone())
    }

    fn lock_config(&self) -> Result<std::sync::MutexGuard<'_, config::Loaded>, String> {
        self.config.lock().map_err(|error| error.to_string())
    }

    fn pins(&self) -> Result<&Pins, String> {
        self.pins
            .as_ref()
            .ok_or_else(|| "pins need $XDG_DATA_HOME or $HOME".to_owned())
    }

    fn target(&self) -> Result<Option<PasteTarget>, String> {
        Ok(self
            .target
            .lock()
            .map_err(|error| error.to_string())?
            .clone())
    }
}

/// A list row: a cliphist history line or a pin id. Commands take both as
/// optional arguments, so history rows keep sending just `line`.
enum Source {
    History(String),
    Pin(String),
}

impl Source {
    fn from_args(line: Option<String>, pin: Option<String>) -> Result<Self, String> {
        match (line, pin) {
            (_, Some(id)) => Ok(Source::Pin(id)),
            (Some(line), None) => Ok(Source::History(line)),
            (None, None) => Err("no entry given".to_owned()),
        }
    }

    fn bytes(&self, pins: Option<&Pins>) -> Result<Vec<u8>, String> {
        match self {
            Source::History(line) => cliphist::decode(line),
            Source::Pin(id) => pins.ok_or("pins are unavailable")?.get(id)?.bytes(),
        }
    }
}

/// What Enter does: Enter pastes, Shift-Enter pastes without HTML markup,
/// Alt-Enter only copies.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum ChooseMode {
    #[default]
    Paste,
    Plain,
    Copy,
}

/// One entry of a multi-selection, as the frontend sends it.
#[derive(Deserialize)]
struct SourceArgs {
    line: Option<String>,
    pin: Option<String>,
}

const TEXT_MIME: &str = "text/plain;charset=utf-8";

/// Join several text entries, one per line, in the order they were marked.
/// Images and other binary data cannot be joined into text, so they are refused.
fn combined_text(parts: Vec<Vec<u8>>, mode: ChooseMode) -> Result<Vec<u8>, String> {
    let mut texts = Vec::with_capacity(parts.len());
    for bytes in parts {
        if preview::image_type(&bytes).is_some() {
            return Err("Images can't be combined; unmark them or choose them alone.".into());
        }
        let text = String::from_utf8(bytes)
            .map_err(|_| "Binary entries can't be combined; unmark them.".to_owned())?;
        let text = match mode {
            ChooseMode::Plain => plain::plain_text(&text).into_owned(),
            ChooseMode::Paste | ChooseMode::Copy => text,
        };
        // One trailing line break per entry; the join adds its own.
        let trimmed = text.strip_suffix('\n').unwrap_or(&text);
        texts.push(trimmed.strip_suffix('\r').unwrap_or(trimmed).to_owned());
    }
    Ok(texts.join("\n").into_bytes())
}

/// The bytes and MIME type to put on the clipboard for an entry.
fn clipboard_content(bytes: Vec<u8>, mode: ChooseMode) -> (Vec<u8>, &'static str) {
    if let Some(mime) = preview::image_type(&bytes) {
        return (bytes, mime);
    }
    let bytes = match mode {
        ChooseMode::Plain => plain::plain_text(&String::from_utf8_lossy(&bytes))
            .into_owned()
            .into_bytes(),
        ChooseMode::Paste | ChooseMode::Copy => bytes,
    };
    (bytes, TEXT_MIME)
}

/// Clipboard payloads for a multi-selection, in marking order. A text-only
/// selection stays one joined payload; as soon as an image is included, each
/// entry becomes its own payload because the clipboard holds one image at a
/// time. Text entries keep their exact bytes unless plain mode was requested.
fn clipboard_items(
    parts: Vec<Vec<u8>>,
    mode: ChooseMode,
) -> Result<Vec<(Vec<u8>, &'static str)>, String> {
    if parts
        .iter()
        .all(|bytes| preview::image_type(bytes).is_none())
    {
        return Ok(vec![(combined_text(parts, mode)?, TEXT_MIME)]);
    }
    parts
        .into_iter()
        .map(|bytes| {
            if preview::image_type(&bytes).is_some() {
                return Ok(clipboard_content(bytes, mode));
            }
            let text = String::from_utf8(bytes)
                .map_err(|_| "Binary entries can't be combined; unmark them.".to_owned())?;
            let text = match mode {
                ChooseMode::Plain => plain::plain_text(&text).into_owned(),
                ChooseMode::Paste | ChooseMode::Copy => text,
            };
            Ok((text.into_bytes(), TEXT_MIME))
        })
        .collect()
}

#[derive(Serialize)]
struct PasteInfo {
    class: Option<String>,
    autopaste: bool,
    keys: Vec<&'static str>,
}

/// The history, each entry with its copy time and app when they are known.
fn stamped_entries(state: &AppState) -> Result<Vec<Entry>, String> {
    let mut entries = cliphist::list()?;
    if let Some(meta) = &state.meta {
        let records = meta.read();
        for entry in &mut entries {
            if let Some(stamp) = cliphist::entry_id(&entry.line).and_then(|id| records.get(&id)) {
                entry.copied_at = Some(stamp.at);
                entry.app = stamp.app.clone();
            }
        }
    }
    Ok(entries)
}

#[tauri::command]
fn list_entries(app: AppHandle, state: State<'_, AppState>) -> Result<Vec<Entry>, String> {
    let mut entries = stamped_entries(&state)?;
    let config = state.config()?;
    if let (true, Some(ocr)) = (config.ocr, state.ocr.as_ref()) {
        let images: Vec<String> = entries
            .iter()
            .filter(|entry| entry.kind == Kind::Image)
            .map(|entry| entry.line.clone())
            .collect();
        for entry in entries.iter_mut().filter(|entry| entry.kind == Kind::Image) {
            entry.ocr = ocr.text(&entry.line).filter(|text| !text.is_empty());
        }
        // The list returns now; texts still missing arrive as "ocr-updated".
        ocr.update(
            images,
            config.ocr_languages,
            cliphist::decode,
            move |event| {
                let _ = app.emit("ocr-updated", event);
            },
        );
    }
    Ok(entries)
}

#[tauri::command]
async fn preview_entry(
    line: Option<String>,
    pin: Option<String>,
    state: State<'_, AppState>,
) -> Result<Preview, String> {
    let source = Source::from_args(line, pin)?;
    let pins = state.pins.clone();
    // Decoding spawns cliphist and highlighting is CPU work; keep both off the UI thread.
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = source.bytes(pins.as_ref())?;
        Ok(preview::preview_bytes(&bytes))
    })
    .await
    .map_err(|error| error.to_string())?
}

/// What a deletion did, for the toast.
#[derive(Serialize)]
struct DeleteOutcome {
    count: usize,
    /// Whether Ctrl-Z can bring the entries back.
    undoable: bool,
}

/// Delete history lines and pins, keeping what undo needs.
fn delete_sources(
    state: &AppState,
    lines: Vec<String>,
    pin_ids: Vec<String>,
) -> Result<DeleteOutcome, String> {
    let (count, removed) = trash::remove(
        &Cliphist,
        &lines,
        &pin_ids,
        state.pins.as_ref(),
        state.meta.as_ref(),
    )?;
    let undoable = removed.is_some();
    state.undo.set(removed);
    Ok(DeleteOutcome { count, undoable })
}

/// Delete history entries, and unpin pins (their history entries, if any,
/// stay). Reading and deleting many entries takes a moment, so this runs off
/// the UI thread.
#[tauri::command]
async fn delete_entries(
    entries: Vec<SourceArgs>,
    app: AppHandle,
) -> Result<DeleteOutcome, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (mut lines, mut pin_ids) = (Vec::new(), Vec::new());
        for entry in entries {
            match Source::from_args(entry.line, entry.pin)? {
                Source::History(line) => lines.push(line),
                Source::Pin(id) => pin_ids.push(id),
            }
        }
        delete_sources(&app.state::<AppState>(), lines, pin_ids)
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Ctrl-Z: bring back the last deletion. Returns how many entries came back.
#[tauri::command]
async fn undo_delete(app: AppHandle) -> Result<usize, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let removed = state.undo.take().ok_or("Nothing to undo.")?;
        trash::restore(&Cliphist, removed, state.pins.as_ref(), state.meta.as_ref())
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Forget the last deletion once the toast offering to undo it is gone.
#[tauri::command]
fn discard_undo(state: State<'_, AppState>) {
    state.undo.set(None);
}

#[derive(Serialize)]
struct OlderCount {
    days: u64,
    count: usize,
}

/// What each clean-up choice would delete, for the clean-up menu.
#[derive(Serialize)]
struct CleanupPlan {
    all: usize,
    duplicates: usize,
    older: Vec<OlderCount>,
    /// Entries with no copy time, which "older than" leaves alone.
    undated: usize,
}

#[tauri::command]
async fn cleanup_plan(app: AppHandle) -> Result<CleanupPlan, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let entries = stamped_entries(&app.state::<AppState>())?;
        let now = meta::now();
        Ok(CleanupPlan {
            all: entries.len(),
            duplicates: cleanup::duplicates(&entries, &cliphist::decode).len(),
            older: cleanup::OLDER_DAYS
                .iter()
                .map(|&days| OlderCount {
                    days,
                    count: cleanup::older_than(&entries, now, days).len(),
                })
                .collect(),
            undated: cleanup::undated(&entries),
        })
    })
    .await
    .map_err(|error| error.to_string())?
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
enum CleanupKind {
    All,
    Older,
    Duplicates,
}

/// Delete what a clean-up choice selects. The choice is worked out again here,
/// so entries copied since the menu was opened are judged like the others.
#[tauri::command]
async fn cleanup_run(
    kind: CleanupKind,
    days: Option<u64>,
    app: AppHandle,
) -> Result<DeleteOutcome, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let entries = stamped_entries(&state)?;
        let lines = match kind {
            CleanupKind::All => entries.iter().map(|entry| entry.line.clone()).collect(),
            CleanupKind::Older => {
                let days = days
                    .filter(|days| cleanup::OLDER_DAYS.contains(days))
                    .ok_or("choose how many days")?;
                cleanup::older_than(&entries, meta::now(), days)
            }
            CleanupKind::Duplicates => cleanup::duplicates(&entries, &cliphist::decode),
        };
        if lines.is_empty() {
            return Err("Nothing to delete.".to_owned());
        }
        delete_sources(&state, lines, Vec::new())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
fn list_pins(state: State<'_, AppState>) -> Result<Vec<PinEntry>, String> {
    state.pins()?.list()
}

/// Pin a history entry, or unpin it if its content is already pinned.
/// Returns whether the content is pinned afterwards.
#[tauri::command]
fn toggle_pin(
    line: Option<String>,
    pin: Option<String>,
    state: State<'_, AppState>,
) -> Result<bool, String> {
    let pins = state.pins()?;
    match Source::from_args(line, pin)? {
        Source::History(line) => pins.toggle(&cliphist::decode(&line)?),
        Source::Pin(id) => pins.remove(&id).map(|()| false),
    }
}

#[tauri::command]
fn choose_entry(
    line: Option<String>,
    pin: Option<String>,
    mode: Option<ChooseMode>,
    window: WebviewWindow,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let mode = mode.unwrap_or_default();
    let bytes = Source::from_args(line, pin)?.bytes(state.pins.as_ref())?;
    let (bytes, mime) = clipboard_content(bytes, mode);
    deliver(&bytes, mime, mode, &window, &state)
}

/// Copy and paste the marked entries. Text-only selections are joined line by
/// line; selections containing images are pasted one entry at a time.
#[tauri::command]
fn choose_entries(
    entries: Vec<SourceArgs>,
    mode: Option<ChooseMode>,
    window: WebviewWindow,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let mode = mode.unwrap_or_default();
    let parts = entries
        .into_iter()
        .map(|entry| Source::from_args(entry.line, entry.pin)?.bytes(state.pins.as_ref()))
        .collect::<Result<Vec<_>, _>>()?;
    deliver_many(clipboard_items(parts, mode)?, mode, &window, &state)
}

#[derive(Serialize)]
struct ActionItem {
    id: Action,
    title: &'static str,
}

/// The Ctrl-K menu for an entry: only actions that apply to its content.
#[tauri::command]
async fn entry_actions(
    line: Option<String>,
    pin: Option<String>,
    state: State<'_, AppState>,
) -> Result<Vec<ActionItem>, String> {
    let source = Source::from_args(line, pin)?;
    let pins = state.pins.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = source.bytes(pins.as_ref())?;
        Ok(actions::available(&bytes)
            .into_iter()
            .map(|id| ActionItem {
                id,
                title: id.title(),
            })
            .collect())
    })
    .await
    .map_err(|error| error.to_string())?
}

/// What happened after an action. `Saved` keeps the picker open to show it.
#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum ActionOutcome {
    Done,
    Saved { path: String },
}

fn pictures_dir() -> Result<PathBuf, String> {
    let from_xdg = process::run("xdg-user-dir", &["PICTURES"], None)
        .ok()
        .map(|out| PathBuf::from(String::from_utf8_lossy(&out).trim()))
        .filter(|path| path.is_absolute());
    from_xdg
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join("Pictures")))
        .ok_or_else(|| "no Pictures directory: set $HOME".to_owned())
}

fn cache_dir() -> Result<PathBuf, String> {
    env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".cache")))
        .map(|base| base.join("clipy"))
        .ok_or_else(|| "no cache directory: set $HOME".to_owned())
}

/// Write an image as `clipy-<date>.<ext>` in `dir`, never over an existing file.
fn save_image(bytes: &[u8], dir: &Path) -> Result<PathBuf, String> {
    let mime = preview::image_type(bytes).ok_or("not an image")?;
    let extension = mime.trim_start_matches("image/");
    let stamp = process::run("date", &["+%Y%m%d-%H%M%S"], None)
        .map(|out| String::from_utf8_lossy(&out).trim().to_owned())
        .unwrap_or_else(|_| "image".to_owned());
    fs::create_dir_all(dir).map_err(|error| format!("{}: {error}", dir.display()))?;
    let mut path = dir.join(format!("clipy-{stamp}.{extension}"));
    for n in 2.. {
        if !path.exists() {
            break;
        }
        path = dir.join(format!("clipy-{stamp}-{n}.{extension}"));
    }
    fs::write(&path, bytes).map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(path)
}

/// Run a Ctrl-K action. Text actions copy and paste their result like Enter
/// (`mode` copy only copies); open actions hand off to `xdg-open`.
#[tauri::command]
fn run_action(
    line: Option<String>,
    pin: Option<String>,
    action: Action,
    mode: Option<ChooseMode>,
    window: WebviewWindow,
    state: State<'_, AppState>,
) -> Result<ActionOutcome, String> {
    let mode = match mode.unwrap_or_default() {
        ChooseMode::Copy => ChooseMode::Copy,
        ChooseMode::Paste | ChooseMode::Plain => ChooseMode::Paste,
    };
    let bytes = Source::from_args(line, pin)?.bytes(state.pins.as_ref())?;
    match action {
        Action::SaveImage => {
            let path = save_image(&bytes, &pictures_dir()?)?;
            Ok(ActionOutcome::Saved {
                path: path.display().to_string(),
            })
        }
        Action::CopyImagePath => {
            let path = save_image(&bytes, &pictures_dir()?)?;
            let text = path.display().to_string();
            deliver(
                text.as_bytes(),
                "text/plain;charset=utf-8",
                mode,
                &window,
                &state,
            )?;
            Ok(ActionOutcome::Done)
        }
        Action::OpenImage => {
            let path = save_image(&bytes, &cache_dir()?)?;
            process::spawn_detached("xdg-open", &[&path.display().to_string()])?;
            window.hide().map_err(|error| error.to_string())?;
            Ok(ActionOutcome::Done)
        }
        Action::OpenUrl => {
            let text = String::from_utf8_lossy(&bytes);
            let url = actions::url_of(&text).ok_or("this entry is not a URL")?;
            process::spawn_detached("xdg-open", &[url])?;
            window.hide().map_err(|error| error.to_string())?;
            Ok(ActionOutcome::Done)
        }
        _ => {
            let text = std::str::from_utf8(&bytes).map_err(|_| "this entry is not text")?;
            let result = actions::transform(action, text)?;
            deliver(
                result.as_bytes(),
                "text/plain;charset=utf-8",
                mode,
                &window,
                &state,
            )?;
            Ok(ActionOutcome::Done)
        }
    }
}

/// Put `bytes` on the clipboard, hide the picker and paste into the target.
fn deliver(
    bytes: &[u8],
    mime: &str,
    mode: ChooseMode,
    window: &WebviewWindow,
    state: &AppState,
) -> Result<(), String> {
    cliphist::copy_to_clipboard(bytes, mime)?;
    window.hide().map_err(|error| error.to_string())?;
    if let Some(target) = state.target()? {
        paste::paste_into(target, state.config()?, mode != ChooseMode::Copy);
    }
    Ok(())
}

/// Put the first payload on the clipboard, then paste the payloads one at a
/// time. The clipboard holds one image at a time, so multi-image selections
/// need one paste shortcut per image.
fn deliver_many(
    items: Vec<(Vec<u8>, &'static str)>,
    mode: ChooseMode,
    window: &WebviewWindow,
    state: &AppState,
) -> Result<(), String> {
    if items.is_empty() {
        return Ok(());
    }
    if items.len() == 1 {
        let (bytes, mime) = items.into_iter().next().unwrap();
        return deliver(&bytes, mime, mode, window, state);
    }
    let (first, mime) = &items[0];
    cliphist::copy_to_clipboard(first, mime)?;
    window.hide().map_err(|error| error.to_string())?;
    if let Some(target) = state.target()? {
        paste::paste_items_into(target, state.config()?, items, mode != ChooseMode::Copy);
    }
    Ok(())
}

#[tauri::command]
fn paste_info(state: State<'_, AppState>) -> Result<PasteInfo, String> {
    let target = state.target()?;
    let config = state.config()?;
    Ok(PasteInfo {
        keys: target
            .as_ref()
            .map(|target| paste::paste_keys(&target.class, &config))
            .unwrap_or_default(),
        class: target.map(|target| target.class),
        autopaste: config.autopaste,
    })
}

#[tauri::command]
fn scheme_colors(state: State<'_, AppState>) -> Result<HashMap<String, String>, String> {
    Ok(theme::scheme_colors(state.config()?.scheme_file.as_deref()))
}

/// Problems found in config.toml, for the picker to show.
#[tauri::command]
fn config_errors(state: State<'_, AppState>) -> Result<Vec<String>, String> {
    let loaded = state.lock_config()?;
    let mut errors = loaded.errors.clone();
    if loaded.config.ocr {
        errors.extend(state.ocr.as_ref().and_then(|ocr| ocr.error()));
    }
    Ok(errors)
}

#[tauri::command]
fn hide_window(window: WebviewWindow) -> Result<(), String> {
    window.hide().map_err(|error| error.to_string())
}

fn fit_to_monitor(window: &WebviewWindow, ratio: f64) -> tauri::Result<()> {
    if let Some(monitor) = window.current_monitor()? {
        let size = monitor.size().to_logical::<f64>(monitor.scale_factor());
        window.set_size(Size::Logical(LogicalSize::new(
            (size.width * ratio).max(480.0),
            (size.height * ratio).max(320.0),
        )))?;
        window.center()?;
    }
    Ok(())
}

fn main() {
    if env::args().any(|arg| arg == "--version" || arg == "-v") {
        println!("clipy {}", env!("CARGO_PKG_VERSION"));
        return;
    }

    if env::args().any(|arg| arg == "--watch") {
        let result = Meta::default_location()
            .ok_or_else(|| "--watch needs $XDG_DATA_HOME or $HOME".to_owned())
            .and_then(|meta| meta::watch(&meta));
        if let Err(error) = result {
            eprintln!("clipy --watch: {error}");
            std::process::exit(1);
        }
        return;
    }

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            let Some(window) = app.get_webview_window("main") else {
                return;
            };
            if window.is_visible().unwrap_or(false) {
                let _ = window.hide();
                return;
            }
            // Read the focused window before showing ours takes focus.
            let target = paste::active_target();
            let state = app.state::<AppState>();
            if let Ok(mut slot) = state.target.lock() {
                *slot = target;
            }
            let loaded = config::load();
            let _ = fit_to_monitor(&window, loaded.config.monitor_ratio);
            if let Ok(mut slot) = state.config.lock() {
                *slot = loaded;
            }
            let _ = window.show();
            let _ = window.set_focus();
            let _ = window.emit("clipy-opened", ());
        }))
        .setup(|app| {
            let loaded = config::load();
            let ratio = loaded.config.monitor_ratio;
            app.manage(AppState {
                target: Mutex::new(paste::active_target()),
                config: Mutex::new(loaded),
                pins: Pins::default_location(),
                ocr: cache_dir()
                    .ok()
                    .map(|dir| Arc::new(Ocr::new("tesseract", dir.join("ocr.json")))),
                meta: Meta::default_location(),
                undo: Undo::default(),
            });
            if let Some(window) = app.get_webview_window("main") {
                fit_to_monitor(&window, ratio)?;
                window.show()?;
                window.set_focus()?;
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_entries,
            preview_entry,
            delete_entries,
            undo_delete,
            discard_undo,
            cleanup_plan,
            cleanup_run,
            list_pins,
            toggle_pin,
            choose_entry,
            choose_entries,
            entry_actions,
            run_action,
            paste_info,
            scheme_colors,
            config_errors,
            hide_window
        ])
        .run(tauri::generate_context!())
        .expect("failed to run clipy");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_mode_strips_html_but_keeps_images_and_other_modes_intact() {
        let html = b"<p>Hello <b>you</b></p>".to_vec();
        assert_eq!(
            clipboard_content(html.clone(), ChooseMode::Plain),
            (b"Hello you".to_vec(), "text/plain;charset=utf-8")
        );
        assert_eq!(clipboard_content(html.clone(), ChooseMode::Paste).0, html);
        assert_eq!(clipboard_content(html.clone(), ChooseMode::Copy).0, html);

        let png = b"\x89PNG\r\n\x1a\nrest".to_vec();
        assert_eq!(
            clipboard_content(png.clone(), ChooseMode::Plain),
            (png, "image/png")
        );
    }

    #[test]
    fn marked_entries_join_line_by_line_in_order() {
        let parts = vec![b"one\n".to_vec(), b"two\r\n".to_vec(), b"three".to_vec()];
        assert_eq!(
            combined_text(parts, ChooseMode::Paste).unwrap(),
            b"one\ntwo\nthree"
        );
        // Only one trailing line break is dropped; deliberate blank lines stay.
        let parts = vec![b"a\n\n".to_vec(), b"b".to_vec()];
        assert_eq!(combined_text(parts, ChooseMode::Copy).unwrap(), b"a\n\nb");
    }

    #[test]
    fn plain_mode_applies_to_each_marked_entry() {
        let parts = vec![b"<p>Hi <b>there</b></p>".to_vec(), b"plain".to_vec()];
        assert_eq!(
            combined_text(parts, ChooseMode::Plain).unwrap(),
            b"Hi there\nplain"
        );
    }

    #[test]
    fn text_only_clipboard_items_stay_joined() {
        let items = clipboard_items(
            vec![b"<p>Hi <b>there</b></p>".to_vec(), b"plain".to_vec()],
            ChooseMode::Plain,
        )
        .unwrap();
        assert_eq!(items, vec![(b"Hi there\nplain".to_vec(), TEXT_MIME)]);
    }

    #[test]
    fn marked_images_become_one_clipboard_item_each_in_order() {
        let png = b"\x89PNG\r\n\x1a\nrest".to_vec();
        let jpeg = b"\xff\xd8\xffrest".to_vec();
        let items = clipboard_items(
            vec![png.clone(), b"caption".to_vec(), jpeg.clone()],
            ChooseMode::Paste,
        )
        .unwrap();
        assert_eq!(
            items,
            vec![
                (png, "image/png"),
                (b"caption".to_vec(), TEXT_MIME),
                (jpeg, "image/jpeg"),
            ]
        );
    }

    #[test]
    fn plain_mode_applies_to_text_beside_marked_images() {
        let png = b"\x89PNG\r\n\x1a\nrest".to_vec();
        let items = clipboard_items(
            vec![png.clone(), b"<p>Hi <b>there</b></p>".to_vec()],
            ChooseMode::Plain,
        )
        .unwrap();
        assert_eq!(
            items,
            vec![(png, "image/png"), (b"Hi there".to_vec(), TEXT_MIME)]
        );
    }

    #[test]
    fn binary_data_still_cannot_be_pasted_with_marked_images() {
        let png = b"\x89PNG\r\n\x1a\nrest".to_vec();
        let binary = vec![0xff, 0xfe, 0x00];
        let error = clipboard_items(vec![png, binary], ChooseMode::Paste).unwrap_err();
        assert!(error.contains("Binary"), "{error}");
    }

    #[test]
    fn combined_text_rejects_images_and_binary_data() {
        let image = b"\x89PNG\r\n\x1a\nrest".to_vec();
        let error = combined_text(vec![b"a".to_vec(), image], ChooseMode::Paste).unwrap_err();
        assert!(error.contains("Images"), "{error}");
        let binary = vec![0xff, 0xfe, 0x00];
        let error = combined_text(vec![binary], ChooseMode::Paste).unwrap_err();
        assert!(error.contains("Binary"), "{error}");
    }

    #[test]
    fn saved_images_never_replace_an_existing_file() {
        let dir = env::temp_dir().join(format!("clipy-save-{}", std::process::id()));
        let png = b"\x89PNG\r\n\x1a\nrest";
        let first = save_image(png, &dir).unwrap();
        let second = save_image(png, &dir).unwrap();
        assert_ne!(first, second);
        assert_eq!(first.extension().unwrap(), "png");
        assert!(first
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("clipy-"));
        assert_eq!(fs::read(&second).unwrap(), png);
        assert!(save_image(b"text", &dir).is_err());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn modes_arrive_as_lowercase_names() {
        let mode: ChooseMode = serde_json::from_str("\"plain\"").unwrap();
        assert_eq!(mode, ChooseMode::Plain);
        assert!(serde_json::from_str::<ChooseMode>("\"bold\"").is_err());
    }
}

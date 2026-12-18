#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod cliphist;
mod config;
mod highlight;
mod paste;
mod pins;
mod plain;
mod preview;
mod process;
mod theme;

use cliphist::Entry;
use config::Config;
use paste::PasteTarget;
use pins::{PinEntry, Pins};
use preview::Preview;
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, env, sync::Mutex};
use tauri::{Emitter, LogicalSize, Manager, Size, State, WebviewWindow};

struct AppState {
    /// The window to paste into, captured each time the picker opens.
    target: Mutex<Option<PasteTarget>>,
    /// Reloaded each time the picker opens, so edits apply without a restart.
    config: Mutex<config::Loaded>,
    /// None when there is no data directory to keep pins in.
    pins: Option<Pins>,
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
    (bytes, "text/plain;charset=utf-8")
}

#[derive(Serialize)]
struct PasteInfo {
    class: Option<String>,
    autopaste: bool,
    keys: Vec<&'static str>,
}

#[tauri::command]
fn list_entries() -> Result<Vec<Entry>, String> {
    cliphist::list()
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

#[tauri::command]
/// Delete a history entry, or unpin a pin (its history entry, if any, stays).
fn delete_entry(
    line: Option<String>,
    pin: Option<String>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    match Source::from_args(line, pin)? {
        Source::History(line) => cliphist::delete(&line),
        Source::Pin(id) => state.pins()?.remove(&id),
    }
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
    cliphist::copy_to_clipboard(&bytes, mime)?;
    window.hide().map_err(|error| error.to_string())?;
    if let Some(target) = state.target()? {
        paste::paste_into(target, state.config()?, mode != ChooseMode::Copy);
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
    Ok(state.lock_config()?.errors.clone())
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
            delete_entry,
            list_pins,
            toggle_pin,
            choose_entry,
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
    fn modes_arrive_as_lowercase_names() {
        let mode: ChooseMode = serde_json::from_str("\"plain\"").unwrap();
        assert_eq!(mode, ChooseMode::Plain);
        assert!(serde_json::from_str::<ChooseMode>("\"bold\"").is_err());
    }
}

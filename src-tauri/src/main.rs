#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod cliphist;
mod highlight;
mod paste;
mod preview;
mod process;
mod theme;

use cliphist::Entry;
use paste::PasteTarget;
use preview::Preview;
use serde::Serialize;
use std::{collections::HashMap, env, sync::Mutex};
use tauri::{Emitter, LogicalSize, Manager, Size, State, WebviewWindow};

struct PickerState(Mutex<Option<PasteTarget>>);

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
async fn preview_entry(line: String) -> Result<Preview, String> {
    // Decoding spawns cliphist and highlighting is CPU work; keep both off the UI thread.
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = cliphist::decode(&line)?;
        Ok(preview::preview_bytes(&bytes))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
fn delete_entry(line: String) -> Result<(), String> {
    cliphist::delete(&line)
}

#[tauri::command]
fn choose_entry(
    line: String,
    window: WebviewWindow,
    state: State<'_, PickerState>,
) -> Result<(), String> {
    let bytes = cliphist::decode(&line)?;
    let mime = preview::image_type(&bytes).unwrap_or("text/plain;charset=utf-8");
    cliphist::copy_to_clipboard(&bytes, mime)?;
    window.hide().map_err(|error| error.to_string())?;
    if let Some(target) = state.0.lock().map_err(|error| error.to_string())?.clone() {
        paste::paste_into(target);
    }
    Ok(())
}

#[tauri::command]
fn paste_info(state: State<'_, PickerState>) -> Result<PasteInfo, String> {
    let target = state.0.lock().map_err(|error| error.to_string())?.clone();
    let terminals = env::var("CLIPY_TERMINAL_CLASSES").unwrap_or_default();
    let shortcut = env::var("CLIPY_PASTE_SHORTCUT").unwrap_or_else(|_| "auto".into());
    Ok(PasteInfo {
        keys: target
            .as_ref()
            .map(|target| paste::paste_keys(&target.class, &terminals, &shortcut))
            .unwrap_or_default(),
        class: target.map(|target| target.class),
        autopaste: paste::autopaste_enabled(),
    })
}

#[tauri::command]
fn scheme_colors() -> HashMap<String, String> {
    theme::scheme_colors()
}

#[tauri::command]
fn hide_window(window: WebviewWindow) -> Result<(), String> {
    window.hide().map_err(|error| error.to_string())
}

fn main() {
    if env::args().any(|arg| arg == "--version" || arg == "-v") {
        println!("clipy {}", env!("CARGO_PKG_VERSION"));
        return;
    }

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(window) = app.get_webview_window("main") {
                if window.is_visible().unwrap_or(false) {
                    let _ = window.hide();
                } else {
                    // Read the focused window before showing ours takes focus.
                    let target = paste::active_target();
                    if let Ok(mut state) = app.state::<PickerState>().0.lock() {
                        *state = target;
                    }
                    let _ = window.show();
                    let _ = window.set_focus();
                    let _ = window.emit("clipy-opened", ());
                }
            }
        }))
        .setup(|app| {
            app.manage(PickerState(Mutex::new(paste::active_target())));
            let ratio = env::var("CLIPY_MONITOR_RATIO")
                .ok()
                .and_then(|value| value.parse::<f64>().ok())
                .filter(|value| value.is_finite() && *value > 0.0 && *value <= 1.0)
                .unwrap_or(0.5);
            if let Some(window) = app.get_webview_window("main") {
                if let Some(monitor) = window.current_monitor()? {
                    let size = monitor.size().to_logical::<f64>(monitor.scale_factor());
                    window.set_size(Size::Logical(LogicalSize::new(
                        (size.width * ratio).max(480.0),
                        (size.height * ratio).max(320.0),
                    )))?;
                    window.center()?;
                }
                window.show()?;
                window.set_focus()?;
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_entries,
            preview_entry,
            delete_entry,
            choose_entry,
            paste_info,
            scheme_colors,
            hide_window
        ])
        .run(tauri::generate_context!())
        .expect("failed to run clipy");
}

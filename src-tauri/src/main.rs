#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod highlight;

use base64::{engine::general_purpose::STANDARD, Engine as _};
use highlight::Token;
use serde::Serialize;
use std::{
    collections::HashMap,
    env,
    path::PathBuf,
    io::Write,
    process::{Command, Stdio},
    sync::Mutex,
    thread,
    time::Duration,
};
use tauri::{Emitter, LogicalSize, Manager, Size, State, WebviewWindow};

#[derive(Clone, Debug, PartialEq, Eq)]
struct PasteTarget {
    address: String,
    class: String,
    pid: u32,
}

struct PickerState(Mutex<Option<PasteTarget>>);

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    line: String,
    label: String,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum Preview {
    Text {
        content: String,
        chars: usize,
        lines: usize,
    },
    Image {
        src: String,
    },
    Code {
        language: &'static str,
        tokens: Vec<Token>,
        chars: usize,
        lines: usize,
    },
}

#[derive(Serialize)]
struct PasteInfo {
    class: Option<String>,
    autopaste: bool,
    keys: Vec<&'static str>,
}

fn run(program: &str, args: &[&str], input: Option<&[u8]>) -> Result<Vec<u8>, String> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("{program}: {error}"))?;
    if let Some(bytes) = input {
        child
            .stdin
            .take()
            .ok_or("stdin unavailable")?
            .write_all(bytes)
            .map_err(|error| format!("{program}: {error}"))?;
    }
    let output = child
        .wait_with_output()
        .map_err(|error| error.to_string())?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(format!(
            "{program}: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

fn decode(line: &str) -> Result<Vec<u8>, String> {
    run("cliphist", &["decode"], Some(line.as_bytes()))
}

fn copy_to_clipboard(bytes: &[u8], mime: &str) -> Result<(), String> {
    // wl-copy forks to serve requests. Its daemon can keep inherited pipes
    // open, so wait_with_output() would block until the clipboard changes.
    let mut child = Command::new("wl-copy")
        .args(["--type", mime])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("wl-copy: {error}"))?;
    child
        .stdin
        .take()
        .ok_or("wl-copy: stdin unavailable")?
        .write_all(bytes)
        .map_err(|error| format!("wl-copy: {error}"))?;
    let status = child.wait().map_err(|error| format!("wl-copy: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("wl-copy exited with {status}"))
    }
}

const CTRL_V: &[&str] = &["-M", "ctrl", "v", "-m", "ctrl"];
const CTRL_SHIFT_V: &[&str] = &[
    "-M", "ctrl", "-M", "shift", "v", "-m", "shift", "-m", "ctrl",
];

fn paste_args(class: &str, extra_terminals: &str, shortcut: &str) -> &'static [&'static str] {
    let terminal = [
        "kitty",
        "alacritty",
        "io.alacritty.alacritty",
        "foot",
        "footclient",
        "wezterm",
        "org.wezfurlong.wezterm",
        "ghostty",
        "com.mitchellh.ghostty",
        "org.gnome.terminal",
        "gnome-terminal",
        "konsole",
        "org.kde.konsole",
        "xfce4-terminal",
        "tilix",
        "terminator",
        "xterm",
        "st",
        "urxvt",
        "rio",
        "com.system76.cosmicterm",
        "blackbox",
    ]
    .iter()
    .any(|name| class.eq_ignore_ascii_case(name))
        || extra_terminals
            .split(',')
            .any(|name| !name.trim().is_empty() && class.eq_ignore_ascii_case(name.trim()));

    match shortcut {
        "ctrl-v" => CTRL_V,
        "ctrl-shift-v" => CTRL_SHIFT_V,
        _ if terminal => CTRL_SHIFT_V,
        _ => CTRL_V,
    }
}

fn paste_keys(class: &str, extra_terminals: &str, shortcut: &str) -> Vec<&'static str> {
    if paste_args(class, extra_terminals, shortcut).contains(&"shift") {
        vec!["Ctrl", "Shift", "V"]
    } else {
        vec!["Ctrl", "V"]
    }
}

fn autopaste_enabled() -> bool {
    env::var("CLIPY_AUTOPASTE").unwrap_or_else(|_| "true".into()) == "true"
}

fn target_from_json(output: &[u8], own_pid: u32) -> Option<PasteTarget> {
    let window: serde_json::Value = serde_json::from_slice(output).ok()?;
    let pid = u32::try_from(window["pid"].as_u64()?).ok()?;
    if pid == own_pid {
        return None;
    }
    let class = window["class"].as_str()?.trim().to_owned();
    let address = window["address"].as_str()?;
    // The address is embedded in a Hyprland Lua dispatcher; reject anything
    // other than the compositor's hexadecimal address format.
    let hex = address.strip_prefix("0x")?;
    if class.is_empty() || hex.is_empty() || !hex.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    Some(PasteTarget {
        address: address.to_owned(),
        class,
        pid,
    })
}

fn active_target(own_pid: u32) -> Option<PasteTarget> {
    target_from_json(
        &run("hyprctl", &["activewindow", "-j"], None).ok()?,
        own_pid,
    )
}

fn focus_target(target: &PasteTarget) -> bool {
    let dispatcher = format!("hl.dsp.focus({{ window = 'address:{}' }})", target.address);
    run("hyprctl", &["dispatch", &dispatcher], None).is_ok()
}

fn target_is_focused(target: &PasteTarget) -> bool {
    active_target(std::process::id()).as_ref() == Some(target)
}

fn image_type(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        Some("image/jpeg")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        Some("image/webp")
    } else if bytes.starts_with(b"BM") {
        Some("image/bmp")
    } else {
        None
    }
}

fn preview_bytes(bytes: &[u8]) -> Preview {
    if let Some(mime) = image_type(bytes) {
        Preview::Image {
            src: format!("data:{mime};base64,{}", STANDARD.encode(bytes)),
        }
    } else {
        let full = String::from_utf8_lossy(bytes);
        // Counts describe the whole entry; the preview itself is capped.
        let chars = full.chars().count();
        let lines = full.lines().count();
        let content: String = full.chars().take(2000).collect();
        match highlight::highlight(&content) {
            Some((language, tokens)) => Preview::Code {
                language,
                tokens,
                chars,
                lines,
            },
            None => Preview::Text {
                content,
                chars,
                lines,
            },
        }
    }
}

#[tauri::command]
fn list_entries() -> Result<Vec<Entry>, String> {
    let output = run("cliphist", &["list"], None)?;
    Ok(String::from_utf8_lossy(&output)
        .lines()
        .map(|line| Entry {
            line: line.to_owned(),
            label: line
                .split_once('\t')
                .map_or(line, |(_, label)| label)
                .to_owned(),
        })
        .collect())
}

#[tauri::command]
async fn preview_entry(line: String) -> Result<Preview, String> {
    // Decoding spawns cliphist and highlighting is CPU work; keep both off the UI thread.
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = decode(&line)?;
        Ok(preview_bytes(&bytes))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
fn delete_entry(line: String) -> Result<(), String> {
    run("cliphist", &["delete"], Some(line.as_bytes()))?;
    Ok(())
}

#[tauri::command]
fn choose_entry(
    line: String,
    window: WebviewWindow,
    state: State<'_, PickerState>,
) -> Result<(), String> {
    let bytes = decode(&line)?;
    let mime = image_type(&bytes).unwrap_or("text/plain;charset=utf-8");
    copy_to_clipboard(&bytes, mime)?;
    window.hide().map_err(|error| error.to_string())?;

    if let Some(target) = state.0.lock().map_err(|error| error.to_string())?.clone() {
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(50));
            if !focus_target(&target) {
                return;
            }
            if autopaste_enabled() {
                let delay = env::var("CLIPY_AUTOPASTE_DELAY")
                    .ok()
                    .and_then(|value| value.parse::<f64>().ok())
                    .filter(|value| value.is_finite() && *value >= 0.0 && *value <= 30.0)
                    .unwrap_or(0.5);
                thread::sleep(Duration::from_secs_f64(delay));
                if !target_is_focused(&target) {
                    return;
                }
                let terminals = env::var("CLIPY_TERMINAL_CLASSES").unwrap_or_default();
                let shortcut = env::var("CLIPY_PASTE_SHORTCUT").unwrap_or_else(|_| "auto".into());
                let _ = run(
                    "wtype",
                    paste_args(&target.class, &terminals, &shortcut),
                    None,
                );
            }
        });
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
            .map(|target| paste_keys(&target.class, &terminals, &shortcut))
            .unwrap_or_default(),
        class: target.map(|target| target.class),
        autopaste: autopaste_enabled(),
    })
}

fn scheme_path() -> Option<PathBuf> {
    if let Some(path) = env::var_os("CLIPY_SCHEME_FILE") {
        return Some(PathBuf::from(path));
    }
    let state = env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/state")))?;
    Some(state.join("caelestia/scheme.json"))
}

// Extract the six-digit hex entries of the "colours" object in a Caelestia scheme.
fn parse_scheme(bytes: &[u8]) -> HashMap<String, String> {
    let value: serde_json::Value = serde_json::from_slice(bytes).unwrap_or_default();
    value["colours"]
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(name, color)| {
            let hex = color.as_str()?.trim_start_matches('#');
            (hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit()))
                .then(|| (name.clone(), hex.to_ascii_lowercase()))
        })
        .collect()
}

#[tauri::command]
fn scheme_colors() -> HashMap<String, String> {
    scheme_path()
        .and_then(|path| std::fs::read(path).ok())
        .map(|bytes| parse_scheme(&bytes))
        .unwrap_or_default()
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
                    let target = active_target(std::process::id());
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
            app.manage(PickerState(Mutex::new(active_target(std::process::id()))));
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scheme_keeps_only_valid_hex_colours() {
        let colours = parse_scheme(
            br#"{"colours":{"primary":"9BD0CF","bad":"xyz","long":"1234567","num":5}}"#,
        );
        assert_eq!(colours.len(), 1);
        assert_eq!(colours["primary"], "9bd0cf");
        assert!(parse_scheme(b"not json").is_empty());
    }

    #[test]
    fn detects_image_formats_without_decoding_text_as_image() {
        assert_eq!(image_type(b"\x89PNG\r\n\x1a\nrest"), Some("image/png"));
        assert_eq!(image_type(b"\xff\xd8\xffrest"), Some("image/jpeg"));
        assert_eq!(image_type(b"GIF89arest"), Some("image/gif"));
        assert_eq!(image_type(b"RIFFabcdWEBPrest"), Some("image/webp"));
        assert_eq!(image_type(b"hello"), None);
    }

    #[test]
    fn code_preview_is_recognized_and_colored() {
        let preview = preview_bytes(b"fn main() { println!(\"hello\"); }");
        let value = serde_json::to_value(preview).unwrap();
        assert_eq!(value["kind"], "code");
        assert!(value["tokens"]
            .as_array()
            .unwrap()
            .iter()
            .any(|token| token["kind"] == "keyword" && token["text"] == "fn"));
    }

    #[test]
    fn code_detection_handles_common_snippets_without_coloring_prose() {
        for snippet in [
            "const value = 42;",
            "interface User { name: string }",
            "def greet(name):\n    print(name)",
            "{\"name\": \"clipy\"}",
            "#!/bin/bash\necho hello",
            "<div>hello</div>",
            ".card { color: red; }",
        ] {
            let value = serde_json::to_value(preview_bytes(snippet.as_bytes())).unwrap();
            assert_eq!(value["kind"], "code", "{snippet}");
        }
        let value = serde_json::to_value(preview_bytes(b"Please call me tomorrow.")).unwrap();
        assert_eq!(value["kind"], "text");
    }

    #[test]
    fn code_tokens_preserve_original_content_without_html() {
        let snippet = "<div onclick=\"alert('x')\">&</div>";
        let value = serde_json::to_value(preview_bytes(snippet.as_bytes())).unwrap();
        let tokens = value["tokens"].as_array().unwrap();
        let joined: String = tokens
            .iter()
            .map(|token| token["text"].as_str().unwrap())
            .collect();
        assert_eq!(joined, snippet);
    }

    #[test]
    fn paste_shortcut_depends_on_target_application() {
        assert_eq!(paste_args("firefox", "", "auto"), CTRL_V);
        assert_eq!(paste_args("kitty", "", "auto"), CTRL_SHIFT_V);
        assert_eq!(
            paste_args("com.example.Terminal", "com.example.Terminal", "auto"),
            CTRL_SHIFT_V
        );
        assert_eq!(paste_args("kitty", "", "ctrl-v"), CTRL_V);
        assert_eq!(paste_args("firefox", "", "ctrl-shift-v"), CTRL_SHIFT_V);
    }

    #[test]
    fn paste_keys_match_the_shortcut_that_will_be_sent() {
        assert_eq!(paste_keys("firefox", "", "auto"), ["Ctrl", "V"]);
        assert_eq!(paste_keys("kitty", "", "auto"), ["Ctrl", "Shift", "V"]);
        assert_eq!(paste_keys("kitty", "", "ctrl-v"), ["Ctrl", "V"]);
    }

    #[test]
    fn preview_reports_size_of_the_whole_entry() {
        let bytes = "line\n".repeat(1000);
        let value = serde_json::to_value(preview_bytes(bytes.as_bytes())).unwrap();
        assert_eq!(value["lines"], 1000);
        assert_eq!(value["chars"], 5000);
    }

    #[test]
    fn skips_paste_until_focus_leaves_clipy() {
        assert_eq!(
            target_from_json(br#"{"pid":42,"class":"clipy","address":"0x123"}"#, 42),
            None
        );
        assert_eq!(
            target_from_json(br#"{"pid":99,"class":"firefox","address":"0xabc"}"#, 42),
            Some(PasteTarget {
                address: "0xabc".into(),
                class: "firefox".into(),
                pid: 99
            })
        );
        assert_eq!(
            target_from_json(
                br#"{"pid":99,"class":"firefox","address":"0xabc';evil"}"#,
                42
            ),
            None
        );
    }
}

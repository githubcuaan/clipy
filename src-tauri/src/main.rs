#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod highlight;

use base64::{engine::general_purpose::STANDARD, Engine as _};
use highlight::Token;
use serde::Serialize;
use std::{
    env,
    io::Write,
    process::{Command, Stdio},
    thread,
    time::Duration,
};
use tauri::{Emitter, LogicalSize, Manager, Size, WebviewWindow};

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
    },
    Image {
        src: String,
    },
    Code {
        language: &'static str,
        tokens: Vec<Token>,
    },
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
        let content: String = String::from_utf8_lossy(bytes).chars().take(2000).collect();
        match highlight::highlight(&content) {
            Some((language, tokens)) => Preview::Code { language, tokens },
            None => Preview::Text { content },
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
fn preview_entry(line: String) -> Result<Preview, String> {
    let bytes = decode(&line)?;
    Ok(preview_bytes(&bytes))
}

#[tauri::command]
fn delete_entry(line: String) -> Result<(), String> {
    run("cliphist", &["delete"], Some(line.as_bytes()))?;
    Ok(())
}

#[tauri::command]
fn choose_entry(line: String, window: WebviewWindow) -> Result<(), String> {
    let bytes = decode(&line)?;
    let mime = image_type(&bytes).unwrap_or("text/plain;charset=utf-8");
    copy_to_clipboard(&bytes, mime)?;
    window.hide().map_err(|error| error.to_string())?;

    if env::var("CLIPY_AUTOPASTE").unwrap_or_else(|_| "true".into()) == "true" {
        let delay = env::var("CLIPY_AUTOPASTE_DELAY")
            .ok()
            .and_then(|value| value.parse::<f64>().ok())
            .filter(|value| value.is_finite() && *value >= 0.0 && *value <= 30.0)
            .unwrap_or(0.5);
        thread::spawn(move || {
            thread::sleep(Duration::from_secs_f64(delay));
            let _ = run(
                "wtype",
                &[
                    "-M", "ctrl", "-M", "shift", "v", "-m", "shift", "-m", "ctrl",
                ],
                None,
            );
        });
    }
    Ok(())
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
                    let _ = window.show();
                    let _ = window.set_focus();
                    let _ = window.emit("clipy-opened", ());
                }
            }
        }))
        .setup(|app| {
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
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_entries,
            preview_entry,
            delete_entry,
            choose_entry,
            hide_window
        ])
        .run(tauri::generate_context!())
        .expect("failed to run clipy");
}

#[cfg(test)]
mod tests {
    use super::*;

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
}

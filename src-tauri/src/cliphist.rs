use crate::{highlight, process::run};
use serde::Serialize;
use std::{
    io::Write,
    process::{Command, Stdio},
};

/// Rough type of an entry, for the `img:`/`code:`/`url:`/`text:` filters.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Image,
    Binary,
    Url,
    Code,
    Text,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    /// The raw `cliphist list` line; cliphist needs it back to decode or delete.
    pub line: String,
    pub label: String,
    pub kind: Kind,
    /// Text read from an image by OCR, when that is on and done.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ocr: Option<String>,
    /// When the entry was copied (Unix seconds), if the watcher saw it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub copied_at: Option<u64>,
    /// Window class that had focus when it was copied.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
}

const IMAGE_FORMATS: &[&str] = &["png", "jpeg", "jpg", "gif", "webp", "bmp"];

/// Classify an entry from its `cliphist list` label alone. The label is the
/// first ~100 characters with whitespace collapsed, so decoding every entry is
/// avoided at the cost of missing code that only shows on later lines.
pub fn kind_of(label: &str) -> Kind {
    if let Some(info) = label
        .strip_prefix("[[ binary data ")
        .and_then(|rest| rest.strip_suffix(" ]]"))
    {
        return if info
            .split_whitespace()
            .any(|word| IMAGE_FORMATS.contains(&word.to_ascii_lowercase().as_str()))
        {
            Kind::Image
        } else {
            Kind::Binary
        };
    }
    let text = label.trim();
    let is_url = ["http://", "https://", "ftp://", "file://"]
        .iter()
        .any(|scheme| text.len() > scheme.len() && text.starts_with(scheme))
        && !text.contains(char::is_whitespace);
    if is_url {
        Kind::Url
    } else if highlight::is_code(text) {
        Kind::Code
    } else {
        Kind::Text
    }
}

pub fn list() -> Result<Vec<Entry>, String> {
    let output = run("cliphist", &["list"], None)?;
    Ok(String::from_utf8_lossy(&output)
        .lines()
        .map(|line| {
            let label = line.split_once('\t').map_or(line, |(_, label)| label);
            Entry {
                line: line.to_owned(),
                label: label.to_owned(),
                kind: kind_of(label),
                ocr: None,
                copied_at: None,
                app: None,
            }
        })
        .collect())
}

/// The cliphist id at the start of a `cliphist list` line.
pub fn entry_id(line: &str) -> Option<u64> {
    line.split_once('\t')?.0.parse().ok()
}

/// Ids of the entries in the history, newest first.
pub fn list_ids() -> Result<Vec<u64>, String> {
    let output = run("cliphist", &["list"], None)?;
    Ok(String::from_utf8_lossy(&output)
        .lines()
        .filter_map(entry_id)
        .collect())
}

pub fn decode(line: &str) -> Result<Vec<u8>, String> {
    run("cliphist", &["decode"], Some(line.as_bytes()))
}

/// Delete entries by their `cliphist list` lines, in one call.
pub fn delete_many(lines: &[String]) -> Result<(), String> {
    if lines.is_empty() {
        return Ok(());
    }
    run("cliphist", &["delete"], Some(lines.join("\n").as_bytes())).map(drop)
}

/// Add `bytes` to the history as the newest entry.
pub fn store(bytes: &[u8]) -> Result<(), String> {
    run("cliphist", &["store"], Some(bytes)).map(drop)
}

pub fn copy_to_clipboard(bytes: &[u8], mime: &str) -> Result<(), String> {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_come_from_the_start_of_a_list_line() {
        assert_eq!(entry_id("1054\tsome text"), Some(1054));
        assert_eq!(entry_id("7\t"), Some(7));
        assert_eq!(entry_id("no tab"), None);
        assert_eq!(entry_id("x\ttext"), None);
    }

    #[test]
    fn labels_are_classified() {
        for (label, kind) in [
            ("[[ binary data 152 KiB png 847x571 ]]", Kind::Image),
            ("[[ binary data 2 MiB jpeg 1920x1080 ]]", Kind::Image),
            ("[[ binary data 3 KiB ]]", Kind::Binary),
            ("https://example.com/a?b=c", Kind::Url),
            ("http://localhost:1420", Kind::Url),
            ("https://example.com is down", Kind::Text),
            (
                "const lineItemErrors = validateLineItems(draftSettings.line_items);",
                Kind::Code,
            ),
            ("SELECT id FROM users", Kind::Code),
            ("# Notes from the meeting", Kind::Text),
            ("Please call me tomorrow.", Kind::Text),
            ("/home/andev/dev", Kind::Text),
        ] {
            assert_eq!(kind_of(label), kind, "{label}");
        }
    }
}

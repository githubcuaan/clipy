use crate::process::run;
use serde::Serialize;
use std::{
    io::Write,
    process::{Command, Stdio},
};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    /// The raw `cliphist list` line; cliphist needs it back to decode or delete.
    pub line: String,
    pub label: String,
}

pub fn list() -> Result<Vec<Entry>, String> {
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

pub fn decode(line: &str) -> Result<Vec<u8>, String> {
    run("cliphist", &["decode"], Some(line.as_bytes()))
}

pub fn delete(line: &str) -> Result<(), String> {
    run("cliphist", &["delete"], Some(line.as_bytes())).map(drop)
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

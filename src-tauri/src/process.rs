use std::{
    io::Write,
    process::{Command, Stdio},
};

/// Run `program`, optionally feeding `input` on stdin, and return its stdout.
/// A non-zero exit becomes an error carrying the program's stderr.
pub fn run(program: &str, args: &[&str], input: Option<&[u8]>) -> Result<Vec<u8>, String> {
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

/// Start `program` without waiting for it, for openers like `xdg-open` whose
/// child (a browser, a viewer) can outlive clipy. A thread reaps it.
pub fn spawn_detached(program: &str, args: &[&str]) -> Result<(), String> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("{program}: {error}"))?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

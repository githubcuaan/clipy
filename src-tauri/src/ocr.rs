//! Text recognition for clipboard images, so search can find screenshots by
//! the words in them. Opt-in (`CLIPY_OCR=true` or `[ocr] enabled = true`).
//!
//! Recognition is slow (around a second per screenshot), so it runs on one
//! background thread, newest image first, and every result is cached in
//! `ocr.json` by cliphist line. Entries that leave the history leave the cache.

use crate::process::run;
use serde::Serialize;
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread,
};

/// Characters of recognized text kept per image.
const MAX_TEXT: usize = 4000;

/// Sent to the picker while recognition runs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum OcrEvent {
    Text { line: String, text: String },
    Error { message: String },
}

pub struct Ocr {
    program: String,
    cache_path: PathBuf,
    texts: Mutex<HashMap<String, String>>,
    running: AtomicBool,
    error: Mutex<Option<String>>,
}

/// Whitespace collapsed to single spaces, at most `MAX_TEXT` characters.
fn normalize(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(MAX_TEXT)
        .collect()
}

/// A failure that will repeat for every image, so recognition should stop.
fn is_setup_problem(program: &str, error: &str) -> Option<String> {
    if error.starts_with(&format!("{program}: ")) && error.contains("os error 2") {
        return Some(format!(
            "OCR is on, but {program} is not installed. Install tesseract and its \
             language data, or turn OCR off."
        ));
    }
    ["Failed loading language", "Error opening data file"]
        .iter()
        .any(|marker| error.contains(marker))
        .then(|| format!("OCR: {error}"))
}

impl Ocr {
    pub fn new(program: &str, cache_path: PathBuf) -> Self {
        // A missing or damaged cache only costs recognizing the images again.
        let texts = fs::read_to_string(&cache_path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        Ocr {
            program: program.to_owned(),
            cache_path,
            texts: Mutex::new(texts),
            running: AtomicBool::new(false),
            error: Mutex::new(None),
        }
    }

    pub fn text(&self, line: &str) -> Option<String> {
        self.texts.lock().ok()?.get(line).cloned()
    }

    pub fn error(&self) -> Option<String> {
        self.error.lock().ok()?.clone()
    }

    fn save(&self, texts: &HashMap<String, String>) {
        let Ok(json) = serde_json::to_string(texts) else {
            return;
        };
        if let Some(dir) = self.cache_path.parent() {
            let _ = fs::create_dir_all(dir);
        }
        let temporary = self.cache_path.with_extension("json.tmp");
        if fs::write(&temporary, json).is_ok() {
            let _ = fs::rename(&temporary, &self.cache_path);
        }
    }

    /// Forget images no longer in the history, then recognize the ones without
    /// text in the background, in the order given. Does nothing while a run is
    /// already going; the next call picks up whatever it did not reach.
    pub fn update<D, E>(
        self: &Arc<Self>,
        image_lines: Vec<String>,
        languages: String,
        decode: D,
        emit: E,
    ) where
        D: Fn(&str) -> Result<Vec<u8>, String> + Send + 'static,
        E: Fn(OcrEvent) + Send + 'static,
    {
        if let Ok(mut texts) = self.texts.lock() {
            let current: HashSet<&String> = image_lines.iter().collect();
            let before = texts.len();
            texts.retain(|line, _| current.contains(line));
            if texts.len() != before {
                self.save(&texts);
            }
        }
        let pending: Vec<String> = image_lines
            .into_iter()
            .filter(|line| self.text(line).is_none())
            .collect();
        if pending.is_empty() || self.running.swap(true, Ordering::SeqCst) {
            return;
        }
        if let Ok(mut error) = self.error.lock() {
            *error = None;
        }
        let ocr = Arc::clone(self);
        thread::spawn(move || {
            for line in pending {
                let result = decode(&line).and_then(|bytes| {
                    run(
                        &ocr.program,
                        &["stdin", "stdout", "-l", &languages],
                        Some(&bytes),
                    )
                });
                let text = match result {
                    Ok(output) => normalize(&String::from_utf8_lossy(&output)),
                    Err(error) => {
                        if let Some(message) = is_setup_problem(&ocr.program, &error) {
                            if let Ok(mut slot) = ocr.error.lock() {
                                *slot = Some(message.clone());
                            }
                            emit(OcrEvent::Error { message });
                            break;
                        }
                        // This image cannot be read; remember that instead of retrying.
                        String::new()
                    }
                };
                if let Ok(mut texts) = ocr.texts.lock() {
                    texts.insert(line.clone(), text.clone());
                    ocr.save(&texts);
                }
                if !text.is_empty() {
                    emit(OcrEvent::Text { line, text });
                }
            }
            ocr.running.store(false, Ordering::SeqCst);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{env, os::unix::fs::PermissionsExt, sync::mpsc, time::Duration};

    struct Fixture {
        dir: PathBuf,
    }

    impl Fixture {
        fn new(name: &str) -> Self {
            let dir = env::temp_dir().join(format!("clipy-ocr-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Fixture { dir }
        }

        /// A stand-in for tesseract that runs `script` with the image on stdin.
        fn program(&self, script: &str) -> String {
            let path = self.dir.join("fake-tesseract");
            fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
            path.display().to_string()
        }

        fn cache(&self) -> PathBuf {
            self.dir.join("cache/ocr.json")
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }

    fn collect(receiver: &mpsc::Receiver<OcrEvent>, count: usize) -> Vec<OcrEvent> {
        (0..count)
            .map(|_| {
                receiver
                    .recv_timeout(Duration::from_secs(5))
                    .expect("event")
            })
            .collect()
    }

    #[test]
    fn images_are_recognized_once_and_cached_on_disk() {
        let fixture = Fixture::new("cache");
        // Echo the "image" (its decoded bytes) back as its text, plus noise.
        let program = fixture.program("printf 'text of\\n\\n  '; cat; echo");
        let ocr = Arc::new(Ocr::new(&program, fixture.cache()));
        let (sender, receiver) = mpsc::channel();
        let lines = vec!["2\t[[ img b ]]".to_owned(), "1\t[[ img a ]]".to_owned()];
        let decode = |line: &str| Ok(format!("image {}", &line[..1]).into_bytes());

        let tx = sender.clone();
        ocr.update(lines.clone(), "eng".into(), decode, move |event| {
            tx.send(event).unwrap()
        });
        assert_eq!(
            collect(&receiver, 2),
            [
                OcrEvent::Text {
                    line: lines[0].clone(),
                    text: "text of image 2".into()
                },
                OcrEvent::Text {
                    line: lines[1].clone(),
                    text: "text of image 1".into()
                },
            ],
            "newest first, whitespace collapsed"
        );
        while ocr.running.load(Ordering::SeqCst) {
            thread::yield_now();
        }

        // A new process reads the cache and has nothing left to do.
        let again = Arc::new(Ocr::new(&program, fixture.cache()));
        assert_eq!(again.text(&lines[1]).as_deref(), Some("text of image 1"));
        let tx = sender.clone();
        again.update(lines.clone(), "eng".into(), decode, move |event| {
            tx.send(event).unwrap()
        });
        assert!(
            receiver.recv_timeout(Duration::from_millis(300)).is_err(),
            "no second OCR"
        );

        // Entries that left the history leave the cache.
        again.update(vec![lines[0].clone()], "eng".into(), decode, |_| {});
        assert_eq!(again.text(&lines[1]), None);
        let on_disk: HashMap<String, String> =
            serde_json::from_str(&fs::read_to_string(fixture.cache()).unwrap()).unwrap();
        assert_eq!(on_disk.keys().collect::<Vec<_>>(), [&lines[0]]);
    }

    #[test]
    fn a_missing_program_is_reported_once_and_stops() {
        let fixture = Fixture::new("missing");
        let program = fixture.dir.join("no-such-tesseract").display().to_string();
        let ocr = Arc::new(Ocr::new(&program, fixture.cache()));
        let (sender, receiver) = mpsc::channel();
        let lines = vec!["2\ta".to_owned(), "1\tb".to_owned()];
        ocr.update(
            lines,
            "eng".into(),
            |_| Ok(b"x".to_vec()),
            move |event| sender.send(event).unwrap(),
        );
        let events = collect(&receiver, 1);
        assert!(
            matches!(&events[0], OcrEvent::Error { message } if message.contains("not installed")),
            "{events:?}"
        );
        assert!(
            receiver.recv_timeout(Duration::from_millis(300)).is_err(),
            "stopped"
        );
        assert!(ocr.error().unwrap().contains("not installed"));
        assert_eq!(
            ocr.text("1\tb"),
            None,
            "nothing cached, so it retries once fixed"
        );
    }

    #[test]
    fn an_unreadable_image_is_remembered_and_skipped() {
        let fixture = Fixture::new("unreadable");
        let program = fixture.program("cat >/dev/null; echo 'cannot read image' >&2; exit 1");
        let ocr = Arc::new(Ocr::new(&program, fixture.cache()));
        let (sender, receiver) = mpsc::channel::<OcrEvent>();
        ocr.update(
            vec!["1\ta".to_owned()],
            "eng".into(),
            |_| Ok(b"x".to_vec()),
            move |event| sender.send(event).unwrap(),
        );
        assert!(
            receiver.recv_timeout(Duration::from_millis(500)).is_err(),
            "no text, no error"
        );
        while ocr.running.load(Ordering::SeqCst) {
            thread::yield_now();
        }
        assert_eq!(ocr.text("1\ta").as_deref(), Some(""));
        assert_eq!(ocr.error(), None);
    }
}

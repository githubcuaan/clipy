//! Pinned snippets, kept in `pins.json` because cliphist has no pinning.
//!
//! A pin stores its own copy of the content, so it survives cliphist deleting
//! or rotating the original entry. The file is only ever rewritten after it
//! was read successfully: a damaged file is reported, never replaced.

use crate::{
    cliphist::{self, Kind},
    preview,
};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::{Deserialize, Serialize};
use std::{
    env, fs, io,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

/// Characters of a text pin shown in the list, like cliphist's own preview.
const LABEL_CHARS: usize = 100;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pin {
    pub id: String,
    pub mime: String,
    /// UTF-8 text, or base64 when `mime` is an image type.
    pub data: String,
}

#[derive(Default, Serialize, Deserialize)]
struct PinFile {
    pins: Vec<Pin>,
}

/// What the list shows for a pin.
#[derive(Debug, Serialize)]
pub struct PinEntry {
    pub id: String,
    pub label: String,
    pub kind: Kind,
}

impl Pin {
    fn new(bytes: &[u8]) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |time| time.as_nanos());
        match preview::image_type(bytes) {
            Some(mime) => Pin {
                id: format!("{nanos:x}"),
                mime: mime.to_owned(),
                data: STANDARD.encode(bytes),
            },
            None => Pin {
                id: format!("{nanos:x}"),
                mime: "text/plain".to_owned(),
                data: String::from_utf8_lossy(bytes).into_owned(),
            },
        }
    }

    fn is_image(&self) -> bool {
        self.mime.starts_with("image/")
    }

    pub fn bytes(&self) -> Result<Vec<u8>, String> {
        if self.is_image() {
            STANDARD
                .decode(&self.data)
                .map_err(|error| format!("pin {}: {error}", self.id))
        } else {
            Ok(self.data.clone().into_bytes())
        }
    }

    fn entry(&self) -> PinEntry {
        let (label, kind) = if self.is_image() {
            let format = self.mime.trim_start_matches("image/");
            (format!("[[ pinned image {format} ]]"), Kind::Image)
        } else {
            let collapsed = self.data.split_whitespace().collect::<Vec<_>>().join(" ");
            let mut label: String = collapsed.chars().take(LABEL_CHARS).collect();
            if collapsed.chars().count() > LABEL_CHARS {
                label.push('…');
            }
            let kind = cliphist::kind_of(&label);
            (label, kind)
        };
        PinEntry {
            id: self.id.clone(),
            label,
            kind,
        }
    }
}

#[derive(Clone)]
pub struct Pins {
    path: PathBuf,
}

impl Pins {
    pub fn at(path: PathBuf) -> Self {
        Pins { path }
    }

    /// `$XDG_DATA_HOME/clipy/pins.json`, or `~/.local/share/clipy/pins.json`.
    pub fn default_location() -> Option<Self> {
        let base = env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))?;
        Some(Pins::at(base.join("clipy/pins.json")))
    }

    fn read(&self) -> Result<Vec<Pin>, String> {
        let text = match fs::read_to_string(&self.path) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(format!("{}: {error}", self.path.display())),
        };
        serde_json::from_str::<PinFile>(&text)
            .map(|file| file.pins)
            .map_err(|error| {
                format!(
                    "{}: {error}. Fix or move the file; pins are not saved until then.",
                    self.path.display()
                )
            })
    }

    fn write(&self, pins: Vec<Pin>) -> Result<(), String> {
        let fail = |error: io::Error| format!("{}: {error}", self.path.display());
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir).map_err(fail)?;
        }
        let json = serde_json::to_string_pretty(&PinFile { pins }).map_err(|e| e.to_string())?;
        // Write a sibling file and rename it, so a crash never leaves half a file.
        let temporary = self.path.with_extension("json.tmp");
        fs::write(&temporary, json).map_err(fail)?;
        fs::rename(&temporary, &self.path).map_err(fail)
    }

    pub fn list(&self) -> Result<Vec<PinEntry>, String> {
        Ok(self.read()?.iter().map(Pin::entry).collect())
    }

    pub fn get(&self, id: &str) -> Result<Pin, String> {
        self.read()?
            .into_iter()
            .find(|pin| pin.id == id)
            .ok_or_else(|| format!("pin {id} not found"))
    }

    /// Pin `bytes` at the top, or unpin them if the same content is already
    /// pinned. Returns whether the content is pinned afterwards.
    pub fn toggle(&self, bytes: &[u8]) -> Result<bool, String> {
        let mut pins = self.read()?;
        let before = pins.len();
        pins.retain(|pin| pin.bytes().map_or(true, |existing| existing != bytes));
        let pinned = pins.len() == before;
        if pinned {
            pins.insert(0, Pin::new(bytes));
        }
        self.write(pins)?;
        Ok(pinned)
    }

    pub fn remove(&self, id: &str) -> Result<(), String> {
        let mut pins = self.read()?;
        let before = pins.len();
        pins.retain(|pin| pin.id != id);
        if pins.len() == before {
            return Err(format!("pin {id} not found"));
        }
        self.write(pins)
    }

    /// Remove several pins in one write. Returns each with its position, so
    /// `put_back` can undo it. Errors only when none of `ids` exists.
    pub fn take(&self, ids: &[String]) -> Result<Vec<(usize, Pin)>, String> {
        let pins = self.read()?;
        let mut taken = Vec::new();
        let mut kept = Vec::with_capacity(pins.len());
        for (index, pin) in pins.into_iter().enumerate() {
            if ids.contains(&pin.id) {
                taken.push((index, pin));
            } else {
                kept.push(pin);
            }
        }
        if taken.is_empty() {
            return match ids.first() {
                Some(id) => Err(format!("pin {id} not found")),
                None => Ok(taken),
            };
        }
        self.write(kept)?;
        Ok(taken)
    }

    /// Return pins removed by `take` to their old positions.
    pub fn put_back(&self, mut items: Vec<(usize, Pin)>) -> Result<(), String> {
        let mut pins = self.read()?;
        items.sort_by_key(|(index, _)| *index);
        for (index, pin) in items {
            if pins.iter().all(|existing| existing.id != pin.id) {
                pins.insert(index.min(pins.len()), pin);
            }
        }
        self.write(pins)
    }

    #[cfg(test)]
    fn path(&self) -> &std::path::Path {
        &self.path
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_pins(name: &str) -> Pins {
        let dir = env::temp_dir().join(format!("clipy-pins-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        Pins::at(dir.join("nested/pins.json"))
    }

    fn cleanup(pins: &Pins) {
        let _ = fs::remove_dir_all(pins.path().parent().unwrap().parent().unwrap());
    }

    #[test]
    fn a_missing_file_means_no_pins() {
        let pins = temp_pins("missing");
        assert!(pins.list().unwrap().is_empty());
    }

    #[test]
    fn toggling_pins_newest_first_and_unpins_duplicates() {
        let pins = temp_pins("toggle");
        assert!(pins.toggle(b"first").unwrap());
        assert!(pins.toggle(b"second").unwrap());
        let labels: Vec<_> = pins.list().unwrap().into_iter().map(|p| p.label).collect();
        assert_eq!(labels, ["second", "first"]);

        // Pinning the same content again removes it instead of duplicating it.
        assert!(!pins.toggle(b"first").unwrap());
        let labels: Vec<_> = pins.list().unwrap().into_iter().map(|p| p.label).collect();
        assert_eq!(labels, ["second"]);
        cleanup(&pins);
    }

    #[test]
    fn pins_keep_their_content_and_can_be_removed() {
        let pins = temp_pins("content");
        pins.toggle(b"echo  hello\n  world").unwrap();
        let png = b"\x89PNG\r\n\x1a\nimage-bytes";
        pins.toggle(png).unwrap();
        let entries = pins.list().unwrap();
        assert_eq!(entries[0].label, "[[ pinned image png ]]");
        assert_eq!(entries[0].kind, Kind::Image);
        assert_eq!(entries[1].label, "echo hello world");
        assert_eq!(pins.get(&entries[0].id).unwrap().bytes().unwrap(), png);
        assert_eq!(
            pins.get(&entries[1].id).unwrap().bytes().unwrap(),
            b"echo  hello\n  world"
        );

        pins.remove(&entries[0].id).unwrap();
        assert_eq!(pins.list().unwrap().len(), 1);
        assert!(pins.remove("nope").is_err());
        cleanup(&pins);
    }

    #[test]
    fn taken_pins_go_back_to_their_places() {
        let pins = temp_pins("take");
        for text in ["a", "b", "c", "d"] {
            pins.toggle(text.as_bytes()).unwrap();
        }
        let labels = |pins: &Pins| -> Vec<String> {
            pins.list().unwrap().into_iter().map(|p| p.label).collect()
        };
        assert_eq!(labels(&pins), ["d", "c", "b", "a"]);
        let ids: Vec<String> = pins.list().unwrap().into_iter().map(|p| p.id).collect();
        let taken = pins.take(&[ids[0].clone(), ids[2].clone()]).unwrap();
        assert_eq!(labels(&pins), ["c", "a"]);
        pins.put_back(taken).unwrap();
        assert_eq!(labels(&pins), ["d", "c", "b", "a"]);
        assert!(pins.take(&["nope".to_owned()]).unwrap_err().contains("not found"));
        cleanup(&pins);
    }

    #[test]
    fn long_text_is_shortened_in_the_label_only() {
        let pins = temp_pins("long");
        let text = "x".repeat(150);
        pins.toggle(text.as_bytes()).unwrap();
        let entry = &pins.list().unwrap()[0];
        assert_eq!(entry.label.chars().count(), LABEL_CHARS + 1);
        assert!(entry.label.ends_with('…'));
        assert_eq!(pins.get(&entry.id).unwrap().data, text);
        cleanup(&pins);
    }

    #[test]
    fn a_damaged_file_is_reported_and_left_untouched() {
        let pins = temp_pins("damaged");
        fs::create_dir_all(pins.path().parent().unwrap()).unwrap();
        fs::write(pins.path(), "{ not json").unwrap();
        assert!(pins.list().unwrap_err().contains("pins.json"));
        assert!(pins.toggle(b"new").is_err());
        assert_eq!(fs::read_to_string(pins.path()).unwrap(), "{ not json");
        cleanup(&pins);
    }
}

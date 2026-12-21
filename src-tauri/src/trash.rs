//! Deleting entries so that the last deletion can be undone (Ctrl-Z).
//!
//! Before anything is deleted its content is read and kept in memory, together
//! with its copy time and, for a pin, its position. `restore` puts it back:
//! history entries are stored again, oldest first, so they keep their order
//! (they come back as the newest entries, with new cliphist ids).

use crate::{
    cliphist,
    meta::{Meta, Stamp},
    pins::{Pin, Pins},
};
use std::{
    collections::HashSet,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Mutex,
    },
    thread,
};

/// Content kept for undo, at most. A bigger deletion goes ahead without undo.
const UNDO_LIMIT: usize = 64 * 1024 * 1024;
/// Reading an entry starts `cliphist`, so many are read side by side.
const DECODE_THREADS: usize = 8;

/// What cliphist can do. A trait so the logic here can be tested without it.
pub trait History: Sync {
    fn decode(&self, line: &str) -> Result<Vec<u8>, String>;
    fn delete_many(&self, lines: &[String]) -> Result<(), String>;
    fn store(&self, bytes: &[u8]) -> Result<(), String>;
    fn ids(&self) -> Result<Vec<u64>, String>;
}

pub struct Cliphist;

impl History for Cliphist {
    fn decode(&self, line: &str) -> Result<Vec<u8>, String> {
        cliphist::decode(line)
    }
    fn delete_many(&self, lines: &[String]) -> Result<(), String> {
        cliphist::delete_many(lines)
    }
    fn store(&self, bytes: &[u8]) -> Result<(), String> {
        cliphist::store(bytes)
    }
    fn ids(&self) -> Result<Vec<u64>, String> {
        cliphist::list_ids()
    }
}

/// One deleted entry, with what is needed to bring it back.
#[derive(Debug)]
pub enum Removed {
    History {
        id: u64,
        bytes: Vec<u8>,
        stamp: Option<Stamp>,
    },
    Pin {
        index: usize,
        pin: Pin,
    },
}

/// The last deletion, kept until the next one or until it is discarded.
#[derive(Default)]
pub struct Undo {
    slot: Mutex<Option<Vec<Removed>>>,
}

impl Undo {
    pub fn set(&self, removed: Option<Vec<Removed>>) {
        if let Ok(mut slot) = self.slot.lock() {
            *slot = removed;
        }
    }

    pub fn take(&self) -> Option<Vec<Removed>> {
        self.slot.lock().ok()?.take()
    }
}

/// `decode` for every line, a few at a time, in the order of `lines`.
fn decode_all(history: &dyn History, lines: &[String]) -> Vec<Result<Vec<u8>, String>> {
    let results: Mutex<Vec<Option<Result<Vec<u8>, String>>>> =
        Mutex::new(lines.iter().map(|_| None).collect());
    let next = AtomicUsize::new(0);
    thread::scope(|scope| {
        for _ in 0..DECODE_THREADS.min(lines.len()) {
            scope.spawn(|| loop {
                let index = next.fetch_add(1, Ordering::Relaxed);
                let Some(line) = lines.get(index) else { break };
                let result = history.decode(line);
                if let Ok(mut all) = results.lock() {
                    all[index] = Some(result);
                }
            });
        }
    });
    results
        .into_inner()
        .unwrap_or_default()
        .into_iter()
        .map(|result| result.unwrap_or_else(|| Err("not read".to_owned())))
        .collect()
}

/// Delete history entries (`lines`, as `cliphist list` prints them) and pins
/// (`pin_ids`). Returns how many were deleted and, unless that was too much
/// to keep, what is needed to undo it.
pub fn remove(
    history: &dyn History,
    lines: &[String],
    pin_ids: &[String],
    pins: Option<&Pins>,
    meta: Option<&Meta>,
) -> Result<(usize, Option<Vec<Removed>>), String> {
    // Read everything first, so nothing is deleted that cannot be undone.
    let decoded = decode_all(history, lines);
    let mut present: Vec<(&String, Vec<u8>)> = Vec::new();
    let mut first_error = None;
    for (line, result) in lines.iter().zip(decoded) {
        match result {
            Ok(bytes) => present.push((line, bytes)),
            Err(error) => {
                first_error.get_or_insert(error);
            }
        }
    }
    if present.is_empty() && pin_ids.is_empty() {
        return Err(first_error.unwrap_or_else(|| "no entry given".to_owned()));
    }

    let taken = if pin_ids.is_empty() {
        Vec::new()
    } else {
        pins.ok_or("pins are unavailable")?.take(pin_ids)?
    };
    let present_lines: Vec<String> = present.iter().map(|(line, _)| (*line).clone()).collect();
    history.delete_many(&present_lines)?;
    let count = present.len() + taken.len();

    let size: usize = present.iter().map(|(_, bytes)| bytes.len()).sum::<usize>()
        + taken.iter().map(|(_, pin)| pin.data.len()).sum::<usize>();
    if size > UNDO_LIMIT {
        return Ok((count, None));
    }
    let records = match (present.is_empty(), meta) {
        (false, Some(meta)) => meta.read(),
        _ => Default::default(),
    };
    let mut removed: Vec<Removed> = present
        .into_iter()
        .map(|(line, bytes)| {
            let id = cliphist::entry_id(line).unwrap_or(0);
            Removed::History {
                id,
                bytes,
                stamp: records.get(&id).cloned(),
            }
        })
        .collect();
    removed.extend(taken.into_iter().map(|(index, pin)| Removed::Pin { index, pin }));
    Ok((count, Some(removed)))
}

/// Bring back what `remove` returned. Returns how many entries came back.
pub fn restore(
    history: &dyn History,
    removed: Vec<Removed>,
    pins: Option<&Pins>,
    meta: Option<&Meta>,
) -> Result<usize, String> {
    let mut pinned = Vec::new();
    let mut entries = Vec::new();
    for item in removed {
        match item {
            Removed::Pin { index, pin } => pinned.push((index, pin)),
            Removed::History { id, bytes, stamp } => entries.push((id, bytes, stamp)),
        }
    }
    let mut count = pinned.len();
    if !pinned.is_empty() {
        pins.ok_or("pins are unavailable")?.put_back(pinned)?;
    }

    // Oldest first, so the newest of them ends up on top again.
    entries.sort_by_key(|(id, _, _)| *id);
    let before: HashSet<u64> = history.ids()?.into_iter().collect();
    let mut stamps = Vec::new();
    for (_, bytes, stamp) in &entries {
        history.store(bytes)?;
        count += 1;
        stamps.push(stamp.clone());
    }
    if let (Some(meta), false) = (meta, entries.is_empty()) {
        // The restored entries are the ones cliphist did not have before; they
        // can only be matched with their records when none was lost on the way.
        let mut fresh: Vec<u64> = history
            .ids()?
            .into_iter()
            .filter(|id| !before.contains(id))
            .collect();
        fresh.sort_unstable();
        if fresh.len() == stamps.len() {
            let pairs = fresh
                .into_iter()
                .zip(stamps)
                .filter_map(|(id, stamp)| Some((id, stamp?)))
                .collect();
            meta.insert(pairs)?;
        }
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{env, fs, path::PathBuf};

    /// An in-memory history: (id, bytes), with ids handed out in order.
    struct Fake {
        entries: Mutex<Vec<(u64, Vec<u8>)>>,
        next: Mutex<u64>,
    }

    impl Fake {
        fn with(texts: &[&str]) -> Self {
            let entries = texts
                .iter()
                .enumerate()
                .map(|(index, text)| (index as u64 + 1, text.as_bytes().to_vec()))
                .collect();
            Fake {
                entries: Mutex::new(entries),
                next: Mutex::new(texts.len() as u64 + 1),
            }
        }

        fn lines(&self) -> Vec<String> {
            self.entries
                .lock()
                .unwrap()
                .iter()
                .rev()
                .map(|(id, bytes)| format!("{id}\t{}", String::from_utf8_lossy(bytes)))
                .collect()
        }

        fn texts(&self) -> Vec<String> {
            self.entries
                .lock()
                .unwrap()
                .iter()
                .map(|(_, bytes)| String::from_utf8_lossy(bytes).into_owned())
                .collect()
        }
    }

    impl History for Fake {
        fn decode(&self, line: &str) -> Result<Vec<u8>, String> {
            let id = cliphist::entry_id(line).ok_or("bad line")?;
            self.entries
                .lock()
                .unwrap()
                .iter()
                .find(|(entry, _)| *entry == id)
                .map(|(_, bytes)| bytes.clone())
                .ok_or_else(|| format!("id {id} not found"))
        }
        fn delete_many(&self, lines: &[String]) -> Result<(), String> {
            let ids: Vec<u64> = lines.iter().filter_map(|l| cliphist::entry_id(l)).collect();
            self.entries.lock().unwrap().retain(|(id, _)| !ids.contains(id));
            Ok(())
        }
        fn store(&self, bytes: &[u8]) -> Result<(), String> {
            let mut next = self.next.lock().unwrap();
            self.entries.lock().unwrap().push((*next, bytes.to_vec()));
            *next += 1;
            Ok(())
        }
        fn ids(&self) -> Result<Vec<u64>, String> {
            Ok(self.entries.lock().unwrap().iter().map(|(id, _)| *id).collect())
        }
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = env::temp_dir().join(format!("clipy-trash-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn deleted_entries_come_back_in_order_with_their_records() {
        let dir = temp_dir("history");
        let meta = Meta::at(dir.join("meta.json"));
        meta.insert(vec![
            (2, Stamp { at: 200, app: Some("kitty".into()) }),
            (4, Stamp { at: 400, app: None }),
        ])
        .unwrap();
        let history = Fake::with(&["one", "two", "three", "four"]);
        let lines = history.lines();
        // Marked in an arbitrary order: four, two.
        let chosen = vec![lines[0].clone(), lines[2].clone()];
        let (count, removed) = remove(&history, &chosen, &[], None, Some(&meta)).unwrap();
        assert_eq!(count, 2);
        assert_eq!(history.texts(), ["one", "three"]);

        let restored = restore(&history, removed.unwrap(), None, Some(&meta)).unwrap();
        assert_eq!(restored, 2);
        assert_eq!(history.texts(), ["one", "three", "two", "four"]);
        let records = meta.read();
        // "two" is now id 5, "four" id 6.
        assert_eq!(records[&5], Stamp { at: 200, app: Some("kitty".into()) });
        assert_eq!(records[&6], Stamp { at: 400, app: None });
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn entries_that_are_already_gone_are_skipped_and_all_gone_is_an_error() {
        let history = Fake::with(&["a", "b"]);
        let lines = history.lines();
        history.delete_many(&[lines[0].clone()]).unwrap();
        let (count, _) = remove(&history, &lines, &[], None, None).unwrap();
        assert_eq!(count, 1);
        assert!(history.texts().is_empty());
        let error = remove(&history, &lines, &[], None, None).unwrap_err();
        assert!(error.contains("not found"), "{error}");
    }

    #[test]
    fn pins_return_to_their_positions_and_history_is_untouched() {
        let dir = temp_dir("pins");
        let pins = Pins::at(dir.join("pins.json"));
        for text in ["a", "b", "c"] {
            pins.toggle(text.as_bytes()).unwrap();
        }
        let ids: Vec<String> = pins.list().unwrap().into_iter().map(|p| p.id).collect();
        let history = Fake::with(&["x"]);
        let (count, removed) =
            remove(&history, &[], &ids[1..2], Some(&pins), None).unwrap();
        assert_eq!(count, 1);
        assert_eq!(pins.list().unwrap().len(), 2);
        assert_eq!(history.texts(), ["x"]);
        restore(&history, removed.unwrap(), Some(&pins), None).unwrap();
        let labels: Vec<_> = pins.list().unwrap().into_iter().map(|p| p.label).collect();
        assert_eq!(labels, ["c", "b", "a"]);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn undo_keeps_only_the_last_deletion_and_gives_it_once() {
        let undo = Undo::default();
        assert!(undo.take().is_none());
        undo.set(Some(vec![]));
        assert!(undo.take().is_some());
        assert!(undo.take().is_none());
    }
}

//! Choosing what "clean up" deletes: old entries and duplicates. Pins are
//! never touched; they are not in cliphist's history.

use crate::cliphist::{Entry, Kind};
use std::collections::{HashMap, HashSet};

/// The "older than" choices, in days.
pub const OLDER_DAYS: [u64; 4] = [1, 7, 30, 90];

const DAY: u64 = 24 * 60 * 60;

/// Lines of the entries copied more than `days` days before `now`. Entries
/// without a copy time (see `meta`) are never included: their age is unknown.
pub fn older_than(entries: &[Entry], now: u64, days: u64) -> Vec<String> {
    let cutoff = now.saturating_sub(days.saturating_mul(DAY));
    entries
        .iter()
        .filter(|entry| entry.copied_at.is_some_and(|at| at < cutoff))
        .map(|entry| entry.line.clone())
        .collect()
}

/// How many entries have no copy time.
pub fn undated(entries: &[Entry]) -> usize {
    entries.iter().filter(|entry| entry.copied_at.is_none()).count()
}

/// Lines of the older copies of the same text. Two entries are the same text
/// when they are equal once leading and trailing whitespace is removed; the
/// newest copy is kept. `entries` must be newest first, as cliphist lists them.
///
/// cliphist already drops exact repeats, but only among the last 100 entries,
/// and not when the whitespace around the text differs. Images are left alone.
pub fn duplicates(
    entries: &[Entry],
    decode: &dyn Fn(&str) -> Result<Vec<u8>, String>,
) -> Vec<String> {
    // The label is the start of the text with whitespace collapsed, so equal
    // text always has an equal label. Only those groups are worth reading.
    let mut groups: HashMap<&str, Vec<&Entry>> = HashMap::new();
    for entry in entries
        .iter()
        .filter(|entry| matches!(entry.kind, Kind::Text | Kind::Code | Kind::Url))
    {
        groups.entry(entry.label.as_str()).or_default().push(entry);
    }
    let mut older = Vec::new();
    for group in groups.values().filter(|group| group.len() > 1) {
        let mut seen = HashSet::new();
        for entry in group {
            let Ok(bytes) = decode(&entry.line) else {
                continue;
            };
            let text = String::from_utf8_lossy(&bytes).trim().to_owned();
            if !seen.insert(text) {
                older.push(entry.line.clone());
            }
        }
    }
    older
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: u64, label: &str, copied_at: Option<u64>) -> Entry {
        Entry {
            line: format!("{id}\t{label}"),
            label: label.to_owned(),
            kind: crate::cliphist::kind_of(label),
            ocr: None,
            copied_at,
            app: None,
        }
    }

    #[test]
    fn only_dated_entries_older_than_the_limit_are_chosen() {
        let now = 10 * DAY;
        let entries = vec![
            entry(4, "today", Some(now - 60)),
            entry(3, "two days", Some(now - 2 * DAY)),
            entry(2, "undated", None),
            entry(1, "ten days", Some(1)),
        ];
        assert_eq!(older_than(&entries, now, 1), ["3\ttwo days", "1\tten days"]);
        assert_eq!(older_than(&entries, now, 7), ["1\tten days"]);
        assert_eq!(older_than(&entries, now, 365), Vec::<String>::new());
        assert_eq!(undated(&entries), 1);
    }

    #[test]
    fn text_that_differs_only_in_edge_whitespace_is_a_duplicate_and_the_newest_stays() {
        let entries = vec![
            entry(5, "hello world", None),
            entry(4, "other", None),
            entry(3, "hello world", None),
            entry(2, "hello world", None),
            entry(1, "[[ binary data 1 KiB png 1x1 ]]", None),
        ];
        let content = |line: &str| -> Result<Vec<u8>, String> {
            Ok(match line.split('\t').next().unwrap() {
                "5" => b"hello world".to_vec(),
                "3" => b"hello world\n".to_vec(),
                // Same label, different text: keeps the label from being enough.
                "2" => b"hello  world".to_vec(),
                _ => b"x".to_vec(),
            })
        };
        let mut found = duplicates(&entries, &content);
        found.sort();
        assert_eq!(found, ["3\thello world"]);
    }

    #[test]
    fn an_entry_that_cannot_be_read_is_kept() {
        let entries = vec![entry(2, "same", None), entry(1, "same", None)];
        let decode = |line: &str| -> Result<Vec<u8>, String> {
            if line.starts_with("1\t") {
                Err("gone".to_owned())
            } else {
                Ok(b"same".to_vec())
            }
        };
        assert!(duplicates(&entries, &decode).is_empty());
    }
}

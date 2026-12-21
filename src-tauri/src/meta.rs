//! When and from which app each clipboard entry was copied. cliphist keeps
//! neither, so `clipy --watch` runs beside it: `wl-paste --watch` reports each
//! clipboard change, the watcher finds the entry cliphist just stored and
//! writes a timestamp and the focused window's class to `meta.json`.
//!
//! Entries stored while the watcher was not running have no record; the
//! picker then simply shows nothing for them.

use crate::{cliphist, paste};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    env, fs,
    io::{BufRead, BufReader},
    os::unix::process::CommandExt,
    path::PathBuf,
    process::{Command, Stdio},
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

/// cliphist stores a little after the clipboard changes; look again this many
/// times, this far apart, before concluding that it ignored the copy.
const LOOKUPS: u32 = 10;
const LOOKUP_INTERVAL: Duration = Duration::from_millis(100);

/// When (Unix seconds) and from which window class an entry was copied.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stamp {
    pub at: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
}

#[derive(Clone)]
pub struct Meta {
    path: PathBuf,
}

impl Meta {
    pub fn at(path: PathBuf) -> Self {
        Meta { path }
    }

    /// `$XDG_DATA_HOME/clipy/meta.json`, or `~/.local/share/clipy/meta.json`.
    pub fn default_location() -> Option<Self> {
        let base = env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))?;
        Some(Meta::at(base.join("clipy/meta.json")))
    }

    /// Records by cliphist id. A missing or damaged file reads as empty: this
    /// is a convenience, never a reason to fail the picker.
    pub fn read(&self) -> HashMap<u64, Stamp> {
        fs::read_to_string(&self.path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    fn write(&self, records: &HashMap<u64, Stamp>) -> Result<(), String> {
        let fail = |error: std::io::Error| format!("{}: {error}", self.path.display());
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir).map_err(fail)?;
        }
        // Replace the file in one step so the picker never reads half of it.
        let temporary = self.path.with_extension("json.tmp");
        let text = serde_json::to_string(records).map_err(|error| error.to_string())?;
        fs::write(&temporary, text).map_err(fail)?;
        fs::rename(&temporary, &self.path).map_err(fail)
    }

    /// Add records, e.g. for entries that were deleted and then restored.
    pub fn insert(&self, stamps: Vec<(u64, Stamp)>) -> Result<(), String> {
        let mut records = self.read();
        records.extend(stamps);
        self.write(&records)
    }

    /// Stamp the newest entry in `ids` that is not in `known` yet, add all new
    /// ones to `known`, and forget records of entries cliphist no longer has.
    /// A copy adds exactly one entry, so the other new ones (restored after
    /// an undo) keep the record they have or none. Returns whether there was
    /// anything new.
    fn note(
        &self,
        ids: &[u64],
        known: &mut HashSet<u64>,
        at: u64,
        app: Option<&str>,
    ) -> Result<bool, String> {
        let Some(newest) = ids.iter().copied().filter(|id| !known.contains(id)).max() else {
            return Ok(false);
        };
        let listed: HashSet<u64> = ids.iter().copied().collect();
        let mut records = self.read();
        records.retain(|id, _| listed.contains(id));
        records.entry(newest).or_insert_with(|| Stamp {
            at,
            app: app.map(str::to_owned),
        });
        self.write(&records)?;
        *known = listed;
        Ok(true)
    }
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs())
}

/// The class of the focused window, unless that is clipy: a copy made from the
/// picker has no meaningful source.
fn focused_app() -> Option<String> {
    paste::active_target()
        .map(|target| target.class)
        .filter(|class| !class.eq_ignore_ascii_case("clipy"))
}

/// Run until `wl-paste` stops. Needs `cliphist`, `wl-paste` and, for the app,
/// `hyprctl`.
pub fn watch(meta: &Meta) -> Result<(), String> {
    let mut known: HashSet<u64> = cliphist::list_ids()?.into_iter().collect();
    let mut command = Command::new("wl-paste");
    // Each change runs the command once: drain the clipboard content wl-paste
    // writes to its stdin, then print one line for us to read.
    command
        .args(["--watch", "sh", "-c", "cat >/dev/null; echo"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped());
    // Do not leave wl-paste behind if the watcher is killed.
    unsafe {
        command.pre_exec(|| {
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let mut child = command
        .spawn()
        .map_err(|error| format!("wl-paste: {error}"))?;
    let stdout = child.stdout.take().ok_or("wl-paste: stdout unavailable")?;
    for line in BufReader::new(stdout).lines() {
        line.map_err(|error| error.to_string())?;
        // The focus can move while we wait for cliphist, so read it first.
        let (at, app) = (now(), focused_app());
        for attempt in 0..LOOKUPS {
            if attempt > 0 {
                thread::sleep(LOOKUP_INTERVAL);
            }
            let ids = cliphist::list_ids()?;
            if meta.note(&ids, &mut known, at, app.as_deref())? {
                break;
            }
        }
    }
    let status = child.wait().map_err(|error| error.to_string())?;
    Err(format!("wl-paste exited with {status}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_meta(name: &str) -> (Meta, PathBuf) {
        let dir = env::temp_dir().join(format!("clipy-meta-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        (Meta::at(dir.join("meta.json")), dir)
    }

    #[test]
    fn new_entries_are_stamped_and_old_ones_left_alone() {
        let (meta, dir) = temp_meta("stamp");
        let mut known: HashSet<u64> = [1, 2].into();
        assert!(!meta.note(&[1, 2], &mut known, 100, Some("kitty")).unwrap());
        assert!(meta.read().is_empty());

        assert!(meta.note(&[3, 2, 1], &mut known, 200, Some("firefox")).unwrap());
        let records = meta.read();
        assert_eq!(records.len(), 1);
        assert_eq!(
            records[&3],
            Stamp {
                at: 200,
                app: Some("firefox".into())
            }
        );
        assert!(known.contains(&3));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn restored_entries_keep_their_record_when_the_next_copy_arrives() {
        let (meta, dir) = temp_meta("restored");
        let mut known: HashSet<u64> = [1].into();
        // Entries 5 and 6 were restored after an undo, 5 with its old record.
        meta.insert(vec![(
            5,
            Stamp {
                at: 50,
                app: Some("kitty".into()),
            },
        )])
        .unwrap();
        // The copy that follows is entry 7.
        assert!(meta.note(&[7, 6, 5, 1], &mut known, 900, Some("firefox")).unwrap());
        let records = meta.read();
        assert_eq!(records[&5].at, 50);
        assert_eq!(records[&7].at, 900);
        assert!(!records.contains_key(&6));
        assert!(known.contains(&6));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn records_of_entries_cliphist_dropped_are_forgotten() {
        let (meta, dir) = temp_meta("prune");
        let mut known = HashSet::new();
        meta.note(&[1], &mut known, 10, None).unwrap();
        meta.note(&[2, 1], &mut known, 20, None).unwrap();
        // Entry 1 was deleted from cliphist, entry 3 is new.
        meta.note(&[3, 2], &mut known, 30, None).unwrap();
        let mut ids: Vec<u64> = meta.read().keys().copied().collect();
        ids.sort();
        assert_eq!(ids, [2, 3]);
        assert_eq!(meta.read()[&3].app, None);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_missing_or_damaged_file_reads_as_empty() {
        let (meta, dir) = temp_meta("damaged");
        assert!(meta.read().is_empty());
        fs::create_dir_all(&dir).unwrap();
        fs::write(&meta.path, "{not json").unwrap();
        assert!(meta.read().is_empty());
        let mut known = HashSet::new();
        assert!(meta.note(&[7], &mut known, 5, None).unwrap());
        assert_eq!(meta.read()[&7].at, 5);
        fs::remove_dir_all(dir).unwrap();
    }
}

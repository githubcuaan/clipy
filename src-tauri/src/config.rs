//! Settings from `config.toml`, overridden by the older `CLIPY_*` variables.
//!
//! Precedence: environment variable, then config file, then built-in default.
//! A missing file is not an error. A file that does not parse is ignored as a
//! whole; a single invalid value falls back to its default. Either way the
//! problem is reported so the picker can show it.

use serde::Deserialize;
use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Shortcut {
    /// Ctrl+Shift+V for terminals, Ctrl+V for everything else.
    Auto,
    CtrlV,
    CtrlShiftV,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub autopaste: bool,
    /// Seconds between refocusing the target window and sending the shortcut.
    pub delay: f64,
    pub shortcut: Shortcut,
    /// Window classes treated as terminals in addition to the built-in list.
    pub terminal_classes: Vec<String>,
    /// Picker size as a fraction of the monitor, in (0, 1].
    pub monitor_ratio: f64,
    pub scheme_file: Option<PathBuf>,
    /// Read the text in screenshots with tesseract so search can find it.
    pub ocr: bool,
    /// Tesseract language codes joined with `+`, e.g. `eng+vie`.
    pub ocr_languages: String,
}

/// A configuration together with the problems found while reading it.
pub struct Loaded {
    pub config: Config,
    pub errors: Vec<String>,
}

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct File {
    paste: PasteFile,
    window: WindowFile,
    theme: ThemeFile,
    ocr: OcrFile,
}

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct PasteFile {
    autopaste: Option<bool>,
    delay: Option<f64>,
    shortcut: Option<Shortcut>,
    terminal_classes: Option<Vec<String>>,
}

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct WindowFile {
    monitor_ratio: Option<f64>,
}

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct ThemeFile {
    scheme_file: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct OcrFile {
    enabled: Option<bool>,
    languages: Option<String>,
}

/// `eng`, `eng+vie`, `chi_sim`: tesseract's codes joined with `+`.
fn valid_languages(value: &str) -> bool {
    !value.is_empty()
        && value.split('+').all(|code| {
            !code.is_empty() && code.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        })
}

fn valid_delay(value: f64) -> bool {
    value.is_finite() && (0.0..=30.0).contains(&value)
}

fn valid_ratio(value: f64) -> bool {
    value.is_finite() && value > 0.0 && value <= 1.0
}

/// The parse error's position and reason on one line, without the source excerpt.
fn summarize(error: &toml::de::Error) -> String {
    let text = error.to_string();
    let mut lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
    let first = lines.next().unwrap_or_default();
    match lines.next_back() {
        Some(reason) => format!("{first}: {reason}"),
        None => first.to_owned(),
    }
}

/// `~/x` becomes `$HOME/x`; anything else must already be absolute.
fn expand_path(value: &str, home: Option<&Path>) -> Option<PathBuf> {
    let path = match value.strip_prefix("~/") {
        Some(rest) => home?.join(rest),
        None => PathBuf::from(value),
    };
    path.is_absolute().then_some(path)
}

pub fn config_path() -> Option<PathBuf> {
    if let Some(path) = env::var_os("CLIPY_CONFIG") {
        return Some(PathBuf::from(path));
    }
    let base = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))?;
    Some(base.join("clipy/config.toml"))
}

fn default_scheme_file(var: &dyn Fn(&str) -> Option<String>) -> Option<PathBuf> {
    let state = var("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| var("HOME").map(|home| PathBuf::from(home).join(".local/state")))?;
    Some(state.join("caelestia/scheme.json"))
}

/// Build the configuration from the file text (if any) and an environment lookup.
fn resolve(text: Option<&str>, var: &dyn Fn(&str) -> Option<String>) -> Loaded {
    let mut errors = Vec::new();
    let file = match text.map(toml::from_str::<File>) {
        None => File::default(),
        Some(Ok(file)) => file,
        Some(Err(error)) => {
            errors.push(summarize(&error));
            File::default()
        }
    };
    let home = var("HOME").map(PathBuf::from);

    let mut config = Config {
        autopaste: file.paste.autopaste.unwrap_or(true),
        delay: 0.5,
        shortcut: file.paste.shortcut.unwrap_or(Shortcut::Auto),
        terminal_classes: file.paste.terminal_classes.unwrap_or_default(),
        monitor_ratio: 0.5,
        scheme_file: default_scheme_file(var),
        ocr: file.ocr.enabled.unwrap_or(false),
        ocr_languages: "eng".to_owned(),
    };
    match file.ocr.languages {
        Some(value) if valid_languages(&value) => config.ocr_languages = value,
        Some(value) => errors.push(format!(
            "ocr.languages = \"{value}\": use tesseract codes joined with +, e.g. \"eng+vie\""
        )),
        None => {}
    }
    match file.paste.delay {
        Some(value) if valid_delay(value) => config.delay = value,
        Some(value) => errors.push(format!("paste.delay = {value}: must be between 0 and 30")),
        None => {}
    }
    match file.window.monitor_ratio {
        Some(value) if valid_ratio(value) => config.monitor_ratio = value,
        Some(value) => errors.push(format!(
            "window.monitor_ratio = {value}: must be above 0 and at most 1"
        )),
        None => {}
    }
    if let Some(value) = file.theme.scheme_file {
        match expand_path(&value, home.as_deref()) {
            Some(path) => config.scheme_file = Some(path),
            None => errors.push(format!(
                "theme.scheme_file = \"{value}\": use an absolute path or ~/"
            )),
        }
    }

    // Environment variables keep working as before and win over the file.
    if let Some(value) = var("CLIPY_AUTOPASTE") {
        config.autopaste = value == "true";
    }
    if let Some(value) = var("CLIPY_AUTOPASTE_DELAY")
        .and_then(|value| value.parse::<f64>().ok())
        .filter(|value| valid_delay(*value))
    {
        config.delay = value;
    }
    if let Some(value) = var("CLIPY_PASTE_SHORTCUT") {
        config.shortcut = match value.as_str() {
            "ctrl-v" => Shortcut::CtrlV,
            "ctrl-shift-v" => Shortcut::CtrlShiftV,
            _ => Shortcut::Auto,
        };
    }
    if let Some(value) = var("CLIPY_TERMINAL_CLASSES") {
        config.terminal_classes = value
            .split(',')
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
            .collect();
    }
    if let Some(value) = var("CLIPY_MONITOR_RATIO")
        .and_then(|value| value.parse::<f64>().ok())
        .filter(|value| valid_ratio(*value))
    {
        config.monitor_ratio = value;
    }
    if let Some(value) = var("CLIPY_SCHEME_FILE") {
        config.scheme_file = Some(PathBuf::from(value));
    }
    if let Some(value) = var("CLIPY_OCR") {
        config.ocr = value == "true";
    }
    if let Some(value) = var("CLIPY_OCR_LANGUAGES").filter(|value| valid_languages(value)) {
        config.ocr_languages = value;
    }

    Loaded { config, errors }
}

/// Read the config file and environment. Cheap enough to call on every open.
pub fn load() -> Loaded {
    let path = config_path();
    let mut read_error = None;
    let text = path
        .as_deref()
        .and_then(|path| match fs::read_to_string(path) {
            Ok(text) => Some(text),
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => {
                read_error = Some(error.to_string());
                None
            }
        });
    let mut loaded = resolve(text.as_deref(), &|name| env::var(name).ok());
    loaded.errors.extend(read_error);
    if let Some(path) = path {
        for error in &mut loaded.errors {
            *error = format!("{}: {error}", path.display());
        }
    }
    loaded
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn resolve_with(text: Option<&str>, vars: &[(&str, &str)]) -> Loaded {
        let vars: HashMap<String, String> = vars
            .iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect();
        resolve(text, &|name| vars.get(name).cloned())
    }

    #[test]
    fn defaults_without_file_or_environment() {
        let loaded = resolve_with(None, &[("HOME", "/home/me")]);
        assert!(loaded.errors.is_empty());
        let config = loaded.config;
        assert!(config.autopaste);
        assert_eq!(config.delay, 0.5);
        assert_eq!(config.shortcut, Shortcut::Auto);
        assert!(config.terminal_classes.is_empty());
        assert_eq!(config.monitor_ratio, 0.5);
        assert_eq!(
            config.scheme_file,
            Some(PathBuf::from("/home/me/.local/state/caelestia/scheme.json"))
        );
        assert!(!config.ocr, "OCR is opt-in");
        assert_eq!(config.ocr_languages, "eng");
    }

    #[test]
    fn ocr_settings_from_file_and_environment() {
        let file = "[ocr]\nenabled = true\nlanguages = \"eng+vie\"\n";
        let loaded = resolve_with(Some(file), &[]);
        assert!(loaded.errors.is_empty(), "{:?}", loaded.errors);
        assert!(loaded.config.ocr);
        assert_eq!(loaded.config.ocr_languages, "eng+vie");

        let env = resolve_with(
            Some(file),
            &[("CLIPY_OCR", "false"), ("CLIPY_OCR_LANGUAGES", "deu")],
        );
        assert!(!env.config.ocr);
        assert_eq!(env.config.ocr_languages, "deu");

        let bad = resolve_with(Some("[ocr]\nlanguages = \"eng vie\"\n"), &[]);
        assert_eq!(bad.errors.len(), 1);
        assert_eq!(bad.config.ocr_languages, "eng");
    }

    #[test]
    fn example_config_parses_and_matches_the_defaults() {
        let home = [("HOME", "/home/me")];
        let example = resolve_with(Some(include_str!("../../examples/config.toml")), &home);
        assert!(example.errors.is_empty(), "{:?}", example.errors);
        assert_eq!(example.config, resolve_with(None, &home).config);
    }

    #[test]
    fn file_values_are_used() {
        let text = r#"
            [paste]
            autopaste = false
            delay = 1.5
            shortcut = "ctrl-shift-v"
            terminal_classes = ["MyTerm"]

            [window]
            monitor_ratio = 0.7

            [theme]
            scheme_file = "~/themes/scheme.json"
        "#;
        let loaded = resolve_with(Some(text), &[("HOME", "/home/me")]);
        assert!(loaded.errors.is_empty(), "{:?}", loaded.errors);
        let config = loaded.config;
        assert!(!config.autopaste);
        assert_eq!(config.delay, 1.5);
        assert_eq!(config.shortcut, Shortcut::CtrlShiftV);
        assert_eq!(config.terminal_classes, ["MyTerm"]);
        assert_eq!(config.monitor_ratio, 0.7);
        assert_eq!(
            config.scheme_file,
            Some(PathBuf::from("/home/me/themes/scheme.json"))
        );
    }

    #[test]
    fn environment_overrides_the_file() {
        let text = "[paste]\nautopaste = true\ndelay = 2\nterminal_classes = [\"A\"]\n";
        let loaded = resolve_with(
            Some(text),
            &[
                ("CLIPY_AUTOPASTE", "false"),
                ("CLIPY_AUTOPASTE_DELAY", "0.1"),
                ("CLIPY_PASTE_SHORTCUT", "ctrl-v"),
                ("CLIPY_TERMINAL_CLASSES", "B, C,"),
                ("CLIPY_MONITOR_RATIO", "0.9"),
                ("CLIPY_SCHEME_FILE", "/tmp/scheme.json"),
            ],
        );
        let config = loaded.config;
        assert!(!config.autopaste);
        assert_eq!(config.delay, 0.1);
        assert_eq!(config.shortcut, Shortcut::CtrlV);
        assert_eq!(config.terminal_classes, ["B", "C"]);
        assert_eq!(config.monitor_ratio, 0.9);
        assert_eq!(config.scheme_file, Some(PathBuf::from("/tmp/scheme.json")));
    }

    #[test]
    fn invalid_environment_values_are_ignored_as_before() {
        let loaded = resolve_with(
            Some("[paste]\ndelay = 2\n"),
            &[
                ("CLIPY_AUTOPASTE_DELAY", "soon"),
                ("CLIPY_MONITOR_RATIO", "3"),
            ],
        );
        assert_eq!(loaded.config.delay, 2.0);
        assert_eq!(loaded.config.monitor_ratio, 0.5);
        assert!(loaded.errors.is_empty());
    }

    #[test]
    fn syntax_errors_are_reported_and_the_file_is_ignored() {
        let loaded = resolve_with(Some("[paste]\nautopaste = false\ndelay = \n"), &[]);
        assert!(
            loaded.config.autopaste,
            "nothing from a broken file is used"
        );
        assert_eq!(loaded.errors.len(), 1);
        assert!(loaded.errors[0].contains("line 3"), "{}", loaded.errors[0]);
        assert!(!loaded.errors[0].contains('\n'));
    }

    #[test]
    fn unknown_keys_and_wrong_types_are_reported() {
        let unknown = resolve_with(Some("[paste]\nautopast = false\n"), &[]);
        assert_eq!(unknown.errors.len(), 1);
        assert!(
            unknown.errors[0].contains("autopast"),
            "{}",
            unknown.errors[0]
        );

        let shortcut = resolve_with(Some("[paste]\nshortcut = \"alt-v\"\n"), &[]);
        assert_eq!(shortcut.errors.len(), 1);
        assert_eq!(shortcut.config.shortcut, Shortcut::Auto);
    }

    #[test]
    fn load_reads_the_file_and_names_it_in_errors() {
        // The only test that touches the process environment.
        let dir = env::temp_dir().join(format!("clipy-config-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        env::set_var("CLIPY_CONFIG", &path);

        let missing = load();
        assert!(missing.errors.is_empty(), "a missing file is not an error");

        fs::write(
            &path,
            "[window]\nmonitor_ratio = 0.8\n[paste]\ndelay = -1\n",
        )
        .unwrap();
        let loaded = load();
        assert_eq!(loaded.config.monitor_ratio, 0.8);
        assert_eq!(loaded.errors.len(), 1);
        assert!(loaded.errors[0].starts_with(&format!("{}: paste.delay", path.display())));

        env::remove_var("CLIPY_CONFIG");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn out_of_range_values_fall_back_one_by_one() {
        let text = "[paste]\ndelay = 99\nautopaste = false\n[window]\nmonitor_ratio = 0\n[theme]\nscheme_file = \"themes/x.json\"\n";
        let loaded = resolve_with(Some(text), &[("HOME", "/home/me")]);
        assert_eq!(loaded.errors.len(), 3, "{:?}", loaded.errors);
        assert!(
            !loaded.config.autopaste,
            "valid values in the same file still apply"
        );
        assert_eq!(loaded.config.delay, 0.5);
        assert_eq!(loaded.config.monitor_ratio, 0.5);
        assert_eq!(
            loaded.config.scheme_file,
            Some(PathBuf::from("/home/me/.local/state/caelestia/scheme.json"))
        );
    }
}

use crate::{
    cliphist,
    config::{Config, Shortcut},
    process::run,
};
use std::{thread, time::Duration};

/// The window that had focus when the picker opened; pasting goes back to it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PasteTarget {
    pub address: String,
    pub class: String,
    pub pid: u32,
}

const CTRL_V: &[&str] = &["-M", "ctrl", "v", "-m", "ctrl"];
const CTRL_SHIFT_V: &[&str] = &[
    "-M", "ctrl", "-M", "shift", "v", "-m", "shift", "-m", "ctrl",
];

/// Window classes that paste with Ctrl+Shift+V.
const TERMINALS: &[&str] = &[
    "kitty",
    "alacritty",
    "io.alacritty.alacritty",
    "foot",
    "footclient",
    "wezterm",
    "org.wezfurlong.wezterm",
    "ghostty",
    "com.mitchellh.ghostty",
    "org.gnome.terminal",
    "gnome-terminal",
    "konsole",
    "org.kde.konsole",
    "xfce4-terminal",
    "tilix",
    "terminator",
    "xterm",
    "st",
    "urxvt",
    "rio",
    "com.system76.cosmicterm",
    "blackbox",
];

/// `wtype` arguments for the paste shortcut of a window class.
fn paste_args(class: &str, config: &Config) -> &'static [&'static str] {
    let is_terminal = || {
        TERMINALS
            .iter()
            .copied()
            .chain(config.terminal_classes.iter().map(String::as_str))
            .any(|name| class.eq_ignore_ascii_case(name))
    };
    match config.shortcut {
        Shortcut::CtrlV => CTRL_V,
        Shortcut::CtrlShiftV => CTRL_SHIFT_V,
        Shortcut::Auto if is_terminal() => CTRL_SHIFT_V,
        Shortcut::Auto => CTRL_V,
    }
}

/// Key labels shown in the paste bar for the shortcut `paste_args` would send.
pub fn paste_keys(class: &str, config: &Config) -> Vec<&'static str> {
    if paste_args(class, config).contains(&"shift") {
        vec!["Ctrl", "Shift", "V"]
    } else {
        vec!["Ctrl", "V"]
    }
}

fn target_from_json(output: &[u8], own_pid: u32) -> Option<PasteTarget> {
    let window: serde_json::Value = serde_json::from_slice(output).ok()?;
    let pid = u32::try_from(window["pid"].as_u64()?).ok()?;
    if pid == own_pid {
        return None;
    }
    let class = window["class"].as_str()?.trim().to_owned();
    let address = window["address"].as_str()?;
    // The address is embedded in a Hyprland Lua dispatcher; reject anything
    // other than the compositor's hexadecimal address format.
    let hex = address.strip_prefix("0x")?;
    if class.is_empty() || hex.is_empty() || !hex.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    Some(PasteTarget {
        address: address.to_owned(),
        class,
        pid,
    })
}

/// The focused Hyprland window, unless it belongs to clipy itself.
pub fn active_target() -> Option<PasteTarget> {
    target_from_json(
        &run("hyprctl", &["activewindow", "-j"], None).ok()?,
        std::process::id(),
    )
}

fn focus_target(target: &PasteTarget) -> bool {
    let dispatcher = format!("hl.dsp.focus({{ window = 'address:{}' }})", target.address);
    run("hyprctl", &["dispatch", &dispatcher], None).is_ok()
}

fn target_is_focused(target: &PasteTarget) -> bool {
    active_target().as_ref() == Some(target)
}

/// Refocus `target` and, if `send_shortcut` and autopaste are on, send its
/// paste shortcut. Runs in the background so the picker can hide immediately.
pub fn paste_into(target: PasteTarget, config: Config, send_shortcut: bool) {
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(50));
        if !focus_target(&target) || !send_shortcut || !config.autopaste {
            return;
        }
        thread::sleep(Duration::from_secs_f64(config.delay));
        // The user may have moved on during the delay; never type into another window.
        if !target_is_focused(&target) {
            return;
        }
        let _ = run("wtype", paste_args(&target.class, &config), None);
    });
}

/// Paste a multi-selection one payload at a time. The first payload is already
/// on the clipboard; the rest are copied just before their paste shortcut.
pub fn paste_items_into(
    target: PasteTarget,
    config: Config,
    items: Vec<(Vec<u8>, &'static str)>,
    send_shortcut: bool,
) {
    if items.is_empty() {
        return;
    }
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(50));
        if !focus_target(&target) || !send_shortcut || !config.autopaste {
            return;
        }
        thread::sleep(Duration::from_secs_f64(config.delay));
        if !target_is_focused(&target) {
            return;
        }
        for (index, (bytes, mime)) in items.iter().enumerate() {
            if index > 0 {
                // Give the target time to read the previous clipboard image
                // before replacing it with the next one.
                thread::sleep(Duration::from_millis(250));
                if !target_is_focused(&target) {
                    return;
                }
                if let Err(error) = cliphist::copy_to_clipboard(bytes, mime) {
                    eprintln!("clipy: {error}");
                    return;
                }
                // Let the new clipboard owner settle before sending the key.
                thread::sleep(Duration::from_millis(50));
            }
            if let Err(error) = run("wtype", paste_args(&target.class, &config), None) {
                eprintln!("clipy: {error}");
                return;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(shortcut: Shortcut, terminals: &[&str]) -> Config {
        Config {
            autopaste: true,
            delay: 0.5,
            shortcut,
            terminal_classes: terminals.iter().map(|name| name.to_string()).collect(),
            monitor_ratio: 0.5,
            scheme_file: None,
            ocr: false,
            ocr_languages: "eng".to_owned(),
        }
    }

    #[test]
    fn paste_shortcut_depends_on_target_application() {
        let auto = config(Shortcut::Auto, &[]);
        assert_eq!(paste_args("firefox", &auto), CTRL_V);
        assert_eq!(paste_args("kitty", &auto), CTRL_SHIFT_V);
        let custom = config(Shortcut::Auto, &["com.example.Terminal"]);
        assert_eq!(paste_args("com.example.terminal", &custom), CTRL_SHIFT_V);
        assert_eq!(paste_args("kitty", &config(Shortcut::CtrlV, &[])), CTRL_V);
        assert_eq!(
            paste_args("firefox", &config(Shortcut::CtrlShiftV, &[])),
            CTRL_SHIFT_V
        );
    }

    #[test]
    fn paste_keys_match_the_shortcut_that_will_be_sent() {
        let auto = config(Shortcut::Auto, &[]);
        assert_eq!(paste_keys("firefox", &auto), ["Ctrl", "V"]);
        assert_eq!(paste_keys("kitty", &auto), ["Ctrl", "Shift", "V"]);
        assert_eq!(
            paste_keys("kitty", &config(Shortcut::CtrlV, &[])),
            ["Ctrl", "V"]
        );
    }

    #[test]
    fn skips_paste_until_focus_leaves_clipy() {
        assert_eq!(
            target_from_json(br#"{"pid":42,"class":"clipy","address":"0x123"}"#, 42),
            None
        );
        assert_eq!(
            target_from_json(br#"{"pid":99,"class":"firefox","address":"0xabc"}"#, 42),
            Some(PasteTarget {
                address: "0xabc".into(),
                class: "firefox".into(),
                pid: 99
            })
        );
        assert_eq!(
            target_from_json(
                br#"{"pid":99,"class":"firefox","address":"0xabc';evil"}"#,
                42
            ),
            None
        );
    }
}

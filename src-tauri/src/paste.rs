use crate::process::run;
use std::{env, thread, time::Duration};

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
fn paste_args(class: &str, extra_terminals: &str, shortcut: &str) -> &'static [&'static str] {
    let terminal = TERMINALS
        .iter()
        .any(|name| class.eq_ignore_ascii_case(name))
        || extra_terminals
            .split(',')
            .any(|name| !name.trim().is_empty() && class.eq_ignore_ascii_case(name.trim()));

    match shortcut {
        "ctrl-v" => CTRL_V,
        "ctrl-shift-v" => CTRL_SHIFT_V,
        _ if terminal => CTRL_SHIFT_V,
        _ => CTRL_V,
    }
}

/// Key labels shown in the paste bar for the shortcut `paste_args` would send.
pub fn paste_keys(class: &str, extra_terminals: &str, shortcut: &str) -> Vec<&'static str> {
    if paste_args(class, extra_terminals, shortcut).contains(&"shift") {
        vec!["Ctrl", "Shift", "V"]
    } else {
        vec!["Ctrl", "V"]
    }
}

pub fn autopaste_enabled() -> bool {
    env::var("CLIPY_AUTOPASTE").unwrap_or_else(|_| "true".into()) == "true"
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

/// Refocus `target` and, if autopaste is on, send its paste shortcut.
/// Runs in the background so the picker can hide immediately.
pub fn paste_into(target: PasteTarget) {
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(50));
        if !focus_target(&target) || !autopaste_enabled() {
            return;
        }
        let delay = env::var("CLIPY_AUTOPASTE_DELAY")
            .ok()
            .and_then(|value| value.parse::<f64>().ok())
            .filter(|value| value.is_finite() && *value >= 0.0 && *value <= 30.0)
            .unwrap_or(0.5);
        thread::sleep(Duration::from_secs_f64(delay));
        // The user may have moved on during the delay; never type into another window.
        if !target_is_focused(&target) {
            return;
        }
        let terminals = env::var("CLIPY_TERMINAL_CLASSES").unwrap_or_default();
        let shortcut = env::var("CLIPY_PASTE_SHORTCUT").unwrap_or_else(|_| "auto".into());
        let _ = run(
            "wtype",
            paste_args(&target.class, &terminals, &shortcut),
            None,
        );
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paste_shortcut_depends_on_target_application() {
        assert_eq!(paste_args("firefox", "", "auto"), CTRL_V);
        assert_eq!(paste_args("kitty", "", "auto"), CTRL_SHIFT_V);
        assert_eq!(
            paste_args("com.example.Terminal", "com.example.Terminal", "auto"),
            CTRL_SHIFT_V
        );
        assert_eq!(paste_args("kitty", "", "ctrl-v"), CTRL_V);
        assert_eq!(paste_args("firefox", "", "ctrl-shift-v"), CTRL_SHIFT_V);
    }

    #[test]
    fn paste_keys_match_the_shortcut_that_will_be_sent() {
        assert_eq!(paste_keys("firefox", "", "auto"), ["Ctrl", "V"]);
        assert_eq!(paste_keys("kitty", "", "auto"), ["Ctrl", "Shift", "V"]);
        assert_eq!(paste_keys("kitty", "", "ctrl-v"), ["Ctrl", "V"]);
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

//! Quick actions on one entry (Ctrl-K), offered according to its content.
//!
//! `available` decides which actions make sense for the bytes of an entry;
//! `transform` computes the new text for the text actions. Actions that touch
//! files or other programs (save, open) are carried out by the caller.

use crate::preview;
use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Action {
    OpenUrl,
    CleanUrl,
    FormatJson,
    MinifyJson,
    Uppercase,
    Lowercase,
    SnakeCase,
    Trim,
    DropBlankLines,
    Base64Encode,
    Base64Decode,
    SaveImage,
    CopyImagePath,
    OpenImage,
}

impl Action {
    pub fn title(self) -> &'static str {
        match self {
            Action::OpenUrl => "Open in browser",
            Action::CleanUrl => "Remove tracking parameters",
            Action::FormatJson => "Format JSON",
            Action::MinifyJson => "Minify JSON",
            Action::Uppercase => "UPPERCASE",
            Action::Lowercase => "lowercase",
            Action::SnakeCase => "snake_case",
            Action::Trim => "Trim whitespace",
            Action::DropBlankLines => "Remove blank lines",
            Action::Base64Encode => "Base64 encode",
            Action::Base64Decode => "Base64 decode",
            Action::SaveImage => "Save to Pictures",
            Action::CopyImagePath => "Save and paste the file path",
            Action::OpenImage => "Open in image viewer",
        }
    }
}

/// Query parameters that only track where a link was shared.
fn is_tracking_param(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name.starts_with("utm_")
        || matches!(
            name.as_str(),
            "fbclid"
                | "gclid"
                | "gclsrc"
                | "dclid"
                | "msclkid"
                | "yclid"
                | "igshid"
                | "mc_cid"
                | "mc_eid"
                | "_hsenc"
                | "_hsmi"
        )
}

fn as_url(text: &str) -> Option<&str> {
    let text = text.trim();
    let is_url = (text.starts_with("http://") || text.starts_with("https://"))
        && text.len() > "https://".len()
        && !text.contains(char::is_whitespace);
    is_url.then_some(text)
}

/// The URL without tracking parameters (and without `?` if none remain).
pub fn clean_url(url: &str) -> String {
    let (rest, fragment) = match url.split_once('#') {
        Some((rest, fragment)) => (rest, Some(fragment)),
        None => (url, None),
    };
    let mut out = match rest.split_once('?') {
        Some((base, query)) => {
            let kept: Vec<&str> = query
                .split('&')
                .filter(|pair| !pair.is_empty())
                .filter(|pair| !is_tracking_param(pair.split('=').next().unwrap_or_default()))
                .collect();
            if kept.is_empty() {
                base.to_owned()
            } else {
                format!("{base}?{}", kept.join("&"))
            }
        }
        None => rest.to_owned(),
    };
    if let Some(fragment) = fragment {
        out.push('#');
        out.push_str(fragment);
    }
    out
}

fn as_json(text: &str) -> Option<serde_json::Value> {
    let trimmed = text.trim_start();
    if !(trimmed.starts_with('{') || trimmed.starts_with('[')) {
        return None;
    }
    serde_json::from_str(text).ok()
}

/// Text that is a whole base64 value decoding to readable UTF-8.
fn base64_text(text: &str) -> Option<String> {
    let compact: String = text.split_whitespace().collect();
    if compact.len() < 4 || !compact.len().is_multiple_of(4) {
        return None;
    }
    let bytes = STANDARD.decode(compact).ok()?;
    let decoded = String::from_utf8(bytes).ok()?;
    let readable = decoded
        .chars()
        .all(|c| !c.is_control() || matches!(c, '\n' | '\r' | '\t'));
    readable.then_some(decoded)
}

fn snake_case(text: &str) -> String {
    let mut words: Vec<String> = Vec::new();
    let mut word = String::new();
    let mut previous_lower = false;
    for c in text.chars() {
        if !c.is_alphanumeric() {
            if !word.is_empty() {
                words.push(std::mem::take(&mut word));
            }
            previous_lower = false;
            continue;
        }
        // camelCase and PascalCase boundaries start a new word.
        if c.is_uppercase() && previous_lower && !word.is_empty() {
            words.push(std::mem::take(&mut word));
        }
        word.extend(c.to_lowercase());
        previous_lower = c.is_lowercase() || c.is_numeric();
    }
    if !word.is_empty() {
        words.push(word);
    }
    words.join("_")
}

/// Actions that apply to these bytes, most specific first.
pub fn available(bytes: &[u8]) -> Vec<Action> {
    if preview::image_type(bytes).is_some() {
        return vec![Action::SaveImage, Action::CopyImagePath, Action::OpenImage];
    }
    let Ok(text) = std::str::from_utf8(bytes) else {
        return Vec::new();
    };
    let mut actions = Vec::new();
    if let Some(url) = as_url(text) {
        actions.push(Action::OpenUrl);
        if clean_url(url) != url {
            actions.push(Action::CleanUrl);
        }
    }
    if as_json(text).is_some() {
        actions.extend([Action::FormatJson, Action::MinifyJson]);
    }
    if base64_text(text).is_some() {
        actions.push(Action::Base64Decode);
    }
    actions.extend([
        Action::Uppercase,
        Action::Lowercase,
        Action::SnakeCase,
        Action::Trim,
        Action::DropBlankLines,
        Action::Base64Encode,
    ]);
    actions
}

/// The new text for a text action, or an error when it does not apply.
pub fn transform(action: Action, text: &str) -> Result<String, String> {
    let not_applicable = || format!("{} does not apply to this entry", action.title());
    Ok(match action {
        Action::CleanUrl => clean_url(as_url(text).ok_or_else(not_applicable)?),
        Action::FormatJson => {
            serde_json::to_string_pretty(&as_json(text).ok_or_else(not_applicable)?)
                .map_err(|error| error.to_string())?
        }
        Action::MinifyJson => serde_json::to_string(&as_json(text).ok_or_else(not_applicable)?)
            .map_err(|error| error.to_string())?,
        Action::Uppercase => text.to_uppercase(),
        Action::Lowercase => text.to_lowercase(),
        Action::SnakeCase => snake_case(text),
        Action::Trim => text
            .trim()
            .lines()
            .map(str::trim_end)
            .collect::<Vec<_>>()
            .join("\n"),
        Action::DropBlankLines => text
            .lines()
            .filter(|line| !line.trim().is_empty())
            .collect::<Vec<_>>()
            .join("\n"),
        Action::Base64Encode => STANDARD.encode(text),
        Action::Base64Decode => base64_text(text).ok_or_else(not_applicable)?,
        Action::OpenUrl | Action::SaveImage | Action::CopyImagePath | Action::OpenImage => {
            return Err(not_applicable())
        }
    })
}

/// The URL to open for `OpenUrl`.
pub fn url_of(text: &str) -> Option<&str> {
    as_url(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn actions_follow_the_content() {
        let png = b"\x89PNG\r\n\x1a\nrest";
        assert_eq!(
            available(png),
            [Action::SaveImage, Action::CopyImagePath, Action::OpenImage]
        );

        let url = available(b"https://example.com/a?id=1&utm_source=x");
        assert_eq!(&url[..2], [Action::OpenUrl, Action::CleanUrl]);
        let clean = available(b"https://example.com/a?id=1");
        assert_eq!(clean[0], Action::OpenUrl);
        assert!(!clean.contains(&Action::CleanUrl), "nothing to clean");

        let json = available(br#"{"a": [1, 2]}"#);
        assert_eq!(&json[..2], [Action::FormatJson, Action::MinifyJson]);
        assert!(!available(b"{ not json").contains(&Action::FormatJson));

        assert!(available(b"aGVsbG8gd29ybGQ=").contains(&Action::Base64Decode));
        assert!(!available(b"hello").contains(&Action::Base64Decode));
        assert!(available(b"hello").contains(&Action::Uppercase));
        assert!(
            available(&[0xff, 0xfe]).is_empty(),
            "binary data has no actions"
        );
    }

    #[test]
    fn urls_lose_only_tracking_parameters() {
        assert_eq!(
            clean_url("https://a.com/p?id=1&utm_source=x&UTM_medium=y&fbclid=z#top"),
            "https://a.com/p?id=1#top"
        );
        assert_eq!(
            clean_url("https://a.com/p?utm_source=x&gclid=1"),
            "https://a.com/p"
        );
        assert_eq!(
            clean_url("https://a.com/p?q=utm_x"),
            "https://a.com/p?q=utm_x"
        );
    }

    #[test]
    fn json_is_formatted_and_minified() {
        let text = r#"{"a":[1,2],"b":{"c":true}}"#;
        assert_eq!(
            transform(Action::FormatJson, text).unwrap(),
            "{\n  \"a\": [\n    1,\n    2\n  ],\n  \"b\": {\n    \"c\": true\n  }\n}"
        );
        assert_eq!(
            transform(Action::MinifyJson, "{ \"a\" : [ 1 , 2 ] }").unwrap(),
            r#"{"a":[1,2]}"#
        );
        assert!(transform(Action::FormatJson, "nope").is_err());
    }

    #[test]
    fn text_transforms() {
        assert_eq!(
            transform(Action::Uppercase, "Tiếng việt").unwrap(),
            "TIẾNG VIỆT"
        );
        assert_eq!(transform(Action::Lowercase, "ABC Đ").unwrap(), "abc đ");
        assert_eq!(
            transform(Action::SnakeCase, "parseVariantMaximum HTTPServer-v2").unwrap(),
            "parse_variant_maximum_httpserver_v2"
        );
        assert_eq!(
            transform(Action::Trim, "  \n  a  \n b \t\n\n").unwrap(),
            "a\n b"
        );
        assert_eq!(
            transform(Action::DropBlankLines, "a\n\n  \nb\n").unwrap(),
            "a\nb"
        );
    }

    #[test]
    fn base64_round_trip() {
        let encoded = transform(Action::Base64Encode, "xin chào").unwrap();
        assert_eq!(encoded, "eGluIGNow6Bv");
        assert_eq!(
            transform(Action::Base64Decode, &encoded).unwrap(),
            "xin chào"
        );
        assert!(transform(Action::Base64Decode, "not base64!").is_err());
    }

    #[test]
    fn file_and_program_actions_are_not_text_transforms() {
        assert!(transform(Action::OpenUrl, "https://a.com").is_err());
        assert!(transform(Action::SaveImage, "x").is_err());
    }
}

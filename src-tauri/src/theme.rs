use std::{collections::HashMap, path::Path};

/// Extract the six-digit hex entries of the "colours" object in a Caelestia scheme.
fn parse_scheme(bytes: &[u8]) -> HashMap<String, String> {
    let value: serde_json::Value = serde_json::from_slice(bytes).unwrap_or_default();
    value["colours"]
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(name, color)| {
            let hex = color.as_str()?.trim_start_matches('#');
            (hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit()))
                .then(|| (name.clone(), hex.to_ascii_lowercase()))
        })
        .collect()
}

/// Colours of the current scheme, or none when it is missing or unreadable.
pub fn scheme_colors(path: Option<&Path>) -> HashMap<String, String> {
    path.and_then(|path| std::fs::read(path).ok())
        .map(|bytes| parse_scheme(&bytes))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scheme_keeps_only_valid_hex_colours() {
        let colours = parse_scheme(
            br#"{"colours":{"primary":"9BD0CF","bad":"xyz","long":"1234567","num":5}}"#,
        );
        assert_eq!(colours.len(), 1);
        assert_eq!(colours["primary"], "9bd0cf");
        assert!(parse_scheme(b"not json").is_empty());
    }
}

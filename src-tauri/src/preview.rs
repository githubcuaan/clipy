use crate::highlight::{self, Token};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::Serialize;

/// Characters of text sent to the preview; counts still describe the whole entry.
const PREVIEW_CHARS: usize = 2000;

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Preview {
    Text {
        content: String,
        chars: usize,
        lines: usize,
    },
    Image {
        src: String,
    },
    Code {
        language: &'static str,
        tokens: Vec<Token>,
        chars: usize,
        lines: usize,
    },
}

pub fn image_type(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        Some("image/jpeg")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        Some("image/webp")
    } else if bytes.starts_with(b"BM") {
        Some("image/bmp")
    } else {
        None
    }
}

pub fn preview_bytes(bytes: &[u8]) -> Preview {
    if let Some(mime) = image_type(bytes) {
        return Preview::Image {
            src: format!("data:{mime};base64,{}", STANDARD.encode(bytes)),
        };
    }
    let full = String::from_utf8_lossy(bytes);
    let chars = full.chars().count();
    let lines = full.lines().count();
    let content: String = full.chars().take(PREVIEW_CHARS).collect();
    match highlight::highlight(&content) {
        Some((language, tokens)) => Preview::Code {
            language,
            tokens,
            chars,
            lines,
        },
        None => Preview::Text {
            content,
            chars,
            lines,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_image_formats_without_decoding_text_as_image() {
        assert_eq!(image_type(b"\x89PNG\r\n\x1a\nrest"), Some("image/png"));
        assert_eq!(image_type(b"\xff\xd8\xffrest"), Some("image/jpeg"));
        assert_eq!(image_type(b"GIF89arest"), Some("image/gif"));
        assert_eq!(image_type(b"RIFFabcdWEBPrest"), Some("image/webp"));
        assert_eq!(image_type(b"hello"), None);
    }

    #[test]
    fn code_preview_is_recognized_and_colored() {
        let preview = preview_bytes(b"fn main() { println!(\"hello\"); }");
        let value = serde_json::to_value(preview).unwrap();
        assert_eq!(value["kind"], "code");
        assert!(value["tokens"]
            .as_array()
            .unwrap()
            .iter()
            .any(|token| token["kind"] == "keyword" && token["text"] == "fn"));
    }

    #[test]
    fn code_detection_handles_common_snippets_without_coloring_prose() {
        for snippet in [
            "const value = 42;",
            "interface User { name: string }",
            "def greet(name):\n    print(name)",
            "{\"name\": \"clipy\"}",
            "#!/bin/bash\necho hello",
            "<div>hello</div>",
            ".card { color: red; }",
        ] {
            let value = serde_json::to_value(preview_bytes(snippet.as_bytes())).unwrap();
            assert_eq!(value["kind"], "code", "{snippet}");
        }
        let value = serde_json::to_value(preview_bytes(b"Please call me tomorrow.")).unwrap();
        assert_eq!(value["kind"], "text");
    }

    #[test]
    fn code_tokens_preserve_original_content_without_html() {
        let snippet = "<div onclick=\"alert('x')\">&</div>";
        let value = serde_json::to_value(preview_bytes(snippet.as_bytes())).unwrap();
        let tokens = value["tokens"].as_array().unwrap();
        let joined: String = tokens
            .iter()
            .map(|token| token["text"].as_str().unwrap())
            .collect();
        assert_eq!(joined, snippet);
    }

    #[test]
    fn preview_reports_size_of_the_whole_entry() {
        let bytes = "line\n".repeat(1000);
        let value = serde_json::to_value(preview_bytes(bytes.as_bytes())).unwrap();
        assert_eq!(value["lines"], 1000);
        assert_eq!(value["chars"], 5000);
    }
}

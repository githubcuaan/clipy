//! Turn an HTML clipboard entry into the text a browser would show.
//!
//! Entries are already copied as `text/plain`, so formatting never reaches the
//! target app. What "plain" adds is removing markup when the entry itself is
//! HTML source, as happens when a browser offers `text/html` to `cliphist`.

use std::borrow::Cow;

/// Tags that start a new line in rendered text.
const BLOCK_TAGS: &[&str] = &[
    "address",
    "article",
    "aside",
    "blockquote",
    "dd",
    "div",
    "dl",
    "dt",
    "footer",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "header",
    "hr",
    "li",
    "main",
    "nav",
    "ol",
    "p",
    "pre",
    "section",
    "table",
    "tr",
    "ul",
];

/// Tags whose content is never shown.
const HIDDEN_TAGS: &[&str] = &["head", "script", "style", "template", "title"];

fn looks_like_html(text: &str) -> bool {
    let text = text.trim_start();
    text.starts_with('<') && (text.contains("</") || text.contains("<br") || text.starts_with("<!"))
}

/// The entry without HTML markup, or unchanged when it is not HTML.
pub fn plain_text(text: &str) -> Cow<'_, str> {
    if looks_like_html(text) {
        Cow::Owned(strip_html(text))
    } else {
        Cow::Borrowed(text)
    }
}

fn tag_name(tag: &str) -> String {
    tag.trim_start_matches('/')
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_ascii_lowercase()
}

fn strip_html(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(start) = rest.find('<') {
        push_text(&mut out, &rest[..start]);
        rest = &rest[start..];
        if let Some(after) = rest.strip_prefix("<!--") {
            rest = after.find("-->").map_or("", |end| &after[end + 3..]);
            continue;
        }
        let Some(end) = rest.find('>') else {
            // A lone '<' is text, not a tag.
            push_text(&mut out, rest);
            rest = "";
            break;
        };
        let tag = &rest[1..end];
        rest = &rest[end + 1..];
        let name = tag_name(tag);
        if HIDDEN_TAGS.contains(&name.as_str()) && !tag.starts_with('/') {
            let close = format!("</{name}");
            rest = rest
                .to_ascii_lowercase()
                .find(&close)
                .and_then(|at| rest[at..].find('>').map(|gt| &rest[at + gt + 1..]))
                .unwrap_or("");
        } else if name == "br" {
            out.push('\n');
        } else if BLOCK_TAGS.contains(&name.as_str()) {
            // Adjacent blocks (`</li><li>`) share one line break.
            if !out.is_empty() && !out.ends_with('\n') {
                out.push('\n');
            }
        } else if matches!(name.as_str(), "td" | "th") && !tag.starts_with('/') {
            out.push('\t');
        }
    }
    push_text(&mut out, rest);
    tidy(&out)
}

/// Append a text node: decode entities and collapse whitespace like HTML does.
fn push_text(out: &mut String, text: &str) {
    let decoded = decode_entities(text);
    for (index, word) in decoded.split_ascii_whitespace().enumerate() {
        let at_boundary = out.is_empty() || out.ends_with(['\n', '\t', ' ']);
        if index > 0 || (!at_boundary && decoded.starts_with(|c: char| c.is_ascii_whitespace())) {
            out.push(' ');
        }
        out.push_str(word);
    }
    if decoded.ends_with(|c: char| c.is_ascii_whitespace()) && !decoded.trim().is_empty() {
        out.push(' ');
    }
}

fn decode_entities(text: &str) -> Cow<'_, str> {
    if !text.contains('&') {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('&') {
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        let entity = rest[1..]
            .find(';')
            .filter(|&end| end <= 10)
            .map(|end| &rest[1..=end]);
        let decoded = entity.and_then(|name| match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            _ => {
                let number = name.strip_prefix('#')?;
                let code = match number.strip_prefix(['x', 'X']) {
                    Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                    None => number.parse().ok()?,
                };
                char::from_u32(code)
            }
        });
        match (entity, decoded) {
            (Some(name), Some(c)) => {
                out.push(c);
                rest = &rest[name.len() + 2..];
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    Cow::Owned(out)
}

/// Trim every line and keep at most one blank line between paragraphs.
fn tidy(text: &str) -> String {
    let mut out = String::new();
    let mut blank = 0;
    for line in text.lines().map(|line| line.trim_matches([' ', '\t'])) {
        if line.trim().is_empty() {
            blank += 1;
            continue;
        }
        if !out.is_empty() {
            out.push_str(if blank > 0 { "\n\n" } else { "\n" });
        }
        out.push_str(line);
        blank = 0;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_that_is_not_html_is_left_alone() {
        for text in [
            "hello world",
            "  indented\n\tcode  ",
            "a < b && c > d",
            "x </ y",
        ] {
            assert!(
                matches!(plain_text(text), Cow::Borrowed(t) if t == text),
                "{text}"
            );
        }
    }

    #[test]
    fn markup_is_removed_and_blocks_become_lines() {
        let html = "<meta charset=\"utf-8\"><p>Hello <b>bold</b>\n  world</p><ul><li>one</li><li>two</li></ul>";
        assert_eq!(plain_text(html), "Hello bold world\none\ntwo");
    }

    #[test]
    fn entities_are_decoded() {
        assert_eq!(
            plain_text("<span>Tom &amp; Jerry &lt;3 &#39;x&#x27; &nbsp;&copy;</span>"),
            "Tom & Jerry <3 'x' &copy;"
        );
    }

    #[test]
    fn scripts_styles_and_comments_are_dropped() {
        let html =
            "<!-- note --><style>p{color:red}</style><div>shown<script>alert(1)</script></div>";
        assert_eq!(plain_text(html), "shown");
    }

    #[test]
    fn line_breaks_and_tables() {
        assert_eq!(plain_text("<div>a<br>b<br/>c</div>"), "a\nb\nc");
        assert_eq!(plain_text("<p>a</p><br><br><p>b</p>"), "a\n\nb");
        assert_eq!(
            plain_text("<table><tr><td>1</td><td>2</td></tr></table>"),
            "1\t2"
        );
    }
}

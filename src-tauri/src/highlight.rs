use serde::Serialize;
use tree_sitter_highlight::{HighlightConfiguration, HighlightEvent, Highlighter};

const NAMES: &[&str] = &[
    "attribute",
    "comment",
    "constant",
    "constant.builtin",
    "constructor",
    "function",
    "function.builtin",
    "keyword",
    "keyword.function",
    "keyword.operator",
    "module",
    "number",
    "operator",
    "property",
    "punctuation",
    "punctuation.bracket",
    "punctuation.delimiter",
    "string",
    "string.special",
    "tag",
    "type",
    "type.builtin",
    "variable",
    "variable.builtin",
    "variable.parameter",
];

#[derive(Serialize)]
pub struct Token {
    pub text: String,
    pub kind: Option<&'static str>,
}

#[derive(Clone, Copy)]
enum Language {
    Rust,
    JavaScript,
    TypeScript,
    Python,
    Json,
    Bash,
    Html,
    Css,
}

impl Language {
    fn detect(text: &str) -> Option<Self> {
        let code = text.trim_start();
        if (code.starts_with('{') || code.starts_with('['))
            && serde_json::from_str::<serde_json::Value>(code).is_ok()
        {
            Some(Self::Json)
        } else if code.starts_with("<!DOCTYPE")
            || code.starts_with("<html")
            || code.starts_with("<div")
            || code.starts_with("<span")
            || code.starts_with("<script")
            || code.starts_with("</")
        {
            Some(Self::Html)
        } else if code.starts_with("fn ")
            || code.starts_with("pub fn ")
            || code.starts_with("impl ")
            || code.contains("println!")
            || code.contains("let mut ")
            || code.contains("use std::")
        {
            Some(Self::Rust)
        } else if code.starts_with("interface ")
            || (code.starts_with("type ") && code.contains('='))
            || code.contains(": string")
            || code.contains(": number")
            || code.contains(" as const")
        {
            Some(Self::TypeScript)
        } else if code.starts_with("def ")
            || code.starts_with("from ") && code.contains(" import ")
            || code.starts_with("import ") && !code.contains(" from ")
            || code.contains("if __name__")
            || code.starts_with("print(")
        {
            Some(Self::Python)
        } else if code.starts_with("#!")
            || code.starts_with("echo ")
            || code.starts_with("export ")
            || code.starts_with("function ") && code.contains("() {")
        {
            Some(Self::Bash)
        } else if code.starts_with("const ")
            || code.starts_with("let ")
            || code.starts_with("function ")
            || code.starts_with("export ")
            || code.starts_with("import ")
            || code.contains("=>")
            || code.contains("console.log(")
        {
            Some(Self::JavaScript)
        } else if code.contains('{')
            && code.contains('}')
            && code.contains(':')
            && code.contains(';')
            && (code.starts_with('.') || code.starts_with('#'))
        {
            Some(Self::Css)
        } else {
            None
        }
    }

    fn config(self) -> Option<HighlightConfiguration> {
        let (name, language, highlights, injections, locals) = match self {
            Self::Rust => (
                "Rust",
                tree_sitter_rust::LANGUAGE.into(),
                tree_sitter_rust::HIGHLIGHTS_QUERY,
                tree_sitter_rust::INJECTIONS_QUERY,
                "",
            ),
            Self::JavaScript => (
                "JavaScript",
                tree_sitter_javascript::LANGUAGE.into(),
                tree_sitter_javascript::HIGHLIGHT_QUERY,
                tree_sitter_javascript::INJECTIONS_QUERY,
                tree_sitter_javascript::LOCALS_QUERY,
            ),
            Self::TypeScript => (
                "TypeScript",
                tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
                tree_sitter_typescript::HIGHLIGHTS_QUERY,
                "",
                tree_sitter_typescript::LOCALS_QUERY,
            ),
            Self::Python => (
                "Python",
                tree_sitter_python::LANGUAGE.into(),
                tree_sitter_python::HIGHLIGHTS_QUERY,
                "",
                "",
            ),
            Self::Json => (
                "JSON",
                tree_sitter_json::LANGUAGE.into(),
                tree_sitter_json::HIGHLIGHTS_QUERY,
                "",
                "",
            ),
            Self::Bash => (
                "Bash",
                tree_sitter_bash::LANGUAGE.into(),
                tree_sitter_bash::HIGHLIGHT_QUERY,
                "",
                "",
            ),
            Self::Html => (
                "HTML",
                tree_sitter_html::LANGUAGE.into(),
                tree_sitter_html::HIGHLIGHTS_QUERY,
                "",
                "",
            ),
            Self::Css => (
                "CSS",
                tree_sitter_css::LANGUAGE.into(),
                tree_sitter_css::HIGHLIGHTS_QUERY,
                "",
                "",
            ),
        };
        let mut config =
            HighlightConfiguration::new(language, name, highlights, injections, locals).ok()?;
        config.configure(NAMES);
        Some(config)
    }

    fn name(self) -> &'static str {
        match self {
            Self::Rust => "Rust",
            Self::JavaScript => "JavaScript",
            Self::TypeScript => "TypeScript",
            Self::Python => "Python",
            Self::Json => "JSON",
            Self::Bash => "Bash",
            Self::Html => "HTML",
            Self::Css => "CSS",
        }
    }
}

pub fn highlight(text: &str) -> Option<(&'static str, Vec<Token>)> {
    let language = Language::detect(text)?;
    let config = language.config()?;
    let mut highlighter = Highlighter::new();
    let events = highlighter
        .highlight(&config, text.as_bytes(), None, |_| None)
        .ok()?;
    let mut stack = Vec::new();
    let mut tokens = Vec::new();
    for event in events {
        match event.ok()? {
            HighlightEvent::HighlightStart(style) => {
                stack.push(NAMES[style.0].split('.').next().unwrap_or("variable"));
            }
            HighlightEvent::HighlightEnd => {
                stack.pop();
            }
            HighlightEvent::Source { start, end } => tokens.push(Token {
                text: text.get(start..end)?.to_owned(),
                kind: stack.last().copied(),
            }),
        }
    }
    Some((language.name(), tokens))
}

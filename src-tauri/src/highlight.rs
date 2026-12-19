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
    "boolean",
    "conditional",
    "field",
    "float",
    "label",
    "parameter",
    "storageclass",
    "text.literal",
    "text.reference",
    "text.title",
    "text.uri",
    "string.escape",
    "punctuation.special",
];

// Map a capture name to the CSS class suffix used by the web preview.
fn kind_of(name: &'static str) -> &'static str {
    match name {
        "boolean" | "float" => "number",
        "conditional" | "storageclass" | "text.title" => "keyword",
        "field" => "property",
        "parameter" => "variable",
        "label" => "constant",
        "text.literal" | "text.reference" | "text.uri" => "string",
        _ => name.split('.').next().unwrap_or("variable"),
    }
}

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
    Php,
    Java,
    Markdown,
    Go,
    C,
    Cpp,
    Yaml,
    Toml,
    Lua,
    Sql,
}

fn lines_of(code: &str) -> Vec<&str> {
    code.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect()
}

fn is_key(key: &str) -> bool {
    !key.is_empty()
        && key
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | '"' | '\'' | '/'))
}

fn looks_like_toml(code: &str) -> bool {
    let lines = lines_of(code);
    let is_header = |l: &&str| {
        let inner = l.trim_start_matches('[').trim_end_matches(']');
        l.starts_with('[') && l.ends_with(']') && is_key(inner) && !inner.is_empty()
    };
    if lines.first().is_some_and(is_header) {
        return lines
            .iter()
            .all(|l| is_header(l) || l.split_once('=').is_some_and(|(k, _)| is_key(k.trim())));
    }
    lines.len() >= 2
        && lines.iter().all(|l| {
            !l.ends_with(';')
                && l.split_once('=')
                    .is_some_and(|(k, v)| is_key(k.trim()) && !v.starts_with('='))
        })
}

fn looks_like_yaml(code: &str) -> bool {
    let trimmed = code.trim_start();
    let lines = lines_of(code.trim_start_matches("---"));
    if lines.is_empty()
        || lines
            .iter()
            .any(|l| l.ends_with(';') || l.contains('{') && !l.contains(": "))
    {
        return false;
    }
    let is_entry = |l: &&str| {
        let l = l.strip_prefix("- ").unwrap_or(l);
        match l.split_once(':') {
            Some((k, rest)) => is_key(k) && (rest.is_empty() || rest.starts_with(' ')),
            None => false,
        }
    };
    let is_item = |l: &&str| l.starts_with("- ");
    if trimmed.starts_with("---") {
        return lines.iter().all(|l| is_entry(l) || is_item(l));
    }
    lines.len() >= 2
        && lines.iter().any(is_entry)
        && lines.iter().all(|l| is_entry(l) || is_item(l))
}

fn looks_like_sql(code: &str) -> bool {
    let upper = code.trim_start().to_uppercase();
    [
        "SELECT ",
        "INSERT INTO ",
        "DELETE FROM ",
        "CREATE TABLE ",
        "CREATE INDEX ",
        "CREATE VIEW ",
        "ALTER TABLE ",
        "DROP TABLE ",
        "DROP INDEX ",
        "WITH ",
    ]
    .iter()
    .any(|p| upper.starts_with(p))
        || (upper.starts_with("UPDATE ") && upper.contains(" SET "))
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
        } else if code.starts_with("<?php") || code.starts_with("<?=") {
            Some(Self::Php)
        } else if looks_like_sql(code) {
            Some(Self::Sql)
        } else if code.starts_with("```")
            || code.lines().next().is_some_and(|l| {
                let hashes = l.chars().take_while(|&c| c == '#').count();
                (1..=6).contains(&hashes) && l[hashes..].starts_with(' ')
            })
        {
            Some(Self::Markdown)
        } else if code.starts_with("#include")
            || code.starts_with("#pragma")
            || code.starts_with("#define")
            || code.starts_with("#ifndef")
            || code.starts_with("#ifdef")
            || code.contains("int main(")
            || code.contains("std::cout")
        {
            let cpp = [
                "<iostream>",
                "<vector>",
                "<string>",
                "<map>",
                "<memory>",
                "std::",
                "template<",
                "template <",
                "namespace ",
                "nullptr",
                "class ",
            ]
            .iter()
            .any(|m| code.contains(m));
            Some(if cpp { Self::Cpp } else { Self::C })
        } else if code.starts_with("package ")
            && code
                .lines()
                .next()
                .is_some_and(|l| l.trim_end().ends_with(';'))
            || code.starts_with("import java.")
            || code.contains("public class ")
            || code.contains("public static void main")
            || code.contains("System.out.print")
            || code.starts_with("@Override")
        {
            Some(Self::Java)
        } else if code.starts_with("package ")
            || code.starts_with("func ")
            || code.contains("\nfunc ")
            || code.contains("fmt.Print")
        {
            Some(Self::Go)
        } else if looks_like_toml(code) {
            Some(Self::Toml)
        } else if looks_like_yaml(code) {
            Some(Self::Yaml)
        } else if code.starts_with("local ")
            || code.starts_with("require(")
            || code.starts_with("require \"")
            || code.contains("vim.")
            || (code.contains("function") && code.trim_end().ends_with("end"))
            || (code.contains(" then") && code.trim_end().ends_with("end"))
        {
            Some(Self::Lua)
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
            Self::Php => (
                "PHP",
                tree_sitter_php::LANGUAGE_PHP.into(),
                tree_sitter_php::HIGHLIGHTS_QUERY,
                "",
                "",
            ),
            Self::Java => (
                "Java",
                tree_sitter_java::LANGUAGE.into(),
                tree_sitter_java::HIGHLIGHTS_QUERY,
                "",
                "",
            ),
            Self::Markdown => (
                "Markdown",
                tree_sitter_md::LANGUAGE.into(),
                tree_sitter_md::HIGHLIGHT_QUERY_BLOCK,
                "",
                "",
            ),
            Self::Go => (
                "Go",
                tree_sitter_go::LANGUAGE.into(),
                tree_sitter_go::HIGHLIGHTS_QUERY,
                "",
                "",
            ),
            Self::C => (
                "C",
                tree_sitter_c::LANGUAGE.into(),
                tree_sitter_c::HIGHLIGHT_QUERY,
                "",
                "",
            ),
            Self::Cpp => (
                "C++",
                tree_sitter_cpp::LANGUAGE.into(),
                tree_sitter_cpp::HIGHLIGHT_QUERY,
                "",
                "",
            ),
            Self::Yaml => (
                "YAML",
                tree_sitter_yaml::LANGUAGE.into(),
                tree_sitter_yaml::HIGHLIGHTS_QUERY,
                "",
                "",
            ),
            Self::Toml => (
                "TOML",
                tree_sitter_toml_ng::LANGUAGE.into(),
                tree_sitter_toml_ng::HIGHLIGHTS_QUERY,
                "",
                "",
            ),
            Self::Lua => (
                "Lua",
                tree_sitter_lua::LANGUAGE.into(),
                tree_sitter_lua::HIGHLIGHTS_QUERY,
                "",
                tree_sitter_lua::LOCALS_QUERY,
            ),
            Self::Sql => (
                "SQL",
                tree_sitter_sequel::LANGUAGE.into(),
                tree_sitter_sequel::HIGHLIGHTS_QUERY,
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
            Self::Php => "PHP",
            Self::Java => "Java",
            Self::Markdown => "Markdown",
            Self::Go => "Go",
            Self::C => "C",
            Self::Cpp => "C++",
            Self::Yaml => "YAML",
            Self::Toml => "TOML",
            Self::Lua => "Lua",
            Self::Sql => "SQL",
        }
    }
}

/// Whether `text` looks like source code. Markdown counts as prose here: it is
/// highlighted in the preview, but most copied Markdown is text, not code.
pub fn is_code(text: &str) -> bool {
    Language::detect(text).is_some_and(|language| !matches!(language, Language::Markdown))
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
                stack.push(kind_of(NAMES[style.0]));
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

#[cfg(test)]
mod tests {
    use super::highlight;

    fn lang(text: &str) -> Option<&'static str> {
        highlight(text).map(|(name, _)| name)
    }

    #[test]
    fn detects_new_languages() {
        let cases = [
            ("<?php\necho 'hi';", "PHP"),
            ("public class A {\n  void f() {}\n}", "Java"),
            ("package com.x;\n\nimport java.util.List;", "Java"),
            ("# Title\n\n- item\n- **bold**", "Markdown"),
            (
                "package main\n\nfunc main() {\n\tfmt.Println(\"x\")\n}",
                "Go",
            ),
            ("#include <stdio.h>\nint main(void) { return 0; }", "C"),
            ("#include <iostream>\nint main() { std::cout << 1; }", "C++"),
            ("name: clipy\nversion: 1\nitems:\n  - a\n  - b", "YAML"),
            ("[package]\nname = \"clipy\"\nversion = \"0.1.0\"", "TOML"),
            ("local x = 1\nif x then\n  print(x)\nend", "Lua"),
            ("SELECT id, name FROM users WHERE id = 1;", "SQL"),
        ];
        for (code, expected) in cases {
            assert_eq!(lang(code), Some(expected), "{code}");
        }
    }

    #[test]
    fn keeps_existing_and_plain_text() {
        assert_eq!(lang("fn main() {}"), Some("Rust"));
        assert_eq!(lang("{\"a\": 1}"), Some("JSON"));
        assert_eq!(lang(".a { color: red; }"), Some("CSS"));
        assert_eq!(lang("Note: remember milk"), None);
        assert_eq!(lang("hello world"), None);
    }
}

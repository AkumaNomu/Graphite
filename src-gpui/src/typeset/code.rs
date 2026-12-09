use std::sync::OnceLock;

use syntect::easy::HighlightLines;
use syntect::highlighting::{Style, ThemeSet};
use syntect::parsing::SyntaxSet;

#[derive(Debug, Clone)]
pub struct HighlightedSpan {
    pub text: String,
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

#[derive(Debug, Clone)]
pub struct HighlightedLine {
    pub spans: Vec<HighlightedSpan>,
}

static SYNTAX_SET: OnceLock<SyntaxSet> = OnceLock::new();
static THEME_SET: OnceLock<ThemeSet> = OnceLock::new();

fn syntax_set() -> &'static SyntaxSet {
    SYNTAX_SET.get_or_init(SyntaxSet::load_defaults_newlines)
}

fn theme_set() -> &'static ThemeSet {
    THEME_SET.get_or_init(ThemeSet::load_defaults)
}

pub fn normalize_language_alias(lang: &str) -> &str {
    match lang.trim().to_ascii_lowercase().as_str() {
        "ts" | "tsx" | "mts" | "cts" => "js",
        "jsx" | "mjs" | "cjs" => "js",
        "py" | "py3" => "python",
        "sh" | "zsh" | "shell" => "bash",
        "yml" => "yaml",
        "rs" => "rust",
        "md" | "mdx" => "markdown",
        "c++" | "cxx" | "hpp" => "cpp",
        _ => lang.trim(),
    }
}

/// Highlights source code using `syntect` (pure-Rust regex engine).
/// Unknown languages fall back cleanly to plain monochrome lines.
pub fn highlight_code(language: &str, code: &str) -> Vec<HighlightedLine> {
    let ss = syntax_set();
    let ts = theme_set();
    let normalized = normalize_language_alias(language);
    let syntax = ss
        .find_syntax_by_token(normalized)
        .unwrap_or_else(|| ss.find_syntax_plain_text());
    let theme = ts
        .themes
        .get("base16-ocean.dark")
        .or_else(|| ts.themes.values().next());

    let Some(theme) = theme else {
        return plain_lines(code);
    };

    let mut highlighter = HighlightLines::new(syntax, theme);
    let mut lines = Vec::new();
    for line in syntect::util::LinesWithEndings::from(code) {
        match highlighter.highlight_line(line, ss) {
            Ok(ranges) => {
                let spans = ranges
                    .into_iter()
                    .map(|(style, text): (Style, &str)| HighlightedSpan {
                        text: text.trim_end_matches(&['\r', '\n'][..]).to_string(),
                        r: style.foreground.r,
                        g: style.foreground.g,
                        b: style.foreground.b,
                    })
                    .collect();
                lines.push(HighlightedLine { spans });
            }
            Err(_) => {
                lines.push(HighlightedLine {
                    spans: vec![HighlightedSpan {
                        text: line.trim_end_matches(&['\r', '\n'][..]).to_string(),
                        r: 242,
                        g: 242,
                        b: 242,
                    }],
                });
            }
        }
    }
    lines
}

fn plain_lines(code: &str) -> Vec<HighlightedLine> {
    code.lines()
        .map(|l| HighlightedLine {
            spans: vec![HighlightedSpan {
                text: l.to_string(),
                r: 242,
                g: 242,
                b: 242,
            }],
        })
        .collect()
}

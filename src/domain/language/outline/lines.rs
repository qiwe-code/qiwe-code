//! Extract headings, configuration keys and indentation-based declarations.
use super::{Item, Kind, Language, MAX_ITEMS, Position};
use regex::Regex;
use std::{path::Path, sync::LazyLock};

pub(super) fn parse(path: &Path, language: Option<Language>, source: &str) -> Vec<Item> {
    static DECL: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^(?:(?:public|private|protected|internal|static|export|async|abstract|final|open|override|sealed|partial|suspend)\s+)*(class|record|enum|interface|struct|module|object|trait|fun|func|def|function|sub|proc|fn|type|const|val|var|let)\s+([\w.$-]+)").unwrap()
    });
    static METHOD: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^(?:[\w<>\[\].:*&]+\s+)+([\w:~]+)\s*\([^;]*\)\s*(?:const\s*)?\{?\s*$").unwrap()
    });
    static SHELL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^([\w.-]+)\s*\(\s*\)").unwrap());
    let mut items = Vec::new();
    let mut stack = Vec::new();
    let mut fence = None;
    let md = language == Some(Language::Markdown)
        || path
            .file_name()
            .is_some_and(|v| v.eq_ignore_ascii_case("readme"));
    let mut lines = source.lines().enumerate().peekable();
    while let Some((n, raw)) = lines.next() {
        if items.len() >= MAX_ITEMS {
            break;
        }
        let s = raw.trim();
        if s.is_empty() {
            continue;
        }
        let indent = raw.len() - raw.trim_start().len();
        let (name, kind, rank) = if md {
            if let Some((marker, count)) = fence {
                if s.len() >= count && s.trim_matches(marker).is_empty() {
                    fence = None
                }
                continue;
            }
            if s.starts_with("~~~") || s.starts_with("```") {
                let marker = s.as_bytes()[0] as char;
                fence = Some((marker, s.len() - s.trim_start_matches(marker).len()));
                continue;
            }
            if indent >= 4 {
                continue;
            }
            let level = s.len() - s.trim_start_matches('#').len();
            if (1..=6).contains(&level) && s[level..].starts_with(char::is_whitespace) {
                (&s[level..], Kind::Section, level)
            } else if let Some((_, next)) = lines.peek()
                && !next.trim().is_empty()
                && next.trim().bytes().all(|b| b == b'=' || b == b'-')
                && next
                    .trim()
                    .trim_matches(next.trim().as_bytes()[0] as char)
                    .is_empty()
            {
                (
                    s,
                    Kind::Section,
                    if next.trim().starts_with('=') { 1 } else { 2 },
                )
            } else {
                continue;
            }
        } else if (s.starts_with('#') && language != Some(Language::Css))
            || s.starts_with(';')
            || s.starts_with("//")
        {
            continue;
        } else if language == Some(Language::Toml) && s.starts_with('[') {
            (s.trim_matches(['[', ']']), Kind::Section, 0)
        } else if matches!(language, Some(Language::Env | Language::Toml))
            && let Some((key, _)) = s.split_once('=')
        {
            (key.trim_start_matches("export "), Kind::Field, 1)
        } else if language == Some(Language::Yaml)
            && let Some((key, _)) = s.split_once(':')
        {
            (key.trim_start_matches("- "), Kind::Field, indent)
        } else if language == Some(Language::Css)
            && let Some((selector, _)) = s.split_once('{')
        {
            (selector, Kind::Section, indent)
        } else if let Some(c) = DECL.captures(s) {
            let kind = match &c[1] {
                "def" | "fun" | "func" | "function" | "sub" | "proc" | "fn" => Kind::Function,
                "var" | "const" | "let" | "val" => Kind::Value,
                _ => Kind::Type,
            };
            (c.get(2).unwrap().as_str(), kind, indent)
        } else if language == Some(Language::Shell)
            && let Some(c) = SHELL.captures(s)
        {
            (c.get(1).unwrap().as_str(), Kind::Function, indent)
        } else if language == Some(Language::Python)
            && let Some((key, _)) = s.split_once('=')
            && key.trim().chars().all(|v| v.is_alphanumeric() || v == '_')
        {
            (key, Kind::Field, indent)
        } else if language.is_none()
            && !s.starts_with("return ")
            && let Some(c) = METHOD.captures(s)
        {
            (c.get(1).unwrap().as_str(), Kind::Function, indent)
        } else {
            continue;
        };
        let name = name.trim();
        if name.is_empty() {
            continue;
        }
        while stack.last().is_some_and(|r| *r >= rank) {
            stack.pop();
        }
        let column = raw.find(name).unwrap_or(indent);
        items.push(Item {
            name: name.chars().take(150).collect(),
            kind,
            depth: stack.len(),
            position: Position {
                line: n as u32,
                character: raw[..column].encode_utf16().count() as u32,
            },
        });
        if stack.len() < 100 {
            stack.push(rank);
        }
    }
    items
}

//! Prepare search excerpts with the same colors as the source editor.

use crate::{
    domain::text_search::{Excerpt, Match},
    ui::{code, theme::Tone},
};
use std::{
    ops::Range,
    path::{Path, PathBuf},
};

#[derive(Debug)]
pub(crate) struct Snippet {
    pub colors: Vec<(String, Tone)>,
    pub matches: Vec<Range<usize>>,
}

impl Snippet {
    pub(crate) fn for_match(path: &Path, found: &Match) -> Self {
        let line = found.text.trim_end_matches('\r');
        let start = (found.byte_column - found.text_start).min(line.len());
        let end = (found.end_byte_column - found.text_start).min(line.len());
        let prefix = line[..start].trim_start();
        let indent = start - prefix.len();
        let excerpt_start = prefix
            .char_indices()
            .rev()
            .nth(24)
            .map_or(indent, |(index, _)| indent + index);
        let omitted = found.text_start > 0 || excerpt_start > indent;
        let source = &line[excerpt_start..];
        let mut colors = code::snippets::colored_line(&code::syntax_for(path), source);
        let marker = if omitted { "… " } else { "" };
        if omitted {
            colors.insert(0, (marker.to_owned(), crate::ui::theme::syntax::TEXT));
        }
        let offset = marker.len();
        let matches = (start < end)
            .then(|| start - excerpt_start + offset..end - excerpt_start + offset)
            .into_iter()
            .collect();
        Self { colors, matches }
    }
}

#[derive(Debug)]
pub(crate) struct Preview {
    pub path: PathBuf,
    pub selected_line: usize,
    pub first_line: usize,
    pub line_count: usize,
    pub code: Snippet,
}

impl Preview {
    pub(crate) fn new(
        path: PathBuf,
        selected_line: usize,
        excerpt: Excerpt,
        pattern: &regex::Regex,
    ) -> Self {
        let source = excerpt.source.strip_suffix('\n').unwrap_or(&excerpt.source);
        let colors = code::snippets::colored_line(&code::syntax_for(&path), source);
        Self {
            path,
            selected_line,
            first_line: excerpt.first_line,
            line_count: source.split('\n').count(),
            code: Snippet {
                colors,
                matches: pattern
                    .find_iter(source)
                    .filter(|found| !found.is_empty())
                    .take(1000)
                    .map(|found| found.range())
                    .collect(),
            },
        }
    }
}

#[cfg(test)]
mod tests;

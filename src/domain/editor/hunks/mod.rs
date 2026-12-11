//! Map Git changes to current editor lines, including deletion anchors at EOF.

use similar::{DiffTag, TextDiff};
use std::{ops::Range, time::Duration};

#[derive(Debug, Clone)]
pub(crate) struct Hunk {
    pub rows: Range<usize>,
    pub old: Range<usize>,
    pub new: Range<usize>,
}

pub(crate) fn compare(before: &str, after: &str) -> Vec<Hunk> {
    if before == after {
        return Vec::new();
    }
    let diff = TextDiff::configure()
        .timeout(Duration::from_millis(250))
        .diff_lines(before, after);
    let last = after.bytes().filter(|byte| *byte == b'\n').count();
    diff.ops()
        .iter()
        .filter(|op| op.tag() != DiffTag::Equal)
        .map(|op| {
            let new = op.new_range();
            let start = new.start.min(last);
            Hunk {
                old: op.old_range(),
                rows: start..new.end.max(start + 1),
                new,
            }
        })
        .collect()
}

/// Find byte offsets without changing line endings or adding a final newline.
pub(crate) fn line_bytes(text: &str, lines: Range<usize>) -> Option<Range<usize>> {
    let offset = |line: usize| {
        if line == 0 {
            return Some(0);
        }
        text.match_indices('\n')
            .nth(line - 1)
            .map(|(index, _)| index + 1)
            .or_else(|| (line == text.lines().count()).then_some(text.len()))
    };
    Some(offset(lines.start)?..offset(lines.end)?)
}

pub(crate) fn at(hunks: &[Hunk], row: usize) -> Option<usize> {
    let index = hunks.partition_point(|hunk| hunk.rows.end <= row);
    hunks.get(index)?.rows.contains(&row).then_some(index)
}

#[cfg(test)]
mod tests;

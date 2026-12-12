//! Share highlighted lines between unified and aligned, two-column comparisons.

use super::{Document, LineChange, LineInfo};
use crate::domain::changes::Source;
use similar::{ChangeTag, DiffTag, TextDiff};
use std::{
    ops::Range,
    time::{Duration, Instant},
};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum SpacePolicy {
    #[default]
    Exact,
    Trim,
    Ignore,
    IgnoreBlank,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Highlight {
    #[default]
    Words,
    Lines,
    Split,
    Characters,
    Off,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Options {
    pub spaces: SpacePolicy,
    pub highlight: Highlight,
}

pub(crate) const CENTER_SCROLL_ID: &str = "diff-center-scroll";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Side {
    Before,
    After,
}

impl Side {
    pub(crate) fn index(self) -> usize {
        match self {
            Self::Before => 0,
            Self::After => 1,
        }
    }

    pub(crate) fn scroll_id(self) -> &'static str {
        match self {
            Self::Before => "source-before",
            Self::After => "source-after",
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Cell {
    pub index: usize,
    pub number: usize,
    pub emphasis: Box<[Range<usize>]>,
}

#[derive(Debug, Clone)]
pub(crate) struct Pair {
    pub cells: [Option<Cell>; 2],
    pub change: Option<LineChange>,
}

#[derive(Debug, Clone)]
pub(crate) struct Hunk {
    pub start: usize,
    pub lengths: [usize; 2],
    pub source_starts: [usize; 2],
    pub change: LineChange,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Mark {
    pub rows: Range<usize>,
    pub change: LineChange,
}

pub(super) fn push_mark(marks: &mut Vec<Mark>, rows: Range<usize>, change: LineChange) {
    if rows.is_empty() {
        return;
    }
    if let Some(last) = marks.last_mut()
        && last.rows.end == rows.start
        && last.change == change
    {
        last.rows.end = rows.end;
    } else {
        marks.push(Mark { rows, change });
    }
}

impl Hunk {
    pub(crate) fn source_lines(&self, side: Side) -> Range<usize> {
        let index = side.index();
        let start = self.source_starts[index];
        start..start + self.lengths[index]
    }

    pub(crate) fn end(&self) -> usize {
        self.start + self.lengths[0].max(self.lengths[1])
    }
}

#[derive(Debug, Clone)]
pub(crate) struct OriginalLine {
    pub source: std::sync::Arc<str>,
    pub spans: std::sync::Arc<Vec<(String, super::Tone)>>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Comparison {
    pub options: Options,
    pub originals: std::collections::HashMap<usize, OriginalLine>,
    pub rows: Vec<Pair>,
    pub hunks: Vec<Hunk>,
    pub columns: [usize; 2],
    pub unified_marks: Vec<Mark>,
    unified_rows: Vec<(usize, Side)>,
    pub(crate) before_text: std::sync::Arc<String>,
    pub(crate) deleted: bool,
}

pub(crate) struct UnifiedLine<'a> {
    pub numbers: [Option<usize>; 2],
    pub change: Option<LineChange>,
    pub emphasis: &'a [Range<usize>],
}

impl Comparison {
    pub(super) fn after_line_at(&self, row: usize) -> usize {
        if self.options.spaces == SpacePolicy::IgnoreBlank {
            return self
                .rows
                .get(row..)
                .and_then(|rows| rows.iter().find_map(|pair| pair.cells[1].as_ref()))
                .map(|cell| cell.number - 1)
                .unwrap_or_else(|| {
                    self.rows
                        .iter()
                        .rev()
                        .find_map(|pair| pair.cells[1].as_ref())
                        .map_or(0, |cell| cell.number)
                });
        }
        let next = self.hunks.partition_point(|hunk| hunk.start <= row);
        if let Some(hunk) = next.checked_sub(1).map(|index| &self.hunks[index]) {
            let length = hunk.lengths[Side::After.index()];
            hunk.source_starts[Side::After.index()]
                + (row - hunk.start).min(length)
                + row.saturating_sub(hunk.end())
        } else {
            row
        }
    }

    pub(super) fn memory_bytes(&self) -> usize {
        self.originals
            .values()
            .map(|line| {
                line.source.len()
                    + line
                        .spans
                        .iter()
                        .map(|(text, _)| {
                            text.capacity() + std::mem::size_of::<(String, super::Tone)>()
                        })
                        .sum::<usize>()
            })
            .sum::<usize>()
            + self.before_text.capacity()
            + self.rows.capacity() * std::mem::size_of::<Pair>()
            + self
                .rows
                .iter()
                .flat_map(|pair| pair.cells.iter().flatten())
                .map(|cell| cell.emphasis.len() * std::mem::size_of::<Range<usize>>())
                .sum::<usize>()
            + self.hunks.capacity() * std::mem::size_of::<Hunk>()
            + self.unified_marks.capacity() * std::mem::size_of::<Mark>()
            + self.unified_rows.capacity() * std::mem::size_of::<(usize, Side)>()
    }

    pub(crate) fn cell(&self, side: Side, line: usize) -> Option<&Cell> {
        self.rows
            .iter()
            .filter_map(|row| row.cells[side.index()].as_ref())
            .find(|cell| cell.number == line)
    }

    pub(crate) fn hunk_at(&self, lane: super::selection::Lane, line: usize) -> Option<usize> {
        use super::selection::Lane;
        let pair = match lane {
            Lane::Unified => self.unified_rows.get(line)?.0,
            lane => {
                let side = if lane == Lane::Before {
                    Side::Before
                } else {
                    Side::After
                };
                self.rows.iter().position(|pair| {
                    pair.cells[side.index()]
                        .as_ref()
                        .is_some_and(|cell| cell.number == line + 1)
                })?
            }
        };
        let index = self.hunks.partition_point(|hunk| hunk.end() <= pair);
        (self.hunks.get(index)?.start <= pair).then_some(index)
    }

    pub(crate) fn unified_side(&self, index: usize) -> Option<(Side, usize)> {
        let (row, side) = *self.unified_rows.get(index)?;
        let cell = self.rows.get(row)?.cells[side.index()].as_ref()?;
        Some((side, cell.number))
    }

    pub(crate) fn unified_line(&self, index: usize) -> Option<UnifiedLine<'_>> {
        let &(row, side) = self.unified_rows.get(index)?;
        let pair = self.rows.get(row)?;
        let cell = pair.cells[side.index()].as_ref()?;
        Some(UnifiedLine {
            numbers: [0, 1].map(|side| {
                pair.cells[side]
                    .as_ref()
                    .filter(|cell| cell.index == index)
                    .map(|cell| cell.number)
            }),
            change: pair
                .change
                .filter(|_| self.options.highlight != Highlight::Off)
                .map(|change| {
                    if side == Side::After {
                        LineChange::Added
                    } else {
                        change
                    }
                }),
            emphasis: &cell.emphasis,
        })
    }

    fn indexed(mut self, line_count: usize) -> Self {
        self.unified_rows = vec![(0, Side::Before); line_count];
        for (row, pair) in self.rows.iter().enumerate() {
            for side in [Side::Before, Side::After] {
                if let Some(cell) = &pair.cells[side.index()] {
                    self.unified_rows[cell.index] = (row, side);
                }
            }
        }
        for index in 0..line_count {
            if let Some(change) = self.unified_line(index).and_then(|line| line.change) {
                push_mark(&mut self.unified_marks, index..index + 1, change);
            }
        }
        self
    }
}

pub(super) fn apply(
    document: Document,
    source: Source,
    extension: &str,
    include_equal: bool,
) -> Document {
    apply_options(
        document,
        source,
        extension,
        include_equal,
        Options::default(),
    )
}

pub(super) fn apply_options(
    mut document: Document,
    source: Source,
    extension: &str,
    include_equal: bool,
    options: Options,
) -> Document {
    document.fingerprint = Document::fingerprint(&source);
    document.comparison_failed = source.comparison_failed;
    if source.comparison_failed {
        return document;
    }
    if source.deleted {
        for info in &mut document.line_info {
            info.change = Some(LineChange::Removed);
        }
        document.change_counts[2] = document.lines.len();
        document.comparison = Some(
            Comparison {
                options,
                rows: (0..document.lines.len())
                    .map(|index| Pair {
                        cells: [Some(cell(index, index + 1)), None],
                        change: Some(LineChange::Removed),
                    })
                    .collect(),
                hunks: vec![Hunk {
                    start: 0,
                    source_starts: [0, 0],
                    lengths: [document.lines.len(), 0],
                    change: LineChange::Removed,
                }],
                columns: [document.columns, 0],
                deleted: true,
                before_text: std::sync::Arc::new(document.text.clone()),
                ..Default::default()
            }
            .indexed(document.lines.len()),
        );
        return document;
    }
    let Some(previous) = source
        .previous
        .filter(|previous| include_equal || previous != &document.text)
    else {
        return document;
    };
    let mut config = TextDiff::configure();
    config.timeout(Duration::from_millis(300));
    let ops = match options.spaces {
        SpacePolicy::Trim => {
            let left = previous.lines().map(str::trim).collect::<Vec<_>>();
            let right = document.text.lines().map(str::trim).collect::<Vec<_>>();
            config.diff_slices(&left, &right).ops().to_vec()
        }
        policy => {
            if policy != SpacePolicy::Exact {
                config.whitespace_mode(similar::WhitespaceMode::IgnoreAll);
            }
            config
                .diff_lines(previous.as_str(), document.text.as_str())
                .ops()
                .to_vec()
        }
    };
    let equal = ops
        .iter()
        .filter(|op| op.tag() == DiffTag::Equal)
        .map(|op| (op.new_range(), op.old_range()))
        .collect();
    let mut before = if options.spaces == SpacePolicy::Exact {
        Document::new_reusing(previous, extension, &document, Some(equal))
    } else {
        Document::new(previous, extension)
    };
    let ops = if options.spaces == SpacePolicy::IgnoreBlank {
        separate_blank_lines(ops, &before, &document)
    } else {
        ops
    };
    let mut comparison = Comparison {
        options,
        columns: [before.columns, document.columns],
        before_text: std::sync::Arc::new(std::mem::take(&mut before.text)),
        ..Default::default()
    };
    let unified_len = ops
        .iter()
        .map(|op| {
            op.new_range().len()
                + if matches!(op.tag(), DiffTag::Delete | DiffTag::Replace) {
                    op.old_range().len()
                } else {
                    0
                }
        })
        .sum();
    comparison.rows.reserve_exact(
        ops.iter()
            .map(|op| op.old_range().len().max(op.new_range().len()))
            .sum(),
    );
    let mut lines = Vec::with_capacity(unified_len);
    let mut source_lines = Vec::with_capacity(unified_len);
    let mut line_info = Vec::with_capacity(unified_len);
    let mut expanded_tabs = std::collections::HashMap::new();
    // One shared deadline bounds word highlighting across the whole document.
    let word_deadline = Instant::now() + Duration::from_millis(150);
    for op in &ops {
        let old = op.old_range();
        let new = op.new_range();
        let ignore_blank = options.spaces == SpacePolicy::IgnoreBlank
            && op.tag() != DiffTag::Equal
            && old
                .clone()
                .all(|i| before.source_lines[i].trim().is_empty())
            && new
                .clone()
                .all(|i| document.source_lines[i].trim().is_empty());
        let old_start = lines.len();
        if matches!(op.tag(), DiffTag::Delete | DiffTag::Replace) {
            for index in old.clone() {
                if let Some(text) = before.expanded_tabs.get(&index) {
                    expanded_tabs.insert(lines.len(), text.clone());
                }
                lines.push(before.lines[index].clone());
                source_lines.push(before.source_lines[index].clone());
                line_info.push(LineInfo {
                    number: index + 1,
                    change: (!ignore_blank).then_some(LineChange::Removed),
                });
            }
        }
        let new_start = lines.len();
        if options.spaces != SpacePolicy::Exact && op.tag() == DiffTag::Equal {
            for (offset, (a, b)) in old.clone().zip(new.clone()).enumerate() {
                if before.source_lines[a] != document.source_lines[b] {
                    comparison.originals.insert(
                        new_start + offset,
                        OriginalLine {
                            source: before.source_lines[a].clone(),
                            spans: before.lines[a].clone(),
                        },
                    );
                }
            }
        }
        for index in new.clone() {
            let change = match op.tag() {
                _ if ignore_blank => None,
                DiffTag::Insert => Some(LineChange::Added),
                DiffTag::Replace if index - new.start < old.len() => Some(LineChange::Modified),
                DiffTag::Replace => Some(LineChange::Added),
                _ => None,
            };
            if let Some(text) = document.expanded_tabs.get(&index) {
                expanded_tabs.insert(lines.len(), text.clone());
            }
            lines.push(document.lines[index].clone());
            source_lines.push(document.source_lines[index].clone());
            line_info.push(LineInfo {
                number: index + 1,
                change,
            });
        }
        let change = match op.tag() {
            _ if ignore_blank => None,
            DiffTag::Equal => None,
            DiffTag::Insert => Some(LineChange::Added),
            DiffTag::Delete => Some(LineChange::Removed),
            DiffTag::Replace => Some(LineChange::Modified),
        };
        if let Some(change) = change {
            if options.highlight == Highlight::Split {
                for offset in 0..old.len().max(new.len()) {
                    comparison.hunks.push(Hunk {
                        start: comparison.rows.len() + offset,
                        source_starts: [
                            old.start + offset.min(old.len()),
                            new.start + offset.min(new.len()),
                        ],
                        lengths: [
                            usize::from(offset < old.len()),
                            usize::from(offset < new.len()),
                        ],
                        change: if offset >= old.len() {
                            LineChange::Added
                        } else if offset >= new.len() {
                            LineChange::Removed
                        } else {
                            change
                        },
                    });
                }
            } else {
                comparison.hunks.push(Hunk {
                    start: comparison.rows.len(),
                    source_starts: [old.start, new.start],
                    lengths: [old.len(), new.len()],
                    change,
                });
            }
        }
        for offset in 0..old.len().max(new.len()) {
            let mut left = (offset < old.len()).then(|| {
                cell(
                    if op.tag() == DiffTag::Equal {
                        new_start + offset
                    } else {
                        old_start + offset
                    },
                    old.start + offset + 1,
                )
            });
            let mut right =
                (offset < new.len()).then(|| cell(new_start + offset, new.start + offset + 1));
            if change == Some(LineChange::Modified)
                && let (Some(left), Some(right)) = (&mut left, &mut right)
                && !matches!(options.highlight, Highlight::Lines | Highlight::Off)
                && Instant::now() < word_deadline
            {
                let old: String = lines[left.index]
                    .iter()
                    .map(|(text, _)| text.as_str())
                    .collect();
                let new: String = lines[right.index]
                    .iter()
                    .map(|(text, _)| text.as_str())
                    .collect();
                let [removed, added] = emphasis(&old, &new, word_deadline, options.highlight);
                left.emphasis = removed.into_boxed_slice();
                right.emphasis = added.into_boxed_slice();
            }
            comparison.rows.push(Pair {
                cells: [left, right],
                change,
            });
        }
    }
    document.columns = document.columns.max(before.columns);
    document.expanded_tabs = expanded_tabs;
    document.syntax = None;
    document.lines = lines;
    document.source_lines = source_lines;
    document.line_info = line_info;
    for info in &document.line_info {
        if let Some(change) = info.change {
            document.change_counts[match change {
                LineChange::Added => 0,
                LineChange::Modified => 1,
                LineChange::Removed => 2,
            }] += 1;
        }
    }
    document.comparison = Some(comparison.indexed(document.lines.len()));
    document
}

// Preserve both sets of line numbers when a blank run touches a real change.
fn separate_blank_lines(
    ops: Vec<similar::DiffOp>,
    before: &Document,
    after: &Document,
) -> Vec<similar::DiffOp> {
    use similar::DiffOp;
    let mut result = Vec::with_capacity(ops.len());
    for op in ops {
        if op.tag() == DiffTag::Equal {
            result.push(op);
            continue;
        }
        let mut old = op.old_range();
        let mut new = op.new_range();
        while !old.is_empty() || !new.is_empty() {
            let old_index = old.start;
            let new_index = new.start;
            let blank = (!old.is_empty() && before.source_lines[old.start].trim().is_empty())
                || (!new.is_empty() && after.source_lines[new.start].trim().is_empty());
            while !old.is_empty() && before.source_lines[old.start].trim().is_empty() == blank {
                old.start += 1;
            }
            while !new.is_empty() && after.source_lines[new.start].trim().is_empty() == blank {
                new.start += 1;
            }
            let old_len = old.start - old_index;
            let new_len = new.start - new_index;
            result.push(match (old_len, new_len) {
                (0, _) => DiffOp::Insert {
                    old_index,
                    new_index,
                    new_len,
                },
                (_, 0) => DiffOp::Delete {
                    old_index,
                    new_index,
                    old_len,
                },
                _ if blank && old_len == new_len => DiffOp::Equal {
                    old_index,
                    new_index,
                    len: old_len,
                },
                _ => DiffOp::Replace {
                    old_index,
                    new_index,
                    old_len,
                    new_len,
                },
            });
        }
    }
    result
}

fn cell(index: usize, number: usize) -> Cell {
    Cell {
        index,
        number,
        emphasis: Box::default(),
    }
}

fn emphasis(
    before: &str,
    after: &str,
    deadline: Instant,
    highlight: Highlight,
) -> [Vec<Range<usize>>; 2] {
    let mut result = [Vec::new(), Vec::new()];
    // Very long lines retain the complete line highlight without tokenizing them.
    if before.len().max(after.len()) > 8192 {
        return result;
    }
    let mut config = TextDiff::configure();
    config.deadline(deadline);
    let diff = if highlight == Highlight::Characters {
        config.diff_chars(before, after)
    } else {
        config.diff_words(before, after)
    };
    let mut offsets = [0, 0];
    for change in diff.iter_all_changes() {
        let length = change.value().len();
        match change.tag() {
            ChangeTag::Equal => {
                offsets[0] += length;
                offsets[1] += length;
            }
            ChangeTag::Delete => {
                result[0].push(offsets[0]..offsets[0] + length);
                offsets[0] += length;
            }
            ChangeTag::Insert => {
                result[1].push(offsets[1]..offsets[1] + length);
                offsets[1] += length;
            }
        }
    }
    result
}

#[cfg(test)]
mod tests;

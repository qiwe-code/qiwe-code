//! Resolve only intact Git blocks whose two edits are independent.
use similar::{DiffTag, TextDiff};
use std::{ops::Range, time::Duration};

const BUDGET: Duration = Duration::from_millis(150);

// Map complete lines back to the ancestor. Reject insertions and ambiguous replacements.
struct Side<'a> {
    lines: Vec<&'a str>,
    ancestor: Vec<Option<usize>>,
}

impl<'a> Side<'a> {
    fn new(base: &[&str], text: &'a str) -> Self {
        let lines = text.lines().collect::<Vec<_>>();
        let mut ancestor = vec![None; lines.len()];
        for op in TextDiff::configure()
            .timeout(BUDGET)
            .diff_slices(base, &lines)
            .ops()
        {
            if op.old_range().len() == op.new_range().len() {
                for (old, new) in op.old_range().zip(op.new_range()) {
                    ancestor[new] = Some(old);
                }
            }
        }
        Self { lines, ancestor }
    }

    fn locate(&self, block: &[&str]) -> Option<Range<usize>> {
        let mut hits = self
            .lines
            .windows(block.len())
            .enumerate()
            .filter(|(_, lines)| *lines == block);
        let (offset, _) = hits.next()?;
        let start = self.ancestor[offset]?;
        let range = start..start + block.len();
        (hits.next().is_none()
            && self.ancestor[offset..offset + block.len()]
                .iter()
                .copied()
                .eq(range.clone().map(Some)))
        .then_some(range)
    }
}

// Keep each identifier and number atomic, including non-ASCII letters.
fn tokens(line: &str) -> Vec<&str> {
    let mut tokens = Vec::new();
    let mut start = 0;
    let mut word = false;
    for (i, c) in line.char_indices() {
        let next = c.is_alphanumeric() || matches!(c, '_' | '$');
        if i > 0 && !(word && next) {
            tokens.push(&line[start..i]);
            start = i;
        }
        word = next;
    }
    tokens.push(&line[start..]);
    tokens
}

fn merge_line(base: &str, left: &str, right: &str) -> Option<String> {
    if left == right || right == base {
        return Some(left.into());
    }
    if left == base {
        return Some(right.into());
    }
    if base.len().max(left.len()).max(right.len()) > 4096 {
        return None;
    }
    let original = tokens(base);
    let mut edits = Vec::new();
    for side in [left, right] {
        let changed = tokens(side);
        for op in TextDiff::configure()
            .timeout(Duration::from_millis(10))
            .diff_slices(&original, &changed)
            .ops()
        {
            if op.tag() != DiffTag::Equal {
                edits.push((op.old_range(), changed[op.new_range()].concat()));
            }
        }
    }
    edits.sort_by_key(|(range, _)| range.start);
    edits.dedup();
    // Require an unchanged token between edits, including insertion points.
    if edits
        .windows(2)
        .any(|pair| pair[0].0.end >= pair[1].0.start)
    {
        return None;
    }
    let mut result = String::new();
    let mut cursor = 0;
    for (range, replacement) in edits {
        result.push_str(&original[cursor..range.start].concat());
        result.push_str(&replacement);
        cursor = range.end;
    }
    result.push_str(&original[cursor..].concat());
    Some(result)
}

fn marker(line: &str) -> Option<char> {
    let line = line.trim_end_matches(['\r', '\n']);
    match line.split_once(' ').map_or(line, |(prefix, _)| prefix) {
        "<<<<<<<" => Some('<'),
        "|||||||" => Some('|'),
        "=======" if line == "=======" => Some('='),
        ">>>>>>>" => Some('>'),
        _ => None,
    }
}

pub(crate) fn resolve(text: &str, [base, ours, theirs]: &[String; 3]) -> Option<String> {
    let lines = text.split_inclusive('\n').collect::<Vec<_>>();
    let markers = lines
        .iter()
        .enumerate()
        .filter_map(|(i, line)| marker(line).map(|kind| (kind, i)))
        .collect::<Vec<_>>();
    if markers.is_empty() || markers.len() > 512 {
        return None;
    }
    let final_newlines = [ours.ends_with('\n'), theirs.ends_with('\n')];
    let base = base.lines().collect::<Vec<_>>();
    let ours = Side::new(&base, ours);
    let theirs = Side::new(&base, theirs);
    let mut output = String::new();
    let mut cursor = 0;
    let mut rest = markers.as_slice();
    let started = std::time::Instant::now();
    while !rest.is_empty() {
        let (start, ancestor, separator, end, tail) = match rest {
            [('<', a), ('|', b), ('=', c), ('>', d), tail @ ..] => (*a, Some(*b), *c, *d, tail),
            [('<', a), ('=', c), ('>', d), tail @ ..] => (*a, None, *c, *d, tail),
            _ => return None,
        };
        rest = tail;
        let block = |range: Range<usize>| {
            lines[range]
                .iter()
                .map(|s| s.trim_end_matches(['\r', '\n']))
                .collect::<Vec<_>>()
        };
        let left = block(start + 1..ancestor.unwrap_or(separator));
        let right = block(separator + 1..end);
        if left.is_empty()
            || left.len() != right.len()
            || left.len() > 256
            || started.elapsed() > BUDGET
        {
            continue;
        }
        let Some(range) = ours.locate(&left) else {
            continue;
        };
        if theirs.locate(&right) != Some(range.clone())
            || ancestor.is_some_and(|b| block(b + 1..separator) != base[range.clone()])
        {
            continue;
        }
        let at_end = end + 1 == lines.len();
        if at_end && final_newlines[0] != final_newlines[1] {
            continue;
        }
        let mut merged = String::new();
        for (i, old) in base[range].iter().enumerate() {
            if started.elapsed() > BUDGET {
                break;
            }
            let Some(line) = merge_line(old, left[i], right[i]) else {
                break;
            };
            let source = lines[start + 1 + i];
            merged.push_str(&line);
            if !at_end || i + 1 != left.len() || final_newlines[0] {
                merged.push_str(&source[left[i].len()..]);
            }
            if i + 1 == left.len() {
                output.extend(lines[cursor..start].iter().copied());
                output.push_str(&merged);
                cursor = end + 1;
            }
        }
    }
    if cursor == 0 {
        return None;
    }
    output.extend(lines[cursor..].iter().copied());
    Some(output)
}

#[cfg(test)]
mod tests;

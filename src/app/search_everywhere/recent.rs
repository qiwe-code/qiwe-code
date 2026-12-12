//! Keep short, project-scoped excerpts in memory for keyboard navigation.
use super::{App, Dialog, Row, Scope, Workspace, search};
use crate::domain::language::Position;
use std::{
    collections::{BTreeSet, VecDeque},
    path::PathBuf,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Visit {
    root: PathBuf,
    pub path: PathBuf,
    pub position: Position,
    pub first: usize,
    pub lines: Vec<String>,
    edited: bool,
}

impl App {
    pub(in crate::app) fn remember_visit(&mut self) {
        let Some(tab) = self.active_preview() else {
            return;
        };
        let Some((root, path)) = tab.working_paths() else {
            return;
        };
        if tab.loading
            || tab.error.is_some()
            || tab.working_comparison()
            || self.workspace.directory().map(PathBuf::as_path) != Some(root)
        {
            return;
        }
        let mut position = Position {
            line: 0,
            character: 0,
        };
        let mut first = 0;
        let mut lines = Vec::new();
        if let Some(buffer) = &tab.editor {
            let cursor = buffer.content.cursor().position;
            position.line = cursor.line as u32;
            first = cursor.line.saturating_sub(2);
            for index in first..first + 5 {
                let Some(line) = buffer.content.line(index) else {
                    break;
                };
                if index == cursor.line {
                    position.character = line
                        .text
                        .get(..cursor.column)
                        .unwrap_or_default()
                        .encode_utf16()
                        .count() as u32;
                }
                lines.push(line.text.chars().take(180).collect());
            }
        } else if let Some(doc) = &tab.document {
            lines = doc
                .text
                .lines()
                .take(5)
                .map(|l| l.chars().take(180).collect())
                .collect();
        }
        let mut visit = Visit {
            root: root.into(),
            path: path.into(),
            position,
            first,
            lines,
            edited: tab.last_edit_line == Some(position.line as usize),
        };
        let history = &mut self.search_everywhere.visits;
        history.retain(|v| {
            let same =
                v.root == visit.root && v.path == visit.path && v.position.line == position.line;
            if same {
                visit.edited |= v.edited;
            }
            !same
        });
        history.push_front(visit);
        history.truncate(80);
    }
}

pub(super) fn populate(dialog: &mut Dialog, workspace: &Workspace, visits: &VecDeque<Visit>) {
    let matches =
        |name: &str| dialog.query.is_empty() || search::score(&dialog.query, name).is_some();
    let mut rows = Vec::new();
    dialog.selection = 0;
    match dialog.scope {
        Scope::Navigation(None) => {
            for (index, space) in workspace.spaces.iter().enumerate() {
                if matches(&space.name) {
                    if Some(index) == workspace.selected_space {
                        dialog.selection = rows.len();
                    }
                    rows.push(Row::Space(index));
                }
            }
        }
        Scope::Navigation(Some(space)) => {
            if let Some(group) = workspace.spaces.get(space) {
                for (project, item) in group.projects.iter().enumerate() {
                    if matches(&item.name) {
                        if Some(space) == workspace.selected_space
                            && Some(project) == workspace.selected_project
                        {
                            dialog.selection = rows.len();
                        }
                        rows.push(Row::Project { space, project });
                    }
                }
            }
        }
        Scope::Recent | Scope::Locations(_) => {
            let mut seen = BTreeSet::new();
            for visit in visits {
                if Some(&visit.root) != workspace.directory() {
                    continue;
                }
                let relative = visit.path.strip_prefix(&visit.root).unwrap_or(&visit.path);
                let name = relative.file_name().unwrap_or_default().to_string_lossy();
                if dialog.scope == Scope::Recent {
                    if seen.insert(&visit.path) && matches(&relative.to_string_lossy()) {
                        rows.push(Row::File {
                            name: name.into_owned(),
                            directory: relative
                                .parent()
                                .unwrap_or(std::path::Path::new(""))
                                .display()
                                .to_string(),
                            path: visit.path.clone(),
                        });
                    }
                } else if (visit.edited || dialog.scope == Scope::Locations(false))
                    && !visit.lines.is_empty()
                    && (matches(&relative.to_string_lossy())
                        || visit.lines.iter().any(|line| matches(line)))
                {
                    rows.push(Row::Visit(visit.clone()));
                }
            }
        }
        _ => {}
    }
    dialog.rows = rows;
}

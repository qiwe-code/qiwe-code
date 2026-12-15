//! Search project files and switch projects from one keyboard-driven popup.

use super::{App, Message, Navigation};
use crate::domain::shortcuts::Command;
use crate::{
    domain::{search, search::FileCandidate, workspace::Workspace},
    ui::theme,
};
use iced::{Task, widget::operation};
use std::path::PathBuf;

#[cfg(test)]
mod tests;

mod actions;
pub(crate) use actions::WorkspaceAction;
mod recent;
pub(crate) use recent::Visit;

pub(crate) const INPUT_ID: &str = "search-everywhere-input";
pub(crate) const RESULTS_ID: &str = "search-everywhere-results";

pub(crate) fn row_id(index: usize) -> iced::widget::Id {
    format!("search-everywhere-row-{index}").into()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Scope {
    #[default]
    All,
    Files,
    Projects,
    Actions,
    FileSymbols,
    ProjectSymbols,
    Recent,
    Locations(bool),
    Navigation(Option<usize>),
}

impl Scope {
    pub(crate) const SEARCH_TABS: [Self; 6] = [
        Self::All,
        Self::Files,
        Self::Projects,
        Self::FileSymbols,
        Self::ProjectSymbols,
        Self::Actions,
    ];

    fn next(self, reverse: bool) -> Self {
        if let Some(index) = Self::SEARCH_TABS.iter().position(|scope| *scope == self) {
            let count = Self::SEARCH_TABS.len();
            return Self::SEARCH_TABS[(index + if reverse { count - 1 } else { 1 }) % count];
        }
        match self {
            Self::Recent => Self::Locations(false),
            Self::Locations(_) => Self::Recent,
            _ => Self::Navigation(None),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Row {
    Visit(Visit),
    Space(usize),
    Command(Command),
    Workspace(WorkspaceAction),
    ExpandMacro,
    CommitEditor,

    ProjectCommand(crate::domain::debugger::ProjectAction),
    Symbol(crate::domain::language::symbols::Symbol),
    File {
        name: String,
        directory: String,
        path: PathBuf,
    },
    Project {
        space: usize,
        project: usize,
    },
}

pub(crate) struct Dialog {
    pub scope: Scope,
    pub query: String,
    pub rows: Vec<Row>,
    pub selection: usize,
    pub symbols: Option<super::editor::symbols::Lookup>,
}

#[derive(Default)]
pub(crate) struct State {
    pub dialog: Option<Dialog>,
    return_focus: Option<iced::widget::Id>,
    focus_request: u64,
    files: Option<Vec<FileCandidate>>,
    visits: std::collections::VecDeque<Visit>,
    pub(super) request: u64,
}

impl State {
    /// Rebuild the cached file candidates on the next query change.
    pub(crate) fn tree_changed(&mut self) {
        self.files = None;
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Event {
    Open(Scope),
    ChangeScope(Scope),
    RememberFocus(u64, iced::widget::Id),
    Changed(String),
    Moved(bool),
    Page(bool),
    Boundary(bool),
    RepeatResize,
    CycleScope(bool),
    Parent,
    Activate(usize),
    Selected,
    Cancel,
    Located(u64, crate::domain::language::symbols::Symbol),
    Symbols(
        u64,
        Result<Vec<crate::domain::language::symbols::Symbol>, crate::i18n::Key>,
    ),
}

impl App {
    pub(super) fn restore_search_focus(&self, previous: Option<iced::widget::Id>) -> Task<Message> {
        let fallback = if self.file_search().is_some() {
            "file-search".into()
        } else {
            format!("text-editor-{}", self.preview().id).into()
        };
        crate::ui::focus::restore(previous, Some(fallback))
    }

    pub(super) fn update_search_everywhere(&mut self, event: Event) -> Task<Message> {
        let task = self.handle_search_everywhere(event);
        let Some(dialog) = self.search_everywhere.dialog.as_ref() else {
            return task;
        };
        if dialog.rows.is_empty() {
            return task;
        }
        // Only part of the result window may fit at high zoom. Keep the input focused.
        Task::batch([
            task,
            crate::ui::reveal_file::in_list(RESULTS_ID.into(), row_id(dialog.selection), 0.),
        ])
    }

    fn handle_search_everywhere(&mut self, event: Event) -> Task<Message> {
        match event {
            Event::Open(scope) | Event::ChangeScope(scope)
                if self.workspace.directory().is_none()
                    && !matches!(scope, Scope::Actions)
                    && (!matches!(scope, Scope::Navigation(_))
                        || self.workspace.spaces.is_empty()) =>
            {
                if scope == Scope::All {
                    return self.handle_search_everywhere(Event::Open(Scope::Actions));
                }
            }
            Event::Open(scope) if self.search_everywhere.dialog.is_some() => {
                if self
                    .search_everywhere
                    .dialog
                    .as_ref()
                    .is_some_and(|d| d.scope != scope)
                {
                    return self.handle_search_everywhere(Event::ChangeScope(scope));
                }
                return operation::focus(INPUT_ID);
            }
            Event::Open(scope)
                if (self.loaded
                    || self.workspace.directory().is_some()
                    || matches!(scope, Scope::Navigation(_)))
                    && !self.panel_focus_blocked()
                    && !self.operations_visible()
                    && self.files.operations.draft.is_none()
                    && self.whats_new.is_none()
                    && !self.modules.deployment.has_dialog()
                    && self.line_navigation.is_none() =>
            {
                self.remember_visit();
                self.files.menu = None;
                self.project_menu = None;
                self.repository_menu = None;
                self.space_menu = None;
                self.modules.git.git_actions.close_menu();
                self.modules.git.git_actions.bulk.menu = None;
                self.search_everywhere.dialog = Some(Dialog {
                    scope,
                    query: String::new(),
                    rows: Vec::new(),
                    selection: 0,
                    symbols: None,
                });
                self.search_everywhere.return_focus = None;
                self.search_everywhere.focus_request =
                    self.search_everywhere.focus_request.wrapping_add(1);
                let request = self.search_everywhere.focus_request;
                let focus = iced::advanced::widget::operate(
                    iced::advanced::widget::operation::focusable::find_focused(),
                )
                .map(move |id| Message::SearchEverywhere(Event::RememberFocus(request, id)))
                .chain(operation::focus(INPUT_ID));
                return Task::batch([focus, self.refresh_search_rows()]);
            }
            Event::RememberFocus(request, id)
                if self.search_everywhere.dialog.is_some()
                    && self.search_everywhere.focus_request == request
                    && id != iced::widget::Id::new(INPUT_ID) =>
            {
                self.search_everywhere.return_focus = Some(id);
            }
            Event::ChangeScope(scope) => {
                if let Some(dialog) = self.search_everywhere.dialog.as_mut()
                    && dialog.scope != scope
                {
                    dialog.scope = scope;
                    dialog.symbols = None;
                    return self.refresh_search_rows();
                }
            }
            Event::Parent => {
                if let Some(dialog) = self.search_everywhere.dialog.as_mut()
                    && let Scope::Navigation(Some(space)) = dialog.scope
                {
                    dialog.scope = Scope::Navigation(None);
                    dialog.query.clear();
                    let task = self.refresh_search_rows();
                    if let Some(dialog) = self.search_everywhere.dialog.as_mut() {
                        dialog.selection = space.min(dialog.rows.len().saturating_sub(1));
                    }
                    return task;
                }
            }
            Event::CycleScope(reverse) => {
                if let Some(dialog) = self.search_everywhere.dialog.as_mut() {
                    dialog.scope = if self.workspace.directory().is_none() {
                        Scope::Actions
                    } else {
                        dialog.scope.next(reverse)
                    };
                    dialog.symbols = None;
                    return self.refresh_search_rows();
                }
            }
            Event::Changed(query) => {
                if let Some(dialog) = self.search_everywhere.dialog.as_mut() {
                    dialog.query = query.chars().take(200).collect();
                }
                return self.refresh_search_rows();
            }
            Event::RepeatResize => {
                let Some(dialog) = self.search_everywhere.dialog.take() else {
                    return Task::none();
                };
                // Retain the selected row at a size limit. A repeated key must never run its neighbor.
                let task = match dialog.rows.get(dialog.selection) {
                    Some(Row::Workspace(WorkspaceAction::Resize(target, grow)))
                        if dialog.scope == Scope::Actions =>
                    {
                        self.resize_panel_message(*target, *grow)
                            .map_or_else(Task::none, |message| self.update(message))
                    }
                    _ => Task::none(),
                };
                self.search_everywhere.dialog = Some(dialog);
                return task;
            }
            Event::Boundary(end) => {
                if let Some(dialog) = self.search_everywhere.dialog.as_mut() {
                    if let Some(lookup) = &mut dialog.symbols {
                        lookup.cancel_selection();
                    }
                    dialog.selection = if end {
                        dialog.rows.len().saturating_sub(1)
                    } else {
                        0
                    };
                }
            }
            Event::Page(forward) => {
                if let Some(dialog) = self.search_everywhere.dialog.as_mut()
                    && !dialog.rows.is_empty()
                {
                    if let Some(lookup) = &mut dialog.symbols {
                        lookup.cancel_selection();
                    }
                    let step = if matches!(dialog.scope, Scope::Locations(_)) {
                        3
                    } else {
                        theme::SEARCH_WINDOW_ROWS
                    };
                    dialog.selection = if forward {
                        (dialog.selection + step).min(dialog.rows.len() - 1)
                    } else {
                        dialog.selection.saturating_sub(step)
                    };
                }
            }
            Event::Moved(forward) => {
                if let Some(dialog) = self.search_everywhere.dialog.as_mut()
                    && !dialog.rows.is_empty()
                {
                    let length = dialog.rows.len();
                    if let Some(lookup) = &mut dialog.symbols {
                        lookup.cancel_selection();
                    }
                    dialog.selection = if forward {
                        (dialog.selection + 1) % length
                    } else {
                        (dialog.selection + length - 1) % length
                    };
                }
            }
            Event::Activate(index) => {
                if let Some(dialog) = self.search_everywhere.dialog.as_mut()
                    && index < dialog.rows.len()
                {
                    dialog.selection = index;
                    return self.activate_search_row();
                }
            }
            Event::Selected => return self.activate_search_row(),
            Event::Located(id, symbol) => return self.open_located_symbol(id, symbol),
            Event::Symbols(id, found) => return self.receive_search_symbols(id, found),
            Event::Cancel if self.search_everywhere.dialog.take().is_some() => {
                let previous = self.search_everywhere.return_focus.take();
                return self.restore_search_focus(previous);
            }
            _ => {}
        }
        Task::none()
    }

    fn activate_search_row(&mut self) -> Task<Message> {
        if let Some(dialog) = self.search_everywhere.dialog.as_mut() {
            match dialog.rows.get(dialog.selection) {
                None => return Task::none(),
                Some(Row::Command(command)) => {
                    if let Some(Message::SearchEverywhere(Event::Open(scope))) =
                        super::shortcuts::command_message(*command)
                    {
                        // Keep the original focus across an action that opens another search.
                        dialog.scope = scope;
                        dialog.symbols = None;
                        dialog.query.clear();
                        return self.refresh_search_rows();
                    }
                }
                _ => {}
            }
        }
        if let Some(dialog) = self.search_everywhere.dialog.as_ref()
            && dialog.scope == Scope::ProjectSymbols
            && let Some(Row::Symbol(symbol)) = dialog.rows.get(dialog.selection)
        {
            return self.locate_project_symbol(symbol.clone());
        }
        if let Some(dialog) = self.search_everywhere.dialog.as_mut()
            && let Some(Row::Space(space)) = dialog.rows.get(dialog.selection)
        {
            dialog.scope = Scope::Navigation(Some(*space));
            dialog.query.clear();
            return self.refresh_search_rows();
        }
        let Some(dialog) = self.search_everywhere.dialog.take() else {
            return Task::none();
        };
        match dialog.rows.into_iter().nth(dialog.selection) {
            Some(Row::Workspace(action)) => self.run_workspace_action(action),
            Some(Row::Command(command)) => {
                let previous = self.search_everywhere.return_focus.take();
                let Some(message) = super::shortcuts::command_message(command) else {
                    return self.restore_search_focus(previous);
                };
                let focus = match command {
                    Command::QuickDocumentation
                    | Command::ParameterInfo
                    | Command::CompleteSymbol
                    | Command::DuplicateLine
                    | Command::FormatCode
                    | Command::CodeActions
                    | Command::GoToDefinition
                    | Command::GoToTypeDefinition
                    | Command::GoToImplementation => self.restore_search_focus(None),
                    _ => self.restore_search_focus(previous),
                };
                focus.chain(self.update(message))
            }
            Some(Row::CommitEditor) if self.panel_available(crate::modules::ModuleId::Git) => {
                self.update(Message::Commit(super::commit::Event::Open))
            }
            Some(Row::ExpandMacro) => self
                .restore_search_focus(None)
                .chain(self.update(super::editor::documentation::Event::ExpandMacro.message())),
            Some(Row::ProjectCommand(action)) => self.update(super::editor::debugger::message(
                super::editor::debugger::Event::Project(action),
            )),
            Some(Row::Symbol(symbol))
                if dialog.symbols.is_some_and(|lookup| lookup.matches(self)) =>
            {
                self.jump_to_symbol(symbol.path, symbol.range.start)
            }
            Some(Row::Visit(visit)) => self.jump_to_symbol(visit.path, visit.position),
            Some(Row::Space(_)) => Task::none(),
            Some(Row::File { path, .. }) => {
                if let Some(line) = file_query(&dialog.query).1 {
                    self.jump_to_symbol(
                        path,
                        crate::domain::language::Position { line, character: 0 },
                    )
                } else {
                    self.open_file(path)
                }
            }
            Some(Row::Project { space, project }) => {
                self.update(Message::SelectProject(space, project))
            }
            Some(Row::Symbol(_) | Row::CommitEditor) | None => Task::none(),
        }
    }

    fn refresh_search_rows(&mut self) -> Task<Message> {
        if let Some(dialog) = self.search_everywhere.dialog.as_mut()
            && matches!(
                dialog.scope,
                Scope::Recent | Scope::Locations(_) | Scope::Navigation(_)
            )
        {
            recent::populate(dialog, &self.workspace, &self.search_everywhere.visits);
            return Task::none();
        }
        if self
            .search_everywhere
            .dialog
            .as_ref()
            .is_some_and(|dialog| {
                matches!(dialog.scope, Scope::FileSymbols | Scope::ProjectSymbols)
            })
        {
            return self.refresh_symbol_rows();
        }
        if self.search_everywhere.files.is_none()
            && self
                .search_everywhere
                .dialog
                .as_ref()
                .is_some_and(|dialog| {
                    matches!(dialog.scope, Scope::All | Scope::Files) && !dialog.query.is_empty()
                })
        {
            self.search_everywhere.files = Some(self.collect_file_candidates());
        }
        let actions = match self.search_everywhere.dialog.as_ref() {
            Some(dialog)
                if dialog.scope == Scope::Actions
                    || (dialog.scope == Scope::All && !dialog.query.trim().is_empty()) =>
            {
                self.action_rows(dialog.scope, &dialog.query)
            }
            _ => Vec::new(),
        };
        let state = &mut self.search_everywhere;
        let Some(dialog) = state.dialog.as_mut() else {
            return Task::none();
        };
        dialog.rows = collect_rows(
            dialog.scope,
            &dialog.query,
            state.files.as_deref().unwrap_or_default(),
            &self.workspace,
        );
        dialog.rows.splice(..0, actions);
        dialog.selection = 0;
        Task::none()
    }

    fn collect_file_candidates(&self) -> Vec<FileCandidate> {
        let Some(root) = self.workspace.directory() else {
            return Vec::new();
        };
        self.tree
            .values()
            .flatten()
            .filter(|entry| !entry.directory)
            .map(|entry| FileCandidate {
                directory: entry
                    .path
                    .strip_prefix(root)
                    .ok()
                    .and_then(|relative| relative.parent())
                    .map(|parent| {
                        parent
                            .iter()
                            .map(|component| component.to_string_lossy())
                            .collect::<Vec<_>>()
                            .join("/")
                    })
                    .unwrap_or_default(),
                name: entry.name.clone(),
                path: entry.path.clone(),
            })
            .collect()
    }
}

/// Range of result rows rendered around the selected row.
///
/// The selected row stays near the vertical center of the results area.
pub(crate) fn visible_window(length: usize, selection: usize) -> std::ops::Range<usize> {
    let start = selection.saturating_sub(theme::SEARCH_WINDOW_CENTER);
    let end = (start + theme::SEARCH_WINDOW_ROWS).min(length);
    let start = end.saturating_sub(theme::SEARCH_WINDOW_ROWS);
    start..end
}

fn file_query(query: &str) -> (&str, Option<u32>) {
    if let Some((name, number)) = query.rsplit_once(':')
        && !name.is_empty()
        && let Some(line) = number.parse::<u32>().ok().and_then(|n| n.checked_sub(1))
    {
        return (name, Some(line));
    }
    (query, None)
}

fn collect_rows(
    scope: Scope,
    query: &str,
    files: &[FileCandidate],
    workspace: &Workspace,
) -> Vec<Row> {
    let mut rows = Vec::new();
    if scope == Scope::Actions || query.is_empty() {
        return rows;
    }
    if scope != Scope::Projects {
        rows.extend(
            search::rank(file_query(query).0, files)
                .into_iter()
                .map(|index| {
                    let file = &files[index];
                    Row::File {
                        name: file.name.clone(),
                        directory: file.directory.clone(),
                        path: file.path.clone(),
                    }
                }),
        );
    }
    if scope != Scope::Files {
        let mut projects = Vec::new();
        for (space, space_value) in workspace.spaces.iter().enumerate() {
            for (project, project_value) in space_value.projects.iter().enumerate() {
                if let Some(score) = search::score(query, &project_value.name) {
                    projects.push((score, space, project));
                }
            }
        }
        projects.sort_by(|left, right| {
            right
                .0
                .cmp(&left.0)
                .then_with(|| left.1.cmp(&right.1))
                .then_with(|| left.2.cmp(&right.2))
        });
        rows.extend(
            projects
                .into_iter()
                .map(|(_, space, project)| Row::Project { space, project }),
        );
    }
    rows
}

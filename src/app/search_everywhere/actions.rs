//! Rank localized commands without scanning the project tree.
use super::{App, Command, Row, Scope, search};
use crate::{
    app::{
        SettingsTab,
        editor::{Target, menu::Action},
    },
    domain::{debugger::ProjectAction, shortcuts::Binding},
    i18n::Key,
    modules::ModuleId,
};

impl Row {
    /// Keep action search and the displayed shortcut in sync with saved assignments.
    pub(crate) fn shortcut(&self, app: &App) -> Option<Binding> {
        let bindings = &app.workspace.preferences.shortcuts;
        match self {
            Self::Command(command) if !bindings.conflict(*command) => {
                Some(bindings.binding(*command))
            }
            Self::CommitEditor => bindings.commit_editor(),
            _ => None,
        }
    }
}

fn shortcut_query(query: &str) -> Option<String> {
    if !query.contains(['+', '⌘', '⌥', '⇧', '⌃'])
        && query
            .strip_prefix('f')
            .is_none_or(|key| key.parse::<u8>().is_err())
    {
        return None;
    }
    let query = query.replace(char::is_whitespace, "");
    Some(if cfg!(target_os = "macos") {
        query.replace("cmd+", "command+").replace("option+", "alt+")
    } else {
        query
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WorkspaceAction {
    Spaces,
    NewSpace,
    AddProject,
    Section(SettingsTab),
    Resize(crate::app::panel_size::Target, bool),
    Settings,
    CopyPath,
    Refresh,
    GitActivity,
}

impl WorkspaceAction {
    pub(crate) fn title(self, app: &App) -> Key {
        match self {
            Self::Spaces if app.workspace.preferences.show_spaces_sidebar => Key::HideSpacesSidebar,
            Self::Spaces => Key::ShowSpacesSidebar,
            Self::NewSpace => Key::NewSpace,
            Self::AddProject => Key::AddProject,
            Self::Section(tab) => tab.section().0,
            Self::Resize(target, grow) => {
                use crate::app::panel_size::Target::*;
                match (target, grow) {
                    (Spaces, true) => Key::WidenSpaces,
                    (Spaces, false) => Key::NarrowSpaces,
                    (Files, true) => Key::WidenFiles,
                    (Files, false) => Key::NarrowFiles,
                    (Deployment, true) => Key::WidenDeployment,
                    (Deployment, false) => Key::NarrowDeployment,
                    (Bottom, true) => Key::GrowBottom,
                    (Bottom, false) => Key::ShrinkBottom,
                    (DiffBefore, true) => Key::WidenBefore,
                    (DiffBefore, false) => Key::NarrowBefore,
                    (GitBranches, true) => Key::WidenBranches,
                    (GitBranches, false) => Key::NarrowBranches,
                    (GitFiles, true) => Key::WidenCommitFiles,
                    (GitFiles, false) => Key::NarrowCommitFiles,
                    (Bookmarks, true) => Key::GrowBookmarks,
                    (Bookmarks, false) => Key::ShrinkBookmarks,
                    (Structure, true) => Key::GrowStructure,
                    (Structure, false) => Key::ShrinkStructure,
                }
            }
            Self::Settings => Key::Settings,
            Self::CopyPath => Key::CopyPath,
            Self::Refresh => Key::RefreshGitRepositories,
            Self::GitActivity if !app.changes.status.conflicts.is_empty() => Key::GitConflicts,
            Self::GitActivity => Key::GitActivity,
        }
    }

    fn available(self, app: &App) -> bool {
        match self {
            Self::Spaces => app.loaded && !app.workspace.spaces.is_empty(),
            Self::NewSpace => app.menu_actions_enabled() && !app.picking,
            Self::AddProject => app.add_project_action().is_some(),
            Self::Section(tab) => {
                app.menu_actions_enabled()
                    && app.can_select_settings_tab(tab)
                    && (!matches!(tab, SettingsTab::Connections | SettingsTab::Deployment)
                        || app.module_enabled(ModuleId::Deployment))
            }
            Self::Resize(target, grow) => app.resize_panel_message(target, grow).is_some(),
            Self::Settings => true,
            Self::CopyPath => app.footer_path().is_some(),
            Self::Refresh => app.panel_available(ModuleId::Git),
            Self::GitActivity => {
                app.module_enabled(ModuleId::Git) && app.changes.status.has_activity()
            }
        }
    }
}

impl App {
    pub(super) fn run_workspace_action(
        &mut self,
        action: WorkspaceAction,
    ) -> iced::Task<super::Message> {
        use super::{Message, Navigation};
        use iced::Task;
        let previous = self.search_everywhere.return_focus.take();
        let restore = self.restore_search_focus(previous);
        if !action.available(self) {
            return restore;
        }
        let message = match action {
            WorkspaceAction::Section(tab) => {
                let window = if matches!(tab, SettingsTab::Connections | SettingsTab::Deployment) {
                    Task::none()
                } else {
                    self.open_settings()
                };
                return Task::batch([
                    restore,
                    window,
                    self.update(Message::SelectSettingsTab(tab)),
                ]);
            }
            WorkspaceAction::NewSpace => Message::Space(crate::app::spaces::Message::New),
            WorkspaceAction::AddProject => {
                let Some(message) = self.add_project_action() else {
                    return restore;
                };
                return restore.chain(self.update(message));
            }
            WorkspaceAction::Resize(target, grow) => {
                let Some(message) = self.resize_panel_message(target, grow) else {
                    return restore;
                };
                message
            }
            WorkspaceAction::Settings => {
                return Task::batch([
                    restore,
                    self.update(Message::Navigate(Navigation::Settings)),
                ]);
            }
            WorkspaceAction::GitActivity => {
                return self.update(Message::Worktree(crate::app::changes::Event::Operations(
                    true,
                )));
            }
            WorkspaceAction::Spaces => Message::ToggleSpacesSidebar,
            WorkspaceAction::Refresh => Message::RefreshGitRepositories,
            WorkspaceAction::CopyPath => Message::CopyPath,
        };
        let task = self.update(message);
        match action {
            WorkspaceAction::NewSpace => task,
            WorkspaceAction::Spaces if !self.workspace.preferences.show_spaces_sidebar => {
                Task::batch([task, self.restore_search_focus(None)])
            }
            _ => Task::batch([task, restore]),
        }
    }

    fn action_available(&self, command: Command, caret_actions: &[Action]) -> bool {
        use Command::*;
        if self.workspace.directory().is_none() {
            return match command {
                NotificationHistory => self.loaded,
                NavigationBar => !self.workspace.spaces.is_empty(),
                _ => false,
            };
        }
        match command {
            CommitGroup | CommitSettings | CommitHistory | CommitAmend | CommitRollback => {
                self.commit_tool(command).is_some()
            }
            FindAction | Copy | SelectAll | DeploymentUpload | DeploymentCompare => false,
            NotificationHistory | ProjectFiles | GoToFile | RecentFiles | RecentLocations
            | NavigationBar | Bookmarks | Structure | Dependencies | FindInFiles
            | ProjectSymbols => true,
            FocusToolbar => self.toolbar_available(),
            FileHistory => self.panel_available(ModuleId::Git) && self.history_target().is_some(),
            WorkingChanges | Git => self.panel_available(ModuleId::Git),
            Terminal => self.panel_available(ModuleId::Terminal),
            Docker => self.panel_available(ModuleId::Docker),
            Pipelines => self.panel_available(ModuleId::Pipelines),
            DebugAtCaret => self.can_debug(),
            DebugContinue | DebugNext | DebugInto | DebugOut => self
                .current_debugger()
                .is_some_and(|s| matches!(s.phase, crate::app::editor::debugger::Phase::Paused(_))),
            RunTest => self.can_run_test_at_caret(),
            CompleteSymbol => {
                self.workspace.directory().is_some()
                    && self.editor_buffer().is_some_and(|buffer| {
                        matches!(&buffer.target, Target::Local(path) if self.handles_language_file(path))
                    })
            }
            RenameSymbol => caret_actions.contains(&Action::Rename),
            FindUsages => caret_actions.contains(&Action::Usages),
            CodeActions => self.can_request_code_actions(),
            Problems => self.can_view_file_problems(),
            NextProblem | PreviousProblem => self.has_file_problems(),
            CallHierarchy => self.can_explore_calls(),
            CloseTab | OpenTabs | TabActions => self.preview().is_open(),
            MoveTabLeft | MoveTabRight => self.tabs.move_target(command == MoveTabRight).is_some(),
            NextTab | PreviousTab => self.tabs.files.len() > 1,
            ReopenTab => self.recently_closed().next().is_some(),
            ReplaceInFile => self.editor_buffer().is_some() && !self.text_search.pinned,
            NextMatch | PreviousMatch => self
                .text_search
                .project
                .as_ref()
                .or_else(|| self.file_search())
                .is_some_and(|search| search.has_matches()),
            Search | GoToLine | ToggleBookmark => {
                self.preview().document.is_some() || self.editor_buffer().is_some()
            }
            PreviousChange | NextChange | OpenWorkingSource => self
                .preview()
                .document
                .as_ref()
                .is_some_and(|d| d.comparison.is_some()),
            NavigateBack | NavigateForward => self.has_history(command == NavigateForward),
            DuplicateLine | SaveFile | FormatCode | QuickDocumentation | GoToDefinition
            | GoToTypeDefinition | GoToImplementation | ParameterInfo | FileStructure
            | SymbolPackage => self.editor_buffer().is_some(),
        }
    }

    pub(super) fn action_rows(&self, scope: Scope, query: &str) -> Vec<Row> {
        let query = query.trim().to_lowercase();
        let binding_query = shortcut_query(&query);
        let mut rows = Vec::new();
        let mut add = |key, row: Row| {
            let mut label = self.i18n.text(key).to_lowercase();
            if matches!(row, Row::Workspace(WorkspaceAction::Section(..))) {
                label = format!("{} › {label}", self.i18n.text(Key::Settings).to_lowercase());
            }
            let score = if query.is_empty() {
                0
            } else if let Some(keys) = &binding_query
                && let Some(binding) = row.shortcut(self)
                && (binding.label().replace(' ', "").eq_ignore_ascii_case(keys)
                    || binding.compact_label().eq_ignore_ascii_case(keys))
            {
                i32::MAX
            } else if let Some(score) = search::score(&query, &label) {
                score
            } else {
                return;
            };
            rows.push((std::cmp::Reverse(score), label, row));
        };
        let caret_actions = if scope == Scope::Actions {
            self.caret_actions()
        } else {
            Vec::new()
        };
        for command in Command::ALL {
            if (scope == Scope::Actions
                || matches!(
                    command,
                    Command::DebugAtCaret
                        | Command::DebugContinue
                        | Command::DebugNext
                        | Command::DebugInto
                        | Command::DebugOut
                        | Command::RunTest
                        | Command::CodeActions
                        | Command::Problems
                        | Command::NextProblem
                        | Command::PreviousProblem
                        | Command::CallHierarchy
                ))
                && self.action_available(command, &caret_actions)
            {
                add(crate::app::shortcuts::title(command), Row::Command(command));
            }
        }
        if scope == Scope::Actions {
            for action in [
                WorkspaceAction::Spaces,
                WorkspaceAction::NewSpace,
                WorkspaceAction::AddProject,
                WorkspaceAction::Settings,
                WorkspaceAction::CopyPath,
                WorkspaceAction::Refresh,
                WorkspaceAction::GitActivity,
            ]
            .into_iter()
            .chain(
                SettingsTab::SECTIONS
                    .into_iter()
                    .map(|(tab, _, _)| WorkspaceAction::Section(tab)),
            )
            .chain(
                crate::app::panel_size::Target::ALL
                    .into_iter()
                    .flat_map(|target| {
                        [
                            WorkspaceAction::Resize(target, true),
                            WorkspaceAction::Resize(target, false),
                        ]
                    }),
            ) {
                if action.available(self) {
                    add(action.title(self), Row::Workspace(action));
                }
            }
        }
        if scope == Scope::Actions
            && self.panel_available(ModuleId::Git)
            && !self.changes.commit.pending
        {
            add(Key::CommitEditor, Row::CommitEditor);
        }
        if self.can_expand_macro() {
            add(Key::ExpandMacro, Row::ExpandMacro);
        }
        if self.can_debug() {
            add(Key::RunProject, Row::ProjectCommand(ProjectAction::Run));
            add(Key::BuildProject, Row::ProjectCommand(ProjectAction::Build));
        }
        rows.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        rows.into_iter().map(|(_, _, row)| row).collect()
    }
}

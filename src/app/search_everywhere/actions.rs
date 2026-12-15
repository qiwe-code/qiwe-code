//! Rank localized commands without scanning the project tree.
use super::{App, Command, Row, Scope, search};
use crate::{domain::debugger::ProjectAction, i18n::Key, modules::ModuleId};

impl App {
    fn action_available(&self, command: Command) -> bool {
        use Command::*;
        match command {
            CommitGroup | CommitSettings | CommitHistory | CommitAmend | CommitRollback => {
                self.commit_tool(command).is_some()
            }
            FindAction | Copy | SelectAll | DeploymentUpload | DeploymentCompare => false,
            NotificationHistory | ProjectFiles | GoToFile | RecentFiles | RecentLocations
            | NavigationBar | Bookmarks | Structure | Dependencies | FindInFiles
            | ProjectSymbols => true,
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
        let mut rows = Vec::new();
        let mut add = |key, row| {
            let label = self.i18n.text(key).to_lowercase();
            let score = if query.is_empty() {
                0
            } else if let Some(score) = search::score(&query, &label) {
                score
            } else {
                return;
            };
            rows.push((std::cmp::Reverse(score), label, row));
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
                && self.action_available(command)
            {
                add(crate::app::shortcuts::title(command), Row::Command(command));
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

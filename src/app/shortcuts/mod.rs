//! Record settings shortcuts and route unhandled keyboard events by window.

use super::{App, Message, Navigation, SettingsTab, line_navigation, search_everywhere};
use crate::{
    domain::shortcuts::{Command, Rejection},
    i18n::Key,
    ui::shortcuts,
};
use iced::{Task, event::Status, keyboard, window};
use std::time::{Duration, Instant};

/// Maximum delay between two Shift presses that opens search everywhere.
const DOUBLE_PRESS_WINDOW: Duration = Duration::from_millis(300);

#[derive(Default)]
pub(crate) struct State {
    pub recording: Option<Command>,
    pub error: Option<Key>,
    pub owner: Option<Command>,
    last_shift: Option<Instant>,
}

#[derive(Debug, Clone)]
pub(crate) enum Event {
    Record(Command),
    Commit(Command),
    Panel(crate::modules::ModuleId),
    Cancel,
    Key(window::Id, keyboard::Event, Status),
}

pub(crate) fn title(command: Command) -> Key {
    match command {
        Command::GoToLine => Key::GoToLine,
        Command::CompleteSymbol => Key::CompleteSymbol,
        Command::RenameSymbol => Key::EditorRenameLocal,
        Command::FindUsages => Key::EditorUsages,
        Command::GoToDefinition => Key::GoToDefinition,
        Command::FormatCode => Key::FormatCode,
        Command::DuplicateLine => Key::DuplicateLine,
        Command::GoToFile => Key::GoToFile,
        Command::Search => Key::FindFile,
        Command::FindInFiles => Key::FindFiles,
        Command::ReplaceInFile => Key::ReplaceInFile,
        Command::NextMatch => Key::NextMatch,
        Command::PreviousMatch => Key::PreviousMatch,
        Command::SaveFile => Key::EditorSave,
        Command::Copy => Key::CopyCodeSelection,
        Command::SelectAll => Key::SelectAllCode,
        Command::OpenTabs => Key::OpenTabs,
        Command::TabActions => Key::TabActions,
        Command::MoveTabLeft => Key::MoveTabLeft,
        Command::MoveTabRight => Key::MoveTabRight,
        Command::NextTab => Key::NextTab,
        Command::PreviousTab => Key::PreviousTab,
        Command::CloseTab => Key::CloseTab,
        Command::ReopenTab => Key::ReopenClosedTab,
        Command::Bookmarks => Key::Bookmarks,
        Command::Structure => Key::Structure,
        Command::ToggleBookmark => Key::ToggleBookmark,
        Command::RecentFiles => Key::RecentFiles,
        Command::RecentLocations => Key::RecentLocations,
        Command::NavigationBar => Key::NavigationBar,
        Command::FocusToolbar => Key::FocusToolbar,
        Command::NavigateBack => Key::NavigateBack,
        Command::NavigateForward => Key::NavigateForward,
        Command::QuickDocumentation => Key::QuickDocumentation,
        Command::GoToTypeDefinition => Key::GoToTypeDefinition,
        Command::GoToImplementation => Key::GoToImplementation,
        Command::CodeActions => Key::CodeActions,
        Command::Problems => Key::Problems,
        Command::NextProblem => Key::NextProblem,
        Command::PreviousProblem => Key::PreviousProblem,
        Command::CallHierarchy => Key::CallHierarchy,
        Command::ParameterInfo => Key::ParameterInfo,
        Command::FileStructure => Key::FileStructure,
        Command::ProjectSymbols => Key::ProjectSymbols,
        Command::Dependencies => Key::Dependencies,
        Command::SymbolPackage => Key::SymbolPackage,
        Command::DebugAtCaret => Key::DebugAtCaret,
        Command::DebugContinue => Key::DebugContinue,
        Command::DebugNext => Key::DebugNext,
        Command::DebugInto => Key::DebugInto,
        Command::DebugOut => Key::DebugOut,
        Command::RunTest => Key::RunTest,
        Command::OpenWorkingSource => Key::OpenWorkingSource,
        Command::PreviousChange => Key::DiffPreviousChange,
        Command::NextChange => Key::DiffNextChange,
        Command::DeploymentCompare => Key::DeploymentCompare,
        Command::DeploymentUpload => Key::DeploymentUpload,
        Command::CommitGroup => Key::CommitGroup,
        Command::CommitSettings => Key::CommitSettings,
        Command::CommitHistory => Key::CommitHistory,
        Command::CommitAmend => Key::CommitAmend,
        Command::CommitRollback => Key::CommitRollback,
        Command::FindAction => Key::FindAction,
        Command::NotificationHistory => Key::NotificationHistory,
        Command::FileHistory => Key::ShowFileHistory,
        Command::ProjectFiles => Key::ProjectFiles,
        Command::WorkingChanges => Key::WorkingChanges,
        Command::Git => Key::Git,
        Command::Terminal => Key::Terminal,
        Command::Docker => Key::Docker,
        Command::Pipelines => Key::Pipelines,
    }
}

pub(crate) fn command_message(command: Command) -> Option<Message> {
    use crate::{app::editor::debugger, domain::debugger::Movement};
    match command {
        Command::FileHistory => Some(Message::Log(crate::modules::git::log::Action::History)),
        Command::NotificationHistory => {
            Some(Message::Notification(super::notifications::Event::Open))
        }
        Command::CommitGroup
        | Command::CommitSettings
        | Command::CommitHistory
        | Command::CommitAmend
        | Command::CommitRollback => Some(Message::Shortcut(Event::Commit(command))),
        Command::FindAction => Some(Message::SearchEverywhere(search_everywhere::Event::Open(
            search_everywhere::Scope::Actions,
        ))),
        Command::FocusToolbar => Some(Message::Toolbar(super::toolbar::Event::Focus)),
        Command::ProjectFiles => Some(Message::ToggleFilePanel(
            crate::domain::workspace::FilePanel::Project,
        )),
        Command::WorkingChanges => Some(Message::ToggleFilePanel(
            crate::domain::workspace::FilePanel::Changes,
        )),
        Command::Git => Some(Message::Shortcut(Event::Panel(
            crate::modules::ModuleId::Git,
        ))),
        Command::Terminal => Some(Message::Shortcut(Event::Panel(
            crate::modules::ModuleId::Terminal,
        ))),
        Command::Docker => Some(Message::Shortcut(Event::Panel(
            crate::modules::ModuleId::Docker,
        ))),
        Command::Pipelines => Some(Message::Shortcut(Event::Panel(
            crate::modules::ModuleId::Pipelines,
        ))),
        Command::DebugAtCaret => Some(super::editor::debugger::message(
            super::editor::debugger::Event::Start,
        )),
        Command::DebugContinue => {
            Some(debugger::message(debugger::Event::Move(Movement::Continue)))
        }
        Command::DebugNext => Some(debugger::message(debugger::Event::Move(Movement::Next))),
        Command::DebugInto => Some(debugger::message(debugger::Event::Move(Movement::Into))),
        Command::DebugOut => Some(debugger::message(debugger::Event::Move(Movement::Out))),
        Command::RunTest => Some(super::editor::run_tests::message(
            super::editor::run_tests::Event::AtCaret,
        )),
        Command::SymbolPackage => Some(Message::Dependencies(
            crate::app::dependencies::Event::AtCaret,
        )),
        Command::CodeActions => Some(super::editor::actions::message(
            super::editor::actions::Event::AtCaret,
        )),
        Command::NextProblem | Command::PreviousProblem => Some(Message::Editor(
            super::editor::Event::StepProblem(command == Command::NextProblem),
        )),
        Command::Problems => Some(Message::SelectFilePanel(
            crate::domain::workspace::FilePanel::Problems,
        )),
        Command::Dependencies => Some(Message::SelectFilePanel(
            crate::domain::workspace::FilePanel::Dependencies,
        )),
        Command::FileStructure | Command::ProjectSymbols => Some(Message::SearchEverywhere(
            search_everywhere::Event::Open(if command == Command::FileStructure {
                search_everywhere::Scope::FileSymbols
            } else {
                search_everywhere::Scope::ProjectSymbols
            }),
        )),
        Command::GoToTypeDefinition => Some(Message::Editor(super::editor::Event::NavigateTo(
            super::editor::definition::Location::Type,
        ))),
        Command::GoToImplementation => Some(Message::Editor(super::editor::Event::NavigateTo(
            super::editor::definition::Location::Implementation,
        ))),
        Command::CallHierarchy => Some(super::editor::hierarchy::message(
            super::editor::hierarchy::Event::Start,
        )),
        Command::ParameterInfo => Some(super::editor::documentation::Event::Signature.message()),
        Command::QuickDocumentation => Some(super::editor::documentation::Event::AtCaret.message()),
        Command::CompleteSymbol => Some(Message::Editor(super::editor::Event::CompleteAtCaret)),
        Command::RenameSymbol | Command::FindUsages => {
            use super::editor::menu::{self, Action};
            Some(menu::message(menu::Event::AtCaret(
                if command == Command::RenameSymbol {
                    Action::Rename
                } else {
                    Action::Usages
                },
            )))
        }
        Command::GoToDefinition => Some(Message::Editor(super::editor::Event::Definition)),
        Command::FormatCode => Some(Message::Editor(super::editor::Event::Format)),
        Command::DuplicateLine => Some(Message::Editor(super::editor::Event::DuplicateLine)),
        Command::SaveFile => Some(Message::Editor(super::editor::Event::Save)),
        Command::NavigateBack => Some(Message::Editor(super::editor::Event::NavigateHistory(
            false,
        ))),
        Command::NavigateForward => {
            Some(Message::Editor(super::editor::Event::NavigateHistory(true)))
        }
        Command::GoToLine => Some(Message::GoToLine(line_navigation::Event::Open)),
        Command::Bookmarks => Some(Message::ToggleFilePanel(
            crate::domain::workspace::FilePanel::Bookmarks,
        )),
        Command::Structure => Some(Message::ToggleFilePanel(
            crate::domain::workspace::FilePanel::Structure,
        )),
        Command::ToggleBookmark => Some(Message::Outline(super::outline::Event::Toggle)),
        Command::RecentFiles | Command::RecentLocations | Command::NavigationBar => {
            use search_everywhere::Scope;
            let scope = match command {
                Command::RecentFiles => Scope::Recent,
                Command::RecentLocations => Scope::Locations(false),
                _ => Scope::Navigation(None),
            };
            Some(Message::SearchEverywhere(search_everywhere::Event::Open(
                scope,
            )))
        }
        Command::GoToFile => Some(Message::SearchEverywhere(search_everywhere::Event::Open(
            search_everywhere::Scope::Files,
        ))),
        Command::Search => Some(Message::TextSearch(super::text_search::Event::Open(false))),
        Command::FindInFiles => Some(Message::TextSearch(super::text_search::Event::Open(true))),
        Command::ReplaceInFile => Some(Message::TextSearch(super::text_search::Event::OpenReplace)),
        Command::NextMatch | Command::PreviousMatch => Some(Message::TextSearch(
            super::text_search::Event::Step(command == Command::NextMatch),
        )),
        Command::OpenWorkingSource => Some(Message::OpenWorkingSource),
        Command::PreviousChange | Command::NextChange => Some(Message::Comparison(
            super::tabs::comparison::Event::Step(command == Command::NextChange),
        )),
        Command::OpenTabs => Some(Message::RequestTabMenu(super::tabs::TabMenu::Open)),
        Command::TabActions => Some(Message::RequestTabMenu(super::tabs::TabMenu::Actions)),
        Command::MoveTabLeft | Command::MoveTabRight => {
            Some(Message::MoveActiveTab(command == Command::MoveTabRight))
        }
        Command::NextTab | Command::PreviousTab => {
            Some(Message::CycleTab(command == Command::NextTab))
        }
        Command::CloseTab => Some(Message::CloseActiveTab),
        Command::ReopenTab => Some(Message::ReopenClosedTab),
        Command::Copy | Command::SelectAll => None,
        Command::DeploymentCompare => Some(super::modules::deployment_message(
            crate::modules::deployment::Event::CurrentFile(true),
        )),
        Command::DeploymentUpload => Some(super::modules::deployment_message(
            crate::modules::deployment::Event::CurrentFile(false),
        )),
    }
}

pub(super) fn key_message(
    key: &keyboard::Key,
    physical_key: keyboard::key::Physical,
    modifiers: keyboard::Modifiers,
    bindings: &crate::domain::shortcuts::Shortcuts,
) -> Option<Message> {
    if *key == keyboard::Key::Named(keyboard::key::Named::Escape) {
        return Some(Message::DismissDialog);
    }
    if modifiers == keyboard::Modifiers::COMMAND
        && (physical_key == keyboard::key::Physical::Code(keyboard::key::Code::Comma)
            || matches!(key, keyboard::Key::Character(value) if value == ","))
    {
        return Some(Message::Navigate(Navigation::Settings));
    }
    Command::ALL
        .into_iter()
        .find(|command| {
            !bindings.conflict(*command)
                && shortcuts::matches(&bindings.binding(*command), key, physical_key, modifiers)
        })
        // Editor widgets route these commands locally. Other fields keep their input.
        .filter(|command| {
            !matches!(
                command,
                Command::CompleteSymbol | Command::RenameSymbol | Command::FindUsages
            )
        })
        .and_then(command_message)
}

impl App {
    pub(crate) fn comparison_shortcut(
        &self,
        key: &keyboard::Key,
        modifiers: keyboard::Modifiers,
    ) -> Option<Message> {
        use keyboard::{Key::Named, key::Named::*};
        let tab = self.preview();
        tab.document.as_ref()?.comparison.as_ref()?;
        if cfg!(target_os = "macos")
            && modifiers == keyboard::Modifiers::COMMAND
            && *key == Named(ArrowDown)
            && (tab.working_comparison() || tab.commit_comparison())
        {
            return Some(Message::OpenWorkingSource);
        }
        if modifiers != keyboard::Modifiers::ALT {
            return None;
        }
        let index = tab.commit_index()?;
        let target = match key {
            Named(ArrowLeft) => index.checked_sub(1)?,
            Named(ArrowRight) => index + 1,
            _ => return None,
        };
        (target < tab.commit_files.len()).then_some(Message::Comparison(
            super::tabs::comparison::Event::File(target),
        ))
    }

    pub(super) fn panel_search_input(&self) -> Option<&'static str> {
        use crate::modules::ModuleId;
        let super::Panel::Module(id) = self.focused_panel else {
            return None;
        };
        if !self.module_open(id)
            || !self.panel_available(id)
            || self.navigation == Navigation::Settings
            || self.auth_dialog.is_some()
            || self.space_draft.is_some()
            || self.project_add.is_some()
            || self.text_search.project.is_some()
            || self.search_everywhere.dialog.is_some()
            || self.editor.actions.is_some()
            || self.editor.hierarchy.is_some()
            || self.editor.pending.is_some()
            || self.line_navigation.is_some()
            || self.files.operations.draft.is_some()
            || self.modules.git.git_actions.has_dialog()
        {
            return None;
        }
        match id {
            ModuleId::Git
                if self
                    .logs
                    .extra
                    .get(&self.logs.active)
                    .is_some_and(|log| log.file.is_some()) =>
            {
                Some("file-history-search")
            }
            ModuleId::Git => Some("git-search"),
            ModuleId::Pipelines => Some("pipeline-search"),
            _ => None,
        }
    }

    pub(crate) fn commit_tool(&self, command: Command) -> Option<super::commit::Event> {
        use super::commit::{Event as Commit, Panel};
        let form = &self.changes.commit;
        if !self.file_panel_visible
            || self.file_panel != crate::domain::workspace::FilePanel::Changes
            || !self.panel_available(crate::modules::ModuleId::Git)
            || form.pending
            || form.popup.is_some()
        {
            return None;
        }
        Some(match command {
            Command::CommitGroup => Commit::Panel(Panel::Group),
            Command::CommitSettings => Commit::Panel(Panel::Settings),
            Command::CommitHistory if self.commit_root().is_some() => Commit::Panel(Panel::History),
            Command::CommitAmend if self.commit_root().is_some() => Commit::Amend,
            Command::CommitRollback if !form.selected.is_empty() => Commit::Panel(Panel::Rollback),
            _ => return None,
        })
    }

    fn finish_shortcut_recording(&mut self) -> Task<Message> {
        let command = self.shortcuts.recording;
        self.shortcuts = State::default();
        command.map_or_else(Task::none, |command| {
            crate::ui::focus::focus_and_reveal(format!("record-{command:?}"))
        })
    }

    pub(super) fn update_shortcuts(&mut self, event: Event) -> Task<Message> {
        match event {
            Event::Commit(command) => {
                if self.navigation != Navigation::Settings
                    && self.search_everywhere.dialog.is_none()
                    && self.auth_dialog.is_none()
                    && self.project_add.is_none()
                    && self.space_draft.is_none()
                    && !self.modules.git.git_actions.has_dialog()
                    && !self.modules.deployment.has_dialog()
                    && let Some(action) = self.commit_tool(command)
                {
                    return self.update(Message::Commit(action));
                }
            }
            Event::Panel(id) => {
                if self.panel_available(id) {
                    return self.update(Message::TogglePanel(super::Panel::Module(id)));
                }
            }
            Event::Record(command) => {
                self.shortcuts.recording = Some(command);
                self.shortcuts.error = None;
                self.shortcuts.owner = None;
            }
            Event::Cancel => return self.finish_shortcut_recording(),
            Event::Key(
                id,
                keyboard::Event::KeyPressed {
                    key,
                    physical_key,
                    modifiers,
                    repeat: false,
                    ..
                },
                status,
            ) => {
                let shift = matches!(key, keyboard::Key::Named(keyboard::key::Named::Shift));
                if !shift || status == Status::Captured {
                    self.shortcuts.last_shift = None;
                }
                let settings = self.windows.settings == Some(id)
                    || (self.window_id == Some(id) && self.navigation == Navigation::Settings);
                if self.window_id == Some(id) && self.operations_visible() {
                    return Task::none();
                }
                if settings
                    && self.editor.pending.is_none()
                    && self.settings_tab == SettingsTab::Shortcuts
                    && let Some(command) = self.shortcuts.recording
                {
                    if key == keyboard::Key::Named(keyboard::key::Named::Escape) {
                        if status == Status::Captured {
                            return Task::none();
                        }
                        return self.finish_shortcut_recording();
                    }
                    // The subscription also receives the keystroke that opened the recorder.
                    if status == Status::Captured
                        && modifiers.is_empty()
                        && matches!(
                            key,
                            keyboard::Key::Named(
                                keyboard::key::Named::Enter | keyboard::key::Named::Space
                            )
                        )
                    {
                        return Task::none();
                    }
                    if shortcuts::modifier(&key) {
                        return Task::none();
                    }
                    let binding = if modifiers.is_empty()
                        && key == keyboard::Key::Named(keyboard::key::Named::Backspace)
                    {
                        Some(command.default_binding())
                    } else {
                        shortcuts::binding(&key, physical_key, modifiers)
                    };
                    let bindings = &mut self.workspace.preferences.shortcuts;
                    self.shortcuts.owner = binding
                        .as_ref()
                        .and_then(|value| bindings.owner(command, value));
                    let result = binding
                        .ok_or(Rejection::Invalid)
                        .and_then(|binding| bindings.assign(command, binding));
                    match result {
                        Ok(()) => {
                            return Task::batch([self.finish_shortcut_recording(), self.save()]);
                        }
                        Err(reason) => {
                            self.shortcuts.error = Some(match reason {
                                Rejection::Invalid => Key::ShortcutInvalid,
                                Rejection::Conflict => Key::ShortcutConflict,
                            })
                        }
                    }
                    return Task::none();
                }
                if let Some(delta) = shortcuts::zoom_delta(&key, physical_key, modifiers) {
                    return self.update(Message::Zoom(delta));
                }
                if self.window_id == Some(id)
                    && (self.modules.docker.has_dialog()
                        || self.update_prompt_visible()
                        || self.whats_new.is_some()
                        || self.notifications.open
                        || self
                            .editor
                            .rename
                            .as_ref()
                            .is_some_and(|form| form.tab == self.preview().id)
                        || self
                            .editor
                            .menu
                            .as_ref()
                            .is_some_and(|menu| menu.tab == self.preview().id))
                {
                    return Task::none();
                }
                if !settings
                    && self.window_id == Some(id)
                    && !self.modules.git.git_actions.has_dialog()
                    && self.auth_dialog.is_none()
                    && self.project_add.is_none()
                    && self.space_draft.is_none()
                    && self.search_everywhere.dialog.is_none()
                    && !self.modules.deployment.has_dialog()
                    && status != Status::Captured
                    && modifiers == keyboard::Modifiers::COMMAND
                    && self.panel_available(crate::modules::ModuleId::Git)
                    && let Some(binding) = self.workspace.preferences.shortcuts.commit_editor()
                    && shortcuts::matches(&binding, &key, physical_key, modifiers)
                {
                    return self.update(Message::Commit(super::commit::Event::Open));
                }
                if status == Status::Captured {
                    return Task::none();
                }
                #[cfg(any(target_os = "windows", test))]
                if !settings
                    && self.window_id == Some(id)
                    && modifiers.is_empty()
                    && key == keyboard::Key::Named(keyboard::key::Named::F10)
                    && !self.workspace.preferences.shortcuts.claims_f10()
                {
                    return self.request_menu_bar(super::menu_bar::Menu::File);
                }
                if shift {
                    let now = Instant::now();
                    let pressed_twice = self.shortcuts.last_shift.is_some_and(|previous| {
                        now.duration_since(previous) <= DOUBLE_PRESS_WINDOW
                    });
                    if pressed_twice {
                        self.shortcuts.last_shift = None;
                        if !settings && self.window_id == Some(id) {
                            let message = Message::SearchEverywhere(
                                search_everywhere::Event::Open(search_everywhere::Scope::All),
                            );
                            return self.update(Message::WindowShortcut(id, Box::new(message)));
                        }
                    } else {
                        self.shortcuts.last_shift = Some(now);
                    }
                }
                let message = key_message(
                    &key,
                    physical_key,
                    modifiers,
                    &self.workspace.preferences.shortcuts,
                );
                let message = message.or_else(|| {
                    if settings || self.window_id != Some(id) {
                        return None;
                    }
                    self.comparison_shortcut(&key, modifiers)
                });
                if let Some(message) = message {
                    return self.update(Message::WindowShortcut(id, Box::new(message)));
                }
            }
            _ => {}
        }
        Task::none()
    }
}

#[cfg(test)]
mod tests;

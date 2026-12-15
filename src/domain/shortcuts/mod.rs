//! Store unique source and tab shortcuts independently of keyboard frameworks.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub(crate) enum Command {
    DuplicateLine,
    FormatCode,
    CompleteSymbol,
    RenameSymbol,
    FindUsages,
    QuickDocumentation,
    GoToDefinition,
    GoToTypeDefinition,
    GoToImplementation,
    CallHierarchy,
    ParameterInfo,
    GoToLine,
    NavigateBack,
    NavigateForward,
    GoToFile,
    RecentFiles,
    RecentLocations,
    NavigationBar,
    FocusToolbar,
    Bookmarks,
    Structure,
    ToggleBookmark,
    OpenWorkingSource,
    PreviousChange,
    NextChange,
    FileStructure,
    ProjectSymbols,
    Dependencies,
    Problems,
    NextProblem,
    PreviousProblem,
    CodeActions,
    SymbolPackage,
    DebugAtCaret,
    DebugContinue,
    DebugNext,
    DebugInto,
    DebugOut,

    RunTest,
    Search,
    FindInFiles,
    ReplaceInFile,
    NextMatch,
    PreviousMatch,
    SaveFile,
    Copy,
    SelectAll,
    OpenTabs,
    TabActions,
    MoveTabLeft,
    MoveTabRight,
    PreviousTab,
    NextTab,
    CloseTab,
    ReopenTab,
    DeploymentCompare,
    DeploymentUpload,
    FindAction,
    NotificationHistory,
    FileHistory,
    CommitGroup,
    CommitSettings,
    CommitHistory,
    CommitAmend,
    CommitRollback,
    ProjectFiles,
    WorkingChanges,
    Git,
    Terminal,
    Docker,
    Pipelines,
}

impl Command {
    pub(crate) const ALL: [Self; 71] = [
        Self::DuplicateLine,
        Self::FormatCode,
        Self::CompleteSymbol,
        Self::RenameSymbol,
        Self::FindUsages,
        Self::QuickDocumentation,
        Self::GoToDefinition,
        Self::GoToTypeDefinition,
        Self::GoToImplementation,
        Self::CallHierarchy,
        Self::ParameterInfo,
        Self::GoToLine,
        Self::NavigateBack,
        Self::NavigateForward,
        Self::GoToFile,
        Self::RecentFiles,
        Self::RecentLocations,
        Self::NavigationBar,
        Self::FocusToolbar,
        Self::Bookmarks,
        Self::Structure,
        Self::ToggleBookmark,
        Self::OpenWorkingSource,
        Self::PreviousChange,
        Self::NextChange,
        Self::FileStructure,
        Self::ProjectSymbols,
        Self::Dependencies,
        Self::Problems,
        Self::NextProblem,
        Self::PreviousProblem,
        Self::CodeActions,
        Self::SymbolPackage,
        Self::RunTest,
        Self::DebugAtCaret,
        Self::DebugContinue,
        Self::DebugNext,
        Self::DebugInto,
        Self::DebugOut,
        Self::Search,
        Self::FindInFiles,
        Self::ReplaceInFile,
        Self::NextMatch,
        Self::PreviousMatch,
        Self::SaveFile,
        Self::Copy,
        Self::SelectAll,
        Self::OpenTabs,
        Self::TabActions,
        Self::MoveTabLeft,
        Self::MoveTabRight,
        Self::PreviousTab,
        Self::NextTab,
        Self::CloseTab,
        Self::ReopenTab,
        Self::DeploymentCompare,
        Self::DeploymentUpload,
        Self::FindAction,
        Self::NotificationHistory,
        Self::FileHistory,
        Self::CommitGroup,
        Self::CommitSettings,
        Self::CommitHistory,
        Self::CommitAmend,
        Self::CommitRollback,
        Self::ProjectFiles,
        Self::WorkingChanges,
        Self::Git,
        Self::Terminal,
        Self::Docker,
        Self::Pipelines,
    ];

    pub(crate) fn commit_tool(self) -> bool {
        matches!(
            self,
            Self::CommitGroup
                | Self::CommitSettings
                | Self::CommitHistory
                | Self::CommitAmend
                | Self::CommitRollback
        )
    }

    pub(crate) fn default_binding(self) -> Binding {
        let commit_tool = self.commit_tool();
        Binding {
            key: match self {
                Self::CommitGroup => "G",
                Self::CommitSettings => "K",
                Self::CommitHistory | Self::FileHistory => "Y",
                Self::CommitAmend => "M",
                Self::CommitRollback => "Z",
                Self::FindAction => "P",
                Self::NotificationHistory => "8",
                Self::ProjectFiles => "1",
                Self::WorkingChanges => "9",
                Self::Git => "3",
                Self::Terminal => "4",
                Self::Docker => "5",
                Self::Pipelines => "6",

                Self::DuplicateLine => "D",
                Self::FormatCode => "L",
                Self::CompleteSymbol => "Space",
                Self::RenameSymbol => "F2",
                Self::FindUsages => "F7",
                Self::QuickDocumentation => "Q",
                Self::GoToDefinition | Self::GoToTypeDefinition | Self::GoToImplementation => "B",
                Self::CodeActions => "Enter",
                Self::Problems => "M",
                Self::NextProblem | Self::PreviousProblem => "F2",
                Self::ParameterInfo | Self::SymbolPackage => "P",
                Self::GoToLine if cfg!(target_os = "macos") => "L",
                Self::GoToLine => "G",
                Self::OpenTabs => "J",
                Self::TabActions => "K",
                Self::NavigateBack | Self::MoveTabLeft => "BracketLeft",
                Self::NavigateForward | Self::MoveTabRight => "BracketRight",
                Self::RecentFiles | Self::RecentLocations => "E",
                Self::NavigationBar => "ArrowUp",
                Self::FocusToolbar => "F6",
                Self::Bookmarks => "2",
                Self::Structure => "7",
                Self::ToggleBookmark => "F11",
                Self::GoToFile if cfg!(target_os = "macos") => "O",
                Self::GoToFile => "N",
                Self::OpenWorkingSource => "F4",
                Self::PreviousChange | Self::NextChange => "F7",
                Self::FileStructure => "F12",
                Self::ReplaceInFile if cfg!(target_os = "macos") => "F",
                Self::CallHierarchy | Self::ReplaceInFile => "H",
                Self::NextMatch | Self::PreviousMatch if cfg!(target_os = "macos") => "G",
                Self::NextMatch | Self::PreviousMatch => "F3",
                Self::ProjectSymbols => "O",
                Self::RunTest => "R",
                Self::DebugAtCaret => "F5",
                Self::DebugNext | Self::DebugOut => "F8",
                Self::DebugContinue | Self::DebugInto => "F9",
                Self::Dependencies => "D",
                Self::Search | Self::FindInFiles => "F",
                Self::Copy | Self::DeploymentCompare => "C",
                Self::SelectAll | Self::DeploymentUpload => "A",
                Self::SaveFile => "S",
                Self::NextTab | Self::PreviousTab => "Tab",
                Self::CloseTab => "W",
                Self::ReopenTab => "T",
            }
            .to_owned(),
            control: commit_tool
                || matches!(
                    self,
                    Self::NextTab
                        | Self::PreviousTab
                        | Self::CompleteSymbol
                        | Self::QuickDocumentation
                        | Self::CallHierarchy
                )
                || (!cfg!(target_os = "macos")
                    && !matches!(
                        self,
                        Self::FindUsages
                            | Self::CodeActions
                            | Self::NextMatch
                            | Self::PreviousMatch
                            | Self::ToggleBookmark
                            | Self::OpenWorkingSource
                            | Self::PreviousChange
                            | Self::NextChange
                            | Self::NextProblem
                            | Self::PreviousProblem
                            | Self::DebugContinue
                            | Self::DebugNext
                            | Self::DebugInto
                            | Self::DebugOut
                    )),
            super_key: !commit_tool
                && !matches!(
                    self,
                    Self::NextTab
                        | Self::PreviousTab
                        | Self::CompleteSymbol
                        | Self::QuickDocumentation
                        | Self::CallHierarchy
                        | Self::FindUsages
                        | Self::CodeActions
                        | Self::OpenWorkingSource
                        | Self::ToggleBookmark
                        | Self::PreviousChange
                        | Self::NextChange
                        | Self::NextProblem
                        | Self::PreviousProblem
                        | Self::DebugContinue
                        | Self::DebugNext
                        | Self::DebugInto
                        | Self::DebugOut
                )
                && cfg!(target_os = "macos"),
            alt: commit_tool
                || (self == Self::ReplaceInFile && cfg!(target_os = "macos"))
                || matches!(
                    self,
                    Self::FormatCode
                        | Self::FindUsages
                        | Self::CodeActions
                        | Self::GoToImplementation
                        | Self::CallHierarchy
                        | Self::ProjectSymbols
                        | Self::SymbolPackage
                        | Self::Dependencies
                ),
            shift: matches!(
                self,
                Self::OpenTabs
                    | Self::TabActions
                    | Self::MoveTabLeft
                    | Self::MoveTabRight
                    | Self::PreviousTab
                    | Self::FindAction
                    | Self::NotificationHistory
                    | Self::FileHistory
                    | Self::GoToTypeDefinition
                    | Self::RunTest
                    | Self::Problems
                    | Self::PreviousProblem
                    | Self::DebugOut
                    | Self::DebugInto
                    | Self::Dependencies
                    | Self::PreviousMatch
                    | Self::FindInFiles
                    | Self::RecentLocations
                    | Self::GoToFile
                    | Self::ReopenTab
                    | Self::DeploymentCompare
                    | Self::DeploymentUpload
                    | Self::PreviousChange
            ),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Binding {
    pub key: String,
    pub control: bool,
    pub super_key: bool,
    pub alt: bool,
    pub shift: bool,
}

impl Binding {
    pub(crate) fn is_f6(&self, shift: bool) -> bool {
        self.key == "F6" && self.shift == shift && !self.alt && !self.control && !self.super_key
    }

    pub(crate) fn valid(&self) -> bool {
        if self.key == "Space" {
            return self.control || self.super_key;
        }
        if self.key == "Tab" {
            return self.control && !self.super_key && !self.alt;
        }
        let key = self.key.as_bytes();
        let supported = matches!(
            self.key.as_str(),
            "BracketLeft" | "BracketRight" | "Enter" | "ArrowUp"
        ) || (key.len() == 1
            && (key[0].is_ascii_uppercase() || key[0].is_ascii_digit()))
            || self.function_key();
        supported && (self.control || self.super_key || self.alt || self.function_key())
    }

    fn function_key(&self) -> bool {
        self.key
            .strip_prefix('F')
            .and_then(|n| n.parse::<u8>().ok())
            .is_some_and(|n| (1..=12).contains(&n) && self.key == format!("F{n}"))
    }

    pub(crate) fn reserved(&self) -> bool {
        if matches!(
            self.key.as_str(),
            "0" | "Equal" | "Minus" | "Numpad0" | "NumpadAdd" | "NumpadSubtract"
        ) && !self.alt
            && self.control != cfg!(target_os = "macos")
            && self.super_key == cfg!(target_os = "macos")
        {
            return true;
        }
        if self.key == "Comma"
            && !self.alt
            && !self.shift
            && self.control != cfg!(target_os = "macos")
            && self.super_key == cfg!(target_os = "macos")
        {
            return true;
        }
        if self.key == "F10" && self.shift && !self.control && !self.super_key && !self.alt {
            return true;
        }
        cfg!(target_os = "macos")
            && self.super_key
            && !self.control
            && !self.shift
            && (self.key == "H" || (!self.alt && self.key == "Q"))
    }

    /// Protect text input and native window closing on new assignments.
    /// Keep earlier user assignments intact when loading saved settings.
    pub(crate) fn built_in(&self) -> bool {
        if !cfg!(target_os = "macos") && self.alt && !self.shift && !self.control && !self.super_key
        {
            return self.key == "F4";
        }
        !self.alt
            && self.control != cfg!(target_os = "macos")
            && self.super_key == cfg!(target_os = "macos")
            && (self.key == "Z" || (!self.shift && matches!(self.key.as_str(), "X" | "V")))
    }

    pub(crate) fn compact_label(&self) -> String {
        if !cfg!(target_os = "macos") {
            return self.label();
        }
        let mut label = String::new();
        for (enabled, key) in [
            (self.control, '⌃'),
            (self.alt, '⌥'),
            (self.shift, '⇧'),
            (self.super_key, '⌘'),
        ] {
            if enabled {
                label.push(key);
            }
        }
        label.push_str(match self.key.as_str() {
            "ArrowUp" => "↑",
            "BracketLeft" => "[",
            "BracketRight" => "]",
            "Enter" => "↩",
            key => key,
        });
        label
    }

    pub(crate) fn label(&self) -> String {
        let mut parts = Vec::new();
        if self.control {
            parts.push("Ctrl");
        }
        if self.super_key {
            parts.push(if cfg!(target_os = "macos") {
                "Command"
            } else {
                "Super"
            });
        }
        if self.alt {
            parts.push("Alt");
        }
        if self.shift {
            parts.push("Shift");
        }
        parts.push(match self.key.as_str() {
            "ArrowUp" => "↑",
            "BracketLeft" => "[",
            "BracketRight" => "]",
            key => key,
        });
        parts.join(" + ")
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(crate) struct Shortcuts(BTreeMap<Command, Binding>);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Rejection {
    Invalid,
    Conflict,
}

impl Shortcuts {
    pub(crate) fn conflict(&self, command: Command) -> bool {
        matches!(
            command,
            Command::OpenTabs
                | Command::TabActions
                | Command::MoveTabLeft
                | Command::MoveTabRight
                | Command::NextTab
                | Command::PreviousTab
                | Command::FindAction
                | Command::NotificationHistory
                | Command::FileHistory
                | Command::CommitGroup
                | Command::CommitSettings
                | Command::CommitHistory
                | Command::CommitAmend
                | Command::CommitRollback
                | Command::ProjectFiles
                | Command::WorkingChanges
                | Command::Git
                | Command::Terminal
                | Command::Docker
                | Command::Pipelines
                | Command::ReplaceInFile
                | Command::NextMatch
                | Command::PreviousMatch
                | Command::FindInFiles
                | Command::RecentFiles
                | Command::RecentLocations
                | Command::NavigationBar
                | Command::FocusToolbar
                | Command::Bookmarks
                | Command::Structure
                | Command::ToggleBookmark
                | Command::PreviousChange
                | Command::NextChange
                | Command::DebugAtCaret
                | Command::DebugContinue
                | Command::DebugNext
                | Command::DebugInto
                | Command::DebugOut
                | Command::RunTest
                | Command::FileStructure
                | Command::ProjectSymbols
                | Command::CodeActions
                | Command::Problems
                | Command::NextProblem
                | Command::PreviousProblem
                | Command::Dependencies
                | Command::SymbolPackage
                | Command::CompleteSymbol
                | Command::RenameSymbol
                | Command::FindUsages
                | Command::QuickDocumentation
                | Command::GoToTypeDefinition
                | Command::GoToImplementation
                | Command::CallHierarchy
                | Command::ParameterInfo
        ) && !self.0.contains_key(&command)
            && self
                .0
                .iter()
                .any(|(other, binding)| *other != command && *binding == command.default_binding())
    }

    pub(crate) fn binding(&self, command: Command) -> Binding {
        self.0
            .get(&command)
            .cloned()
            .unwrap_or_else(|| command.default_binding())
    }

    /// Cmd/Ctrl+K remains available for custom assignments.
    pub(crate) fn commit_editor(&self) -> Option<Binding> {
        let binding = Binding {
            key: "K".into(),
            control: !cfg!(target_os = "macos"),
            super_key: cfg!(target_os = "macos"),
            alt: false,
            shift: false,
        };
        (!self.0.values().any(|value| *value == binding)).then_some(binding)
    }

    pub(crate) fn claims_reorder(&self, down: bool) -> bool {
        let key = if down { "ArrowDown" } else { "ArrowUp" };
        self.0
            .values()
            .any(|b| b.key == key && b.alt && b.shift && !b.control && !b.super_key)
    }

    pub(crate) fn claims_f6(&self, shift: bool) -> bool {
        self.0.values().any(|key| key.is_f6(shift))
    }

    #[cfg(any(target_os = "windows", test))]
    pub(crate) fn claims_f10(&self) -> bool {
        self.0
            .values()
            .any(|key| key.key == "F10" && !key.shift && !key.alt && !key.control && !key.super_key)
    }

    pub(crate) fn owner(&self, command: Command, binding: &Binding) -> Option<Command> {
        Command::ALL.into_iter().find(|other| {
            *other != command && self.binding(*other) == *binding && !self.conflict(*other)
        })
    }

    pub(crate) fn assign(&mut self, command: Command, binding: Binding) -> Result<(), Rejection> {
        if binding.reserved() || binding.built_in() {
            return Err(Rejection::Conflict);
        }
        if !binding.valid() {
            return Err(Rejection::Invalid);
        }
        if self.owner(command, &binding).is_some() {
            return Err(Rejection::Conflict);
        }
        if binding == command.default_binding() {
            self.0.remove(&command);
        } else {
            self.0.insert(command, binding);
        }
        Ok(())
    }

    pub(crate) fn normalize(&mut self) {
        let original = std::mem::take(&mut self.0);
        // Retain only complete, unique effective assignments, including default bindings.
        self.0 = original
            .into_iter()
            .filter(|(_, binding)| binding.valid() && !binding.reserved())
            .collect();
        loop {
            let conflict = Command::ALL.into_iter().find(|command| {
                self.0.contains_key(command)
                    && Command::ALL.into_iter().any(|other| {
                        other != *command
                            && !self.conflict(other)
                            && self.binding(other) == self.binding(*command)
                    })
            });
            let Some(command) = conflict else {
                break;
            };
            self.0.remove(&command);
        }
    }
}

#[cfg(test)]
mod tests;

use super::{App, Message as AppMessage, Navigation};
use crate::{
    domain::workspace::{ProjectSelection, Workspace},
    infrastructure::workspace,
};
use iced::{Task, widget::operation};
use std::{path::PathBuf, time::Instant};

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum ProjectMenuPage {
    Actions,
    Destinations(Option<iced::Rectangle>),
    ConfirmRemoval,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Menu {
    Context(iced::Point),
    AddProject {
        parent: Option<iced::Point>,
        anchor: Option<iced::Rectangle>,
    },
}

impl Menu {
    pub(crate) fn parent(self) -> Option<iced::Point> {
        match self {
            Self::Context(point) => Some(point),
            Self::AddProject { parent, .. } => parent,
        }
    }
}

pub(crate) fn add_project_id(index: usize, from_context: bool) -> iced::widget::Id {
    if from_context {
        iced::widget::Id::new("space-menu-add-project")
    } else {
        iced::widget::Id::from(format!("space-add-project-{index}"))
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Draft {
    pub editing: Option<usize>,
    pub name: String,
    pub directories: Vec<PathBuf>,
}

#[derive(Debug, Clone)]
pub(crate) enum Message {
    New,
    Edit(usize),
    RequestDelete(usize),
    ConfirmDelete,
    CancelDelete,
    ArchiveSpace(usize),
    ArchiveProject(usize, PathBuf),
    RestoreSpace(usize),
    RestoreProject(usize, PathBuf),
    SidebarMenu(Option<iced::Point>),
    OpenArchive,
    NameChanged(String),
    PickProject(Option<usize>),
    ProjectsPicked(u64, Option<usize>, Vec<PathBuf>),
    RemoveProject(usize),
    MoveProject(Option<usize>, usize, usize),
    MoveInAllProjects(usize, usize),
    MoveSpace(usize, usize),
    DropProject {
        source: usize,
        path: PathBuf,
        target: usize,
        before: Option<PathBuf>,
    },
    ScrollSpaces(f32),
    ScrollProjects(Option<usize>, f32),
    Create,
    Cancel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ArchivedEntry {
    Space(usize),
    Project(usize, PathBuf),
}

impl ArchivedEntry {
    fn name<'a>(&self, workspace: &'a Workspace) -> Option<&'a str> {
        match self {
            Self::Space(index) => Some(&workspace.archived_spaces.get(*index)?.name),
            Self::Project(index, path) => workspace
                .spaces
                .get(*index)?
                .archived_projects
                .iter()
                .find(|project| &project.directory == path)
                .map(|project| project.name.as_str()),
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) enum ArchiveDelete {
    Request(ArchivedEntry),
    Confirm(u64),
    Cancel,
}

impl App {
    pub(crate) fn archive_delete_target(&self) -> Option<(u64, &ArchivedEntry, &str)> {
        let entry = self.archive_delete_confirmation.as_ref()?;
        Some((
            self.archive_delete_request,
            entry,
            entry.name(&self.workspace)?,
        ))
    }

    pub(super) fn update_archive_delete(&mut self, event: ArchiveDelete) -> Task<AppMessage> {
        match event {
            ArchiveDelete::Request(entry)
                if self.loaded
                    && self.settings_tab == super::SettingsTab::Archive
                    && self.archive_delete_target().is_none()
                    && entry.name(&self.workspace).is_some() =>
            {
                self.archive_delete_request += 1;
                self.archive_delete_confirmation = Some(entry);
            }
            ArchiveDelete::Confirm(request)
                if self.settings_tab == super::SettingsTab::Archive
                    && self.archive_delete_request == request =>
            {
                let Some(entry) = self.archive_delete_confirmation.take() else {
                    return Task::none();
                };
                let deleted = match entry {
                    ArchivedEntry::Space(index) => self.workspace.delete_archived_space(index),
                    ArchivedEntry::Project(index, path) => {
                        self.workspace.delete_archived_project(index, &path)
                    }
                };
                if deleted {
                    return self.save();
                }
            }
            ArchiveDelete::Cancel => self.archive_delete_confirmation = None,
            _ => {}
        }
        Task::none()
    }

    pub(super) fn toggle_project_selection(&mut self, space: usize, path: PathBuf) {
        if !self
            .workspace
            .spaces
            .get(space)
            .is_some_and(|group| group.projects.iter().any(|p| p.directory == path))
        {
            return;
        }
        let selection = self.project_selection.get_or_insert_with(|| {
            self.workspace
                .selected_space
                .zip(self.workspace.directory())
                .map(|(space, path)| ProjectSelection::single(space, path.clone()))
                .unwrap_or_default()
        });
        selection.toggle(space, path);
    }

    pub(crate) fn project_menu_selection(&self) -> Option<ProjectSelection> {
        let (space, path, _) = self.project_menu.as_ref()?;
        Some(self.project_selection_for(*space, path))
    }

    pub(crate) fn project_selection_for(
        &self,
        space: usize,
        path: &std::path::Path,
    ) -> ProjectSelection {
        self.project_selection
            .as_ref()
            .filter(|set| set.contains(space, path))
            .cloned()
            .unwrap_or_else(|| ProjectSelection::single(space, path.to_path_buf()))
    }

    pub(super) fn change_selected_projects(
        &mut self,
        destination: Option<usize>,
    ) -> Task<AppMessage> {
        let Some(selection) = self.project_menu_selection() else {
            return Task::none();
        };
        if destination.is_none()
            && selection.len() > 1
            && self.project_menu_page != ProjectMenuPage::ConfirmRemoval
        {
            return Task::none();
        }
        self.change_projects(&selection, destination, None)
    }

    fn change_projects(
        &mut self,
        selection: &ProjectSelection,
        destination: Option<usize>,
        before: Option<&std::path::Path>,
    ) -> Task<AppMessage> {
        if self.picking
            || self.space_draft.is_some()
            || self.auth_dialog.is_some()
            || self.modules.git.git_actions.has_dialog()
            || self.modules.git.git_actions.pending
        {
            return Task::none();
        }
        let previous = self.workspace.directory().cloned();
        if !self
            .workspace
            .move_or_remove_projects(selection, destination, before)
        {
            return Task::none();
        }
        self.project_menu = None;
        self.space_menu = None;
        self.header_projects = self
            .header_projects
            .filter(|(space, _)| self.workspace.selected_space == Some(*space));
        self.project_selection = None;
        if let Some(target) = destination {
            self.set_space_collapsed(target, false, Instant::now());
        }
        let load = self.sync_changed_projects(previous);
        Task::batch([load, self.save()])
    }

    fn sync_changed_projects(&mut self, previous: Option<PathBuf>) -> Task<AppMessage> {
        let load = if self.workspace.directory() != previous.as_ref() {
            self.load_directory()
        } else {
            self.modules
                .deployment
                .sync_context(self.workspace.selected_space, previous.as_deref());
            Task::none()
        };
        let exists = |root: &std::path::Path| {
            self.workspace.spaces.iter().any(|space| {
                space
                    .projects
                    .iter()
                    .any(|project| project.directory == root)
            })
        };
        self.modules.terminal.retain_projects(exists);
        self.modules.kubernetes.retain_projects(exists);
        load
    }

    pub(super) fn open_space(&mut self, directories: Vec<PathBuf>) -> Task<AppMessage> {
        self.repository_menu = None;
        self.header_projects = None;
        self.tabs.menu = None;
        self.space_menu = None;
        self.project_menu = None;
        self.spaces_sidebar_menu = None;
        self.space_draft = Some(Draft {
            directories,
            ..Draft::default()
        });
        self.space_request += 1;
        operation::focus("space-name")
    }

    pub(super) fn update_space(&mut self, message: Message) -> Task<AppMessage> {
        if self.modules.git.git_actions.has_dialog()
            || self.project_add.is_some()
            || self.search_everywhere.dialog.is_some()
        {
            return Task::none();
        }
        if self.space_delete_confirmation.is_some()
            && !matches!(
                message,
                Message::ConfirmDelete | Message::CancelDelete | Message::Cancel
            )
        {
            return Task::none();
        }
        match message {
            Message::New if self.loaded && !self.picking && self.auth_dialog.is_none() => {
                return self.open_space(Vec::new());
            }
            Message::Edit(index) if self.loaded && !self.picking && self.auth_dialog.is_none() => {
                let Some(space) = self.workspace.spaces.get(index) else {
                    return Task::none();
                };
                self.space_menu = None;
                self.project_menu = None;
                self.tabs.menu = None;
                self.repository_menu = None;
                self.space_draft = Some(Draft {
                    editing: Some(index),
                    name: space.name.clone(),
                    directories: space
                        .projects
                        .iter()
                        .map(|project| project.directory.clone())
                        .collect(),
                });
                self.space_request += 1;
                return operation::focus("space-name");
            }
            Message::RequestDelete(index) if self.can_change_space_membership() => {
                if index < self.workspace.spaces.len()
                    && self
                        .space_draft
                        .as_ref()
                        .is_none_or(|draft| draft.editing == Some(index))
                {
                    self.space_menu = None;
                    self.header_projects = None;
                    self.space_delete_confirmation = Some(index);
                }
            }
            Message::ConfirmDelete => {
                if let Some(index) = self.space_delete_confirmation {
                    return self.hide_space(index, false);
                }
            }
            Message::ArchiveSpace(index) => return self.hide_space(index, true),
            Message::ArchiveProject(index, path) if self.can_change_space_membership() => {
                let previous = self.workspace.directory().cloned();
                if self.workspace.archive_project(index, &path) {
                    return self.finish_membership_change(previous);
                }
            }
            Message::RestoreSpace(index) if self.can_change_space_membership() => {
                let previous = self.workspace.directory().cloned();
                if self.workspace.restore_space(index) {
                    self.archive_delete_confirmation = None;
                    return self.finish_membership_change(previous);
                }
            }
            Message::RestoreProject(index, path) if self.can_change_space_membership() => {
                let previous = self.workspace.directory().cloned();
                if self.workspace.restore_project(index, &path) {
                    return self.finish_membership_change(previous);
                }
            }
            Message::SidebarMenu(point) => {
                if point.is_none()
                    || (self.loaded
                        && !self.picking
                        && self.space_draft.is_none()
                        && self.auth_dialog.is_none())
                {
                    self.space_menu = None;
                    self.project_menu = None;
                    self.header_projects = None;
                    self.files.menu = None;
                    self.modules.git.git_actions.close_menu();
                    self.spaces_sidebar_menu = point;
                }
            }
            Message::OpenArchive => {
                self.spaces_sidebar_menu = None;
                self.settings_tab = super::SettingsTab::Archive;
                return self.open_settings();
            }
            Message::NameChanged(name) => {
                if let Some(draft) = self.space_draft.as_mut() {
                    draft.name = name;
                }
            }
            Message::PickProject(space) if self.loaded && !self.picking => {
                if space.is_some_and(|index| index >= self.workspace.spaces.len())
                    || (space.is_none() && self.space_draft.is_none())
                {
                    return Task::none();
                }
                self.picking = true;
                self.space_request += 1;
                let request = self.space_request;
                return Task::perform(workspace::choose_directories(), move |directories| {
                    AppMessage::Space(Message::ProjectsPicked(request, space, directories))
                });
            }
            Message::ProjectsPicked(request, space, directories)
                if request == self.space_request =>
            {
                self.picking = false;
                if let Some(space) = space {
                    let mut added = false;
                    for directory in directories {
                        added |= self.workspace.add_project(space, directory);
                    }
                    if added {
                        self.navigation = Navigation::Projects;
                        return Task::batch([self.load_directory(), self.save()]);
                    }
                } else if let Some(draft) = self.space_draft.as_mut() {
                    for directory in directories {
                        if !draft.directories.contains(&directory) {
                            draft.directories.push(directory);
                        }
                    }
                }
            }
            Message::DropProject {
                source,
                path,
                target,
                before,
            } if self.loaded => {
                let selection = self.project_selection_for(source, &path);
                return self.change_projects(&selection, Some(target), before.as_deref());
            }
            Message::MoveSpace(from, to)
                if self.loaded
                    && !self.picking
                    && self.auth_dialog.is_none()
                    && self.space_draft.is_none() =>
            {
                if self.workspace.move_space(from, to) {
                    self.cancel_archived_project_deletion();
                    self.project_selection = None;
                    self.remap_space_indices(|index| {
                        Some(crate::domain::workspace::moved_index(index, from, to))
                    });
                    self.space_menu = None;
                    self.project_menu = None;
                    return self.save();
                }
            }
            Message::ScrollSpaces(offset) => {
                return operation::scroll_by(
                    if self.show_all_projects {
                        "all-projects-browser"
                    } else {
                        "project-browser"
                    },
                    operation::AbsoluteOffset { x: 0., y: offset },
                );
            }
            Message::MoveInAllProjects(from, to)
                if self.loaded
                    && self.show_all_projects
                    && !self.picking
                    && self.space_draft.is_none()
                    && self.auth_dialog.is_none() =>
            {
                if self.workspace.move_in_all_projects(from, to) {
                    return self.save();
                }
            }
            Message::MoveProject(space, from, to)
                if self.loaded && !self.picking && self.auth_dialog.is_none() =>
            {
                if let Some(space) = space {
                    if self.space_draft.is_none() && self.workspace.move_project(space, from, to) {
                        return self.save();
                    }
                } else if let Some(draft) = self.space_draft.as_mut()
                    && from < draft.directories.len()
                    && to < draft.directories.len()
                    && from != to
                {
                    let directory = draft.directories.remove(from);
                    draft.directories.insert(to, directory);
                }
            }
            Message::ScrollProjects(space, offset) if !self.picking => {
                let id = if space.is_some() && self.space_draft.is_none() {
                    "project-browser"
                } else if space.is_none() && self.space_draft.is_some() {
                    "space-project-list"
                } else {
                    return Task::none();
                };
                return operation::scroll_by(id, operation::AbsoluteOffset { x: 0., y: offset });
            }
            Message::RemoveProject(index) if !self.picking => {
                if let Some(draft) = self.space_draft.as_mut()
                    && index < draft.directories.len()
                {
                    draft.directories.remove(index);
                }
            }
            Message::Create if self.loaded && !self.picking => {
                if self
                    .space_draft
                    .as_ref()
                    .is_none_or(|draft| draft.name.trim().is_empty())
                {
                    return Task::none();
                }
                let previous = self.workspace.directory().cloned();
                self.project_selection = None;
                if let Some(draft) = self.space_draft.take() {
                    if let Some(index) = draft.editing {
                        self.workspace
                            .update_space(index, draft.name, draft.directories);
                    } else {
                        self.workspace.create_space(draft.name, draft.directories);
                        self.navigation = Navigation::Projects;
                    }
                }
                let load = self.sync_changed_projects(previous);
                return Task::batch([load, self.save()]);
            }
            Message::Cancel | Message::CancelDelete if self.space_delete_confirmation.is_some() => {
                self.space_delete_confirmation = None;
                if self.space_draft.is_some() {
                    return operation::focus("space-name");
                }
            }
            Message::Cancel if self.space_draft.is_some() => {
                self.space_draft = None;
                self.space_request += 1;
                self.picking = false;
            }
            _ => {}
        }
        Task::none()
    }

    pub(super) fn can_change_space_membership(&self) -> bool {
        self.loaded
            && !self.picking
            && self.auth_dialog.is_none()
            && !self.modules.git.git_actions.pending
    }

    fn hide_space(&mut self, index: usize, archive: bool) -> Task<AppMessage> {
        if !self.can_change_space_membership() {
            return Task::none();
        }
        let previous = self.workspace.directory().cloned();
        let changed = if archive {
            self.workspace.archive_space(index)
        } else {
            self.workspace.remove_space(index)
        };
        if !changed {
            return Task::none();
        }
        self.cancel_archived_project_deletion();
        self.space_draft = None;
        self.space_delete_confirmation = None;
        self.space_request += 1;
        self.remap_space_indices(|space| {
            (space != index).then(|| space - usize::from(space > index))
        });
        self.finish_membership_change(previous)
    }

    fn cancel_archived_project_deletion(&mut self) {
        if matches!(
            self.archive_delete_confirmation,
            Some(ArchivedEntry::Project(..))
        ) {
            self.archive_delete_confirmation = None;
        }
    }

    fn finish_membership_change(&mut self, previous: Option<PathBuf>) -> Task<AppMessage> {
        self.project_selection = None;
        self.space_menu = None;
        self.project_menu = None;
        self.header_projects = None;
        let load = self.sync_changed_projects(previous);
        Task::batch([load, self.save()])
    }
}

#[cfg(test)]
mod tests;

//! Apply remembered confirmation choices through the normal action handlers.

use super::{App, Message, editor, files, spaces, store};
use crate::{
    domain::confirmation::{Choice, Kind, Unsaved},
    i18n::Key,
    ui::modal::Confirmation,
};
use iced::Task;
use std::collections::BTreeSet;

#[derive(Default)]
pub(super) struct State {
    staged: BTreeSet<Kind>,
}

impl App {
    pub(crate) fn confirmation(&self, kind: Kind) -> Confirmation<Message> {
        self.confirmation_for(kind, Message::Confirmation)
    }

    pub(crate) fn confirmation_for<M>(
        &self,
        kind: Kind,
        dispatch: fn(Choice<M>) -> M,
    ) -> Confirmation<M> {
        Confirmation {
            kind,
            checked: self.confirmation_state.staged.contains(&kind),
            dispatch,
        }
    }

    pub(crate) fn staged_confirmations(&self) -> &BTreeSet<Kind> {
        &self.confirmation_state.staged
    }

    pub(super) fn confirmation_input(
        &mut self,
        message: Message,
    ) -> Result<(Message, bool), Task<Message>> {
        let Message::Confirmation(choice) = message else {
            return Ok((message, false));
        };
        match choice {
            Choice::Reset => {
                self.workspace.preferences.confirmations = Default::default();
                self.confirmation_state.staged.clear();
                Err(self.save())
            }
            Choice::Remember(kind, enabled) => {
                if !self.dialog_dismissing()
                    && self
                        .pending_confirmations()
                        .iter()
                        .any(|(active, _)| *active == kind)
                {
                    if enabled {
                        self.confirmation_state.staged.insert(kind);
                    } else {
                        self.confirmation_state.staged.remove(&kind);
                    }
                }
                Err(Task::none())
            }
            Choice::Accept(kind, message) => {
                let pending = self.pending_confirmations();
                let Some(accept) =
                    pending.into_iter().find_map(
                        |(active, accept)| {
                            if active == kind { accept } else { None }
                        },
                    )
                else {
                    return Err(Task::none());
                };
                let remembered = self.confirmation_state.staged.remove(&kind);
                let preferences = &mut self.workspace.preferences.confirmations;
                if kind == Kind::UnsavedEditor {
                    let decision = match *message {
                        Message::Editor(editor::Event::SaveAll) => Unsaved::Save,
                        Message::Editor(editor::Event::Discard) => Unsaved::Discard,
                        _ => return Err(Task::none()),
                    };
                    if remembered {
                        preferences.unsaved = Some(decision);
                    }
                    Ok((*message, remembered))
                } else {
                    if remembered {
                        preferences.skipped.insert(kind);
                    }
                    Ok((accept, remembered))
                }
            }
        }
    }

    pub(super) fn remembered_confirmation_windows(&self) -> Vec<Kind> {
        if self.workspace.preferences.confirmations.is_empty() {
            Vec::new()
        } else {
            self.pending_confirmations()
                .into_iter()
                .map(|(kind, _)| kind)
                .collect()
        }
    }

    pub(super) fn apply_remembered_confirmations(
        &mut self,
        previous: &[Kind],
        mut task: Task<Message>,
    ) -> Task<Message> {
        if self.workspace.preferences.confirmations.is_empty()
            && self.confirmation_state.staged.is_empty()
        {
            return task;
        }
        let mut seen = previous.to_vec();
        loop {
            let pending = self.pending_confirmations();
            self.confirmation_state
                .staged
                .retain(|kind| pending.iter().any(|(active, _)| kind == active));
            let preferences = &self.workspace.preferences.confirmations;
            let next = pending.into_iter().find_map(|(kind, action)| {
                if !seen.contains(&kind)
                    && (preferences.skipped.contains(&kind)
                        || (kind == Kind::UnsavedEditor && preferences.unsaved.is_some()))
                {
                    action.map(|action| (kind, action))
                } else {
                    None
                }
            });
            let Some((kind, action)) = next else {
                return task;
            };
            seen.push(kind);
            task = Task::batch([task, self.handle_message(action)]);
        }
    }

    fn pending_confirmations(&self) -> Vec<(Kind, Option<Message>)> {
        use super::modules::{deployment_message, docker_message, kubernetes_message};
        use crate::modules::{
            ModuleId, deployment, docker,
            git::actions::{Message as Git, bulk, history},
            kubernetes,
        };

        let mut pending = Vec::new();
        let mut add = |kind, ready: bool, action| pending.push((kind, ready.then_some(action)));
        if self
            .files
            .operations
            .draft
            .as_ref()
            .is_some_and(|draft| draft.title == Key::FileTrash)
        {
            add(
                Kind::FileTrash,
                !self.files.operations.busy && self.editor.pending.is_none(),
                files::operations::message(files::operations::Event::Confirm),
            );
        }
        if self.space_delete_confirmation.is_some() {
            add(
                Kind::DeleteSpace,
                self.can_change_space_membership(),
                Message::Space(spaces::Message::ConfirmDelete),
            );
        }
        if let Some((request, target, _)) = self.archive_delete_target() {
            let kind = match target {
                spaces::ArchivedEntry::Space(_) => Kind::DeleteArchivedSpace,
                spaces::ArchivedEntry::Project(_, _) => Kind::DeleteArchivedProject,
            };
            add(
                kind,
                true,
                Message::ArchiveDelete(spaces::ArchiveDelete::Confirm(request)),
            );
        }
        if self.project_menu.is_some()
            && self.project_menu_page == spaces::ProjectMenuPage::ConfirmRemoval
        {
            add(
                Kind::RemoveProjects,
                self.can_change_space_membership(),
                Message::RemoveProjectFromSpace,
            );
        }
        if self.store.confirm_remove
            && let Some(id) = &self.store.expanded
        {
            let kind = if self.store.registry.packages.contains_key(id) {
                Kind::RemoveStorePackage
            } else {
                Kind::RemoveExternalModule
            };
            add(
                kind,
                !self.store.busy && !self.modules.external.installing,
                Message::Store(store::Event::ConfirmRemove(id.clone())),
            );
        }
        if self
            .editor
            .pending
            .as_deref()
            .is_some_and(|message| files::operations::request(message).is_none())
        {
            let event = match self.workspace.preferences.confirmations.unsaved {
                Some(Unsaved::Discard) => editor::Event::Discard,
                _ => editor::Event::SaveAll,
            };
            let ready = !self.editor.saving_all
                && !self
                    .tabs
                    .files
                    .iter()
                    .any(|tab| tab.editor.as_ref().is_some_and(|buffer| buffer.saving));
            add(Kind::UnsavedEditor, ready, Message::Editor(event));
        }
        let git = &self.modules.git.git_actions;
        if self.module_enabled(ModuleId::Git) {
            if let Some(kind) = git.dialog.as_ref().and_then(|dialog| dialog.confirmation()) {
                add(kind, !git.pending, Message::Git(Git::Submit));
            }
            if let Some(dialog) = git.bulk.dialog.as_ref()
                && let Some(kind) = dialog.confirmation()
            {
                add(
                    kind,
                    !git.pending && !dialog.targets.is_empty(),
                    Message::Git(Git::Bulk(bulk::Event::Submit)),
                );
            }
            if let Some(kind) = git
                .history
                .dialog
                .as_ref()
                .and_then(|dialog| dialog.confirmation())
            {
                add(
                    kind,
                    !git.pending,
                    Message::Git(Git::History(Box::new(history::Event::Submit))),
                );
            }
        }
        let docker = &self.modules.docker;
        if self.module_enabled(ModuleId::Docker) {
            if let Some((kind, ready)) = docker.confirmation() {
                add(kind, ready, docker_message(docker::Event::Submit));
            }
            if let Some((kind, ready)) = docker.registry_confirmation() {
                add(
                    kind,
                    ready,
                    docker_message(docker::Event::Registry(docker::registry::Event::Confirm)),
                );
            }
        }
        if self.module_enabled(ModuleId::Kubernetes)
            && let Some((kind, ready)) = self.modules.kubernetes.confirmation()
        {
            add(kind, ready, kubernetes_message(kubernetes::Event::Confirm));
        }
        let state = &self.modules.deployment;
        if self.module_enabled(ModuleId::Deployment) {
            if state.pending.is_some() {
                add(
                    Kind::DeploymentDiscard,
                    true,
                    deployment_message(deployment::Event::DiscardChanges),
                );
            }
            if let Some(ready) = state.replace_confirmation() {
                add(
                    Kind::DeploymentReplaceDownload,
                    ready,
                    deployment_message(deployment::Event::ConfirmDownload),
                );
            }
        }
        pending
    }
}

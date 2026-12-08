//! Coordinate the NestJS generator with the file menu and terminal.

use crate::{
    app::{App, Message},
    domain::nestjs::{Options, Schematic},
    i18n::Key,
    infrastructure::nestjs::{Command, Error, Workspace},
    modules::ModuleId,
};
use iced::{Task, widget::operation};
use std::path::PathBuf;

const NAME_INPUT: &str = "nestjs-generator-name";

#[derive(Debug, Clone)]
pub(crate) enum Event {
    Located(u64, PathBuf, Option<Workspace>),
    Open(Schematic),
    Close,
    Schematic(Schematic),
    Name(String),
    Project(Option<String>),
    Flat(Option<bool>),
    Spec(Option<bool>),
    SkipImport(bool),
    DryRun(bool),
    Run,
    Ready(u64, Result<Command, Error>),
}

#[derive(Default)]
pub(crate) struct State {
    sequence: u64,
    pub workspace: Option<Workspace>,
    pub draft: Option<Draft>,
}

impl State {
    pub(super) fn reset(&mut self) {
        self.sequence = self.sequence.wrapping_add(1);
        self.workspace = None;
        self.draft = None;
    }
}

pub(crate) struct Draft {
    pub workspace: Workspace,
    pub project: Option<String>,
    pub schematic: Schematic,
    pub name: String,
    pub options: Options,
    pub pending: bool,
    pub error: Option<Key>,
}

pub(crate) fn message(event: Event) -> Message {
    Message::Files(super::Event::Nestjs(event))
}

impl App {
    fn nestjs_enabled(&self) -> bool {
        self.module_enabled(ModuleId::Terminal)
            && self
                .editor
                .packs
                .iter()
                .any(|pack| pack.enabled && pack.profile.id == "nestjs")
    }

    pub(super) fn discover_nestjs_context(&mut self) -> Task<Message> {
        self.files.nestjs.reset();
        if !self.nestjs_enabled() {
            return Task::none();
        }
        let Some(root) = self.workspace.directory().cloned() else {
            return Task::none();
        };
        let Some(menu) = &self.files.menu else {
            return Task::none();
        };
        let path = menu.path.clone();
        if path
            .components()
            .any(|part| part.as_os_str().eq_ignore_ascii_case(".git"))
        {
            return Task::none();
        }
        let inspected = path.clone();
        let sequence = self.files.nestjs.sequence;
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || Workspace::discover(&root, &inspected).ok())
                    .await
                    .ok()
                    .flatten()
            },
            move |workspace| message(Event::Located(sequence, path.clone(), workspace)),
        )
    }

    pub(super) fn update_nestjs(&mut self, event: Event) -> Task<Message> {
        match event {
            Event::Located(sequence, path, workspace) => {
                if self.files.nestjs.sequence == sequence
                    && self
                        .files
                        .menu
                        .as_ref()
                        .is_some_and(|menu| menu.path == path)
                    && self.nestjs_enabled()
                {
                    self.files.nestjs.workspace = workspace;
                }
                return Task::none();
            }
            Event::Open(schematic) => {
                if !self.nestjs_enabled() || self.files.menu.take().is_none() {
                    return Task::none();
                }
                let state = &mut self.files.nestjs;
                let Some(workspace) = state.workspace.take() else {
                    return Task::none();
                };
                state.draft = Some(Draft {
                    project: workspace.default_project().map(str::to_owned),
                    workspace,
                    schematic,
                    name: String::new(),
                    options: Options::default(),
                    pending: false,
                    error: None,
                });
                return operation::focus(NAME_INPUT);
            }
            Event::Close => {
                self.files.nestjs.reset();
                return Task::none();
            }
            Event::Ready(sequence, result) => {
                let enabled = self.nestjs_enabled();
                let state = &mut self.files.nestjs;
                if state.sequence != sequence {
                    return Task::none();
                }
                let Some(draft) = state.draft.as_mut().filter(|draft| draft.pending) else {
                    return Task::none();
                };
                draft.pending = false;
                match result {
                    Ok(command) if enabled => {
                        self.files.nestjs.reset();
                        return self.start_nestjs_terminal(command);
                    }
                    Ok(_) => {}
                    Err(error) => {
                        draft.error = Some(match error {
                            Error::Name => Key::NestInvalidName,
                            Error::MissingCli => Key::NestMissingCli,
                            Error::Workspace | Error::Configuration => Key::NestInvalidWorkspace,
                        });
                    }
                }
                return Task::none();
            }
            _ => {}
        }
        let enabled = self.nestjs_enabled();
        let state = &mut self.files.nestjs;
        let Some(draft) = state.draft.as_mut().filter(|draft| !draft.pending) else {
            return Task::none();
        };
        draft.error = None;
        match event {
            Event::Schematic(schematic) => draft.schematic = schematic,
            Event::Name(name) => draft.name = name,
            Event::Project(project) => draft.project = project,
            Event::Flat(flat) => draft.options.flat = flat,
            Event::Spec(spec) => draft.options.spec = spec,
            Event::SkipImport(enabled) => draft.options.skip_import = enabled,
            Event::DryRun(enabled) => draft.options.dry_run = enabled,
            Event::Run if enabled => {
                let Some(boundary) = self.workspace.directory().cloned() else {
                    return Task::none();
                };
                if !draft.options.dry_run
                    && self.tabs.files.iter().any(|tab| {
                        tab.path
                            .as_ref()
                            .is_some_and(|path| path.starts_with(&draft.workspace.root))
                            && tab
                                .editor
                                .as_ref()
                                .is_some_and(|buffer| buffer.document.dirty())
                    })
                {
                    draft.error = Some(Key::NestUnsaved);
                    return Task::none();
                }
                let workspace = draft.workspace.clone();
                let schematic = draft.schematic;
                let name = draft.name.trim().to_owned();
                let project = draft.project.clone();
                let options = draft.options.clone();
                draft.pending = true;
                state.sequence = state.sequence.wrapping_add(1);
                let sequence = state.sequence;
                return Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            workspace.command(
                                &boundary,
                                schematic,
                                &name,
                                project.as_deref(),
                                &options,
                            )
                        })
                        .await
                        .unwrap_or(Err(Error::Workspace))
                    },
                    move |result| message(Event::Ready(sequence, result)),
                );
            }
            _ => {}
        }
        Task::none()
    }
}

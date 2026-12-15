//! Coordinate the NestJS generator with the file menu and terminal.

use crate::{
    app::{App, Message},
    domain::nestjs::{Flag, ModuleTarget, Options, Schematic, parse_flags},
    i18n::Key,
    infrastructure::nestjs::{Command, Error, Workspace, closest_module},
    modules::ModuleId,
    ui::focus::focus_and_reveal,
};
use iced::{Task, widget::operation};
use std::path::{Path, PathBuf};

pub(crate) const NAME_INPUT: &str = "nestjs-generator-name";
pub(crate) const FLAGS_INPUT: &str = "nestjs-generator-flags";

#[derive(Debug, Clone)]
pub(crate) enum Event {
    Located(u64, PathBuf, Option<Workspace>),
    Open(Schematic),
    Close,
    Schematic(Schematic),
    Name(String),
    Flags(String),
    CompleteFlag(Flag),
    Project(Option<String>),
    Flat(Option<bool>),
    Spec(Option<bool>),
    SkipImport(bool),
    DryRun(bool),
    Run,
    Ready(u64, Result<Command, Error>),
    ModuleLocated(u64, ModuleTarget),
}

#[derive(Default)]
pub(crate) struct State {
    sequence: u64,
    module_request: u64,
    pub workspace: Option<Workspace>,
    pub draft: Option<Draft>,
}

impl State {
    pub(super) fn reset(&mut self) {
        self.sequence = self.sequence.wrapping_add(1);
        self.module_request = self.module_request.wrapping_add(1);
        self.workspace = None;
        self.draft = None;
    }
}

pub(crate) struct Draft {
    pub workspace: Workspace,
    pub project: Option<String>,
    pub schematic: Schematic,
    pub name: String,
    pub flags: String,
    pub checkboxes: bool,
    pub pending: bool,
    pub error: Option<Key>,
    module_search: Option<PathBuf>,
    pub module_target: Option<ModuleTarget>,
}

impl Draft {
    pub(crate) fn allows_project(&self) -> bool {
        !self.schematic.starts_at_root() && self.workspace.projects().next().is_some()
    }

    pub(crate) fn resolve_options(&self) -> Result<(Options, Option<String>), Key> {
        let (options, project) = parse_flags(&self.flags).ok_or(Key::NestInvalidFlags)?;
        if project
            .as_ref()
            .is_some_and(|name| !self.allows_project() || !self.workspace.has_project(name))
        {
            return Err(Key::NestInvalidProject);
        }
        Ok((options, project.or_else(|| self.project.clone())))
    }

    fn edit_options(&mut self, edit: impl FnOnce(&mut Options)) {
        let Some((mut options, project)) = parse_flags(&self.flags) else {
            self.error = Some(Key::NestInvalidFlags);
            return;
        };
        edit(&mut options);
        self.flags = shell_words::join(
            options.arguments().chain(
                project
                    .as_deref()
                    .into_iter()
                    .flat_map(|name| ["--project", name]),
            ),
        );
    }
}

pub(crate) fn message(event: Event) -> Message {
    Message::Files(super::Event::Nestjs(event))
}

impl App {
    fn nestjs_enabled(&self) -> bool {
        self.module_enabled(ModuleId::Terminal) && self.nestjs_package_enabled()
    }

    fn nestjs_package_enabled(&self) -> bool {
        self.editor
            .packs
            .iter()
            .any(|pack| pack.enabled && pack.profile.id == "nestjs")
    }

    pub(crate) fn nestjs_icons_for(&self, path: &Path) -> bool {
        let Some(root) = self.workspace.directory() else {
            return false;
        };
        self.workspace.preferences.nestjs_file_icons
            && self.nestjs_package_enabled()
            && path
                .ancestors()
                .skip(1)
                .take_while(|directory| directory.starts_with(root))
                .any(|directory| {
                    self.tree.get(directory).is_some_and(|entries| {
                        entries.iter().any(|entry| {
                            !entry.directory
                                && entry
                                    .name
                                    .eq_ignore_ascii_case(crate::infrastructure::nestjs::CONFIG)
                        })
                    })
                })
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
                    flags: String::new(),
                    checkboxes: self.workspace.preferences.nestjs_generator_checkboxes,
                    pending: false,
                    error: None,
                    module_search: None,
                    module_target: None,
                });
                return Task::batch([focus_and_reveal(NAME_INPUT), state.locate_module()]);
            }
            Event::Close => {
                if self.files.nestjs.draft.is_none() {
                    return Task::none();
                }
                self.files.nestjs.reset();
                return self.restore_project_row();
            }
            Event::ModuleLocated(request, location) => {
                let state = &mut self.files.nestjs;
                if state.module_request == request
                    && let Some(draft) = &mut state.draft
                {
                    draft.module_target = Some(location);
                }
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
                return focus_and_reveal(NAME_INPUT);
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
            Event::Flags(flags) => draft.flags = flags,
            Event::CompleteFlag(flag) => {
                draft.flags = flag.complete(&draft.flags);
                return Task::batch([
                    focus_and_reveal(FLAGS_INPUT).chain(operation::move_cursor_to_end(FLAGS_INPUT)),
                    state.locate_module(),
                ]);
            }
            Event::Project(project) => {
                draft.project = project;
                if let Some((options, Some(_))) = parse_flags(&draft.flags) {
                    draft.flags = shell_words::join(options.arguments());
                }
            }
            Event::Flat(flat) => draft.edit_options(|options| options.flat = flat),
            Event::Spec(spec) => draft.edit_options(|options| options.spec = spec),
            Event::SkipImport(enabled) => {
                draft.edit_options(|options| options.skip_import = enabled)
            }
            Event::DryRun(enabled) => draft.edit_options(|options| options.dry_run = enabled),
            Event::Run if enabled => {
                let Some(boundary) = self.workspace.directory().cloned() else {
                    return Task::none();
                };
                let (options, project) = match draft.resolve_options() {
                    Ok(resolved) => resolved,
                    Err(key) => {
                        draft.error = Some(key);
                        return focus_and_reveal(FLAGS_INPUT);
                    }
                };
                if !options.dry_run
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
        state.locate_module()
    }
}

impl State {
    fn locate_module(&mut self) -> Task<Message> {
        let Some(draft) = &mut self.draft else {
            return Task::none();
        };
        let search = draft.resolve_options().ok().and_then(|(options, project)| {
            draft.workspace.module_search_start(
                draft.schematic,
                draft.name.trim(),
                project.as_deref(),
                &options,
            )
        });
        if draft.module_search == search {
            return Task::none();
        }
        draft.module_search.clone_from(&search);
        draft.module_target = None;
        self.module_request = self.module_request.wrapping_add(1);
        let request = self.module_request;
        let Some(start) = search else {
            return Task::none();
        };
        let root = draft.workspace.root.clone();
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || closest_module(&root, &start))
                    .await
                    .unwrap_or(ModuleTarget::Missing)
            },
            move |target| message(Event::ModuleLocated(request, target)),
        )
    }
}

//! Keep opened source files and their scroll positions in memory. Switching projects
//! keeps each project's tabs and closure history in a bounded in-memory stash.

use super::{App, Message};
pub(crate) mod comparison;
pub(crate) mod markdown;
pub(crate) mod position;
#[cfg(test)]
use crate::ui::theme;
use crate::{
    domain::{
        Failure,
        changes::{TextCursor, TextPage},
        repository::{ChangedFile, Commit},
        workspace::{DiffView, EditorPosition, ProjectTab, ProjectTabs},
    },
    infrastructure::repository,
    ui::code::{Document, comparison::Side, folding::Folding, syntax_for},
};
use iced::{Task, widget::operation};
use std::{
    collections::VecDeque,
    path::{Component, Path, PathBuf},
    sync::Arc,
};

const OPEN_FILE_LIMIT: usize = 20;
const CLOSED_DOCUMENT_BYTES: usize = 16 * 1024 * 1024;
const STASHED_DOCUMENT_BYTES: usize = 16 * 1024 * 1024;
const STASHED_PROJECTS: usize = 4;

#[derive(Debug, Clone)]
enum Source {
    Remote {
        path: PathBuf,
        remote: String,
        label: String,
        identity: String,
        local_root: Option<PathBuf>,
        text: Arc<String>,
        previous: Option<Arc<String>>,
    },
    Working {
        root: PathBuf,
        path: PathBuf,
        compare: bool,
    },
    Commit {
        root: PathBuf,
        commit: Box<Commit>,
        file: ChangedFile,
    },
    Revision {
        root: PathBuf,
        path: String,
        id: String,
    },
}

impl Source {
    fn editable_target(&self) -> Option<super::editor::Target> {
        use super::editor::Target;
        match self {
            Self::Working {
                path,
                compare: false,
                ..
            } => Some(Target::Local(path.clone())),
            Self::Remote {
                identity,
                remote,
                previous: None,
                local_root: None,
                ..
            } => Some(Target::Remote {
                profile: identity.clone(),
                path: remote.clone(),
            }),
            _ => None,
        }
    }

    fn extension(&self) -> String {
        match self {
            Self::Remote { path, .. } => syntax_for(path),
            Self::Working { path, .. } => syntax_for(path),
            Self::Commit { file, .. } => syntax_for(Path::new(&file.path)),
            Self::Revision { path, .. } => syntax_for(Path::new(path)),
        }
    }

    async fn read(self) -> Result<Document, Failure> {
        let text = match self.clone() {
            Self::Remote {
                local_root: Some(root),
                path,
                ..
            } => repository::working_text(root, path).await,
            Self::Remote { text, .. } => Ok((*text).clone()),
            Self::Working {
                root,
                path,
                compare: false,
            } => {
                return tokio::task::spawn_blocking(move || {
                    let (text, page) =
                        crate::infrastructure::workspace::pages::first(&root, &path)?;
                    Ok(Document::plain(text).with_page(page))
                })
                .await
                .map_err(|_| Failure::Read)?;
            }
            Self::Working {
                root,
                path,
                compare: true,
            } => repository::working_text(root, path).await,
            Self::Commit { root, commit, file } => {
                repository::commit_text(root, *commit, file).await
            }
            Self::Revision { root, path, id } => repository::blob(root, id, path).await,
        };
        let text = match text {
            Ok(text) => text,
            Err(Failure::TooLarge) => return self.read_page(TextCursor::default(), None).await,
            Err(error) => return Err(error),
        };
        tokio::task::spawn_blocking(move || Document::plain(text))
            .await
            .map_err(|_| Failure::Read)
    }

    async fn read_page(
        self,
        cursor: TextCursor,
        version: Option<(u64, u128)>,
    ) -> Result<Document, Failure> {
        let (text, page) = match self {
            Self::Remote { .. } => return Err(Failure::TooLarge),
            Self::Working {
                root,
                path,
                compare: false,
            } => crate::infrastructure::workspace::pages::read(root, path, cursor, version).await?,
            Self::Working {
                root,
                path,
                compare: true,
            } => repository::working_page(root, path, cursor, version).await?,
            Self::Commit { root, commit, file } => {
                let revision = if file.status == 'D' {
                    commit.parents.first().cloned().ok_or(Failure::Read)?
                } else {
                    commit.id
                };
                repository::blob_page(root, revision, file.path, cursor).await?
            }
            Self::Revision { root, path, id } => {
                repository::blob_page(root, id, path, cursor).await?
            }
        };
        tokio::task::spawn_blocking(move || Document::plain(text).with_page(Some(page)))
            .await
            .map_err(|_| Failure::Read)
    }

    async fn read_line(self, line: usize) -> Result<Option<(Document, Vec<TextCursor>)>, Failure> {
        tokio::time::timeout(std::time::Duration::from_secs(45), async move {
            let mut cursor = TextCursor::default();
            let mut version = None;
            let mut history = Vec::new();
            loop {
                let document = self.clone().read_page(cursor, version).await?;
                let page = document.page.ok_or(Failure::Read)?;
                if page.cursor.offset != cursor.offset {
                    history.clear();
                }
                if document.paged_line_index(line).is_some() {
                    return Ok(Some((document, history)));
                }
                let Some(next) = page.next else {
                    return Ok(None);
                };
                if next.offset <= page.cursor.offset {
                    return Err(Failure::Read);
                }
                history.push(page.cursor);
                cursor = next;
                version = page.version;
            }
        })
        .await
        .map_err(|_| Failure::Unavailable)?
    }

    async fn compare(self, document: Arc<Document>) -> Result<Document, Failure> {
        self.compare_with(document, Default::default()).await
    }
    async fn compare_with(
        self,
        document: Arc<Document>,
        options: crate::ui::code::comparison::Options,
    ) -> Result<Document, Failure> {
        let extension = self.extension();
        let text = document.text.clone();
        let explicit = matches!(
            &self,
            Self::Remote {
                previous: Some(_),
                ..
            }
        );
        let source = match self {
            Self::Remote { previous, .. } => crate::domain::changes::Source {
                text,
                previous: previous.map(|p| (*p).clone()),
                ..Default::default()
            },
            Self::Working { root, path, .. } => {
                repository::working_comparison(root, path, text).await
            }
            Self::Commit { root, commit, file } => {
                repository::commit_comparison(root, *commit, file, text).await
            }
            Self::Revision { .. } => return Err(Failure::Read),
        };
        tokio::task::spawn_blocking(move || {
            let document = Arc::unwrap_or_clone(document);
            if options != Default::default() {
                document.compare_with(source, &extension, explicit, options)
            } else if explicit {
                document.with_explicit_comparison(source, &extension)
            } else {
                document.with_comparison(source, &extension)
            }
        })
        .await
        .map_err(|_| Failure::Read)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub(crate) enum Preparation {
    #[default]
    Text,
    Syntax,
    Changes,
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum PageDirection {
    Previous,
    Next,
    Refresh,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ImageZoom {
    In,
    Out,
    Reset,
}

pub(crate) fn image_scroll_id(id: u64) -> String {
    format!("image-scroll-{id}")
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Preview {
    pub last_edit_line: Option<usize>,
    pub git_log: bool,
    pub file_facts: crate::domain::changes::FileFacts,
    pub language_suggestions_dismissed: bool,
    pub temporary: bool,
    pub svg_source: bool,
    pub selected_hunk: Option<usize>,
    pub stage_pending: bool,
    f4_position: Option<position::Anchor>,
    pub image: Option<iced::widget::image::Handle>,
    pub image_zoom: i8,
    pub editor: Option<super::editor::Buffer>,
    editor_position: Option<EditorPosition>,
    pub remote: bool,
    pub pending_comparison: Option<(String, PathBuf)>,
    pub selection: crate::ui::code::selection::Selection,
    pub id: u64,
    pub title: String,
    pub path: Option<PathBuf>,
    pub revision: Option<String>,
    pub document: Option<Arc<Document>>,
    pub error: Option<Failure>,
    pub loading: bool,
    pub preparation: Preparation,
    pub scroll_x: f32,
    pub scroll_y: f32,
    pub diff_options: crate::ui::code::comparison::Options,
    pub independent_after: Option<(f32, f32)>,
    pub commit_files: Arc<[ChangedFile]>,
    pub commit_menu: Option<iced::Point>,
    pub commit_folders: std::collections::BTreeSet<String>,
    pub diff_scroll_x: f32,
    pub diff_scroll_y: f32,
    pub folding: Folding,
    unfolded_scroll: (f32, f32),
    diff_unfolded_scroll: (f32, f32),
    source: Option<Source>,
    page_history: Vec<TextCursor>,
    suspended: Option<Suspended>,
}

fn working_under(tab: &Preview, source: &std::path::Path) -> bool {
    matches!(&tab.source, Some(Source::Working { path, .. }) if path.starts_with(source))
}

impl Preview {
    fn editor_position(&self) -> Option<EditorPosition> {
        self.editor
            .as_ref()
            .map(super::editor::Buffer::view_position)
            .or(self.editor_position)
    }

    pub(super) fn install_editor(&mut self, mut buffer: super::editor::Buffer) {
        if let Some(position) = self.editor_position() {
            buffer.restore_view_position(position);
        }
        self.editor_position = None;
        self.editor = Some(buffer);
    }

    pub(crate) fn local_svg(&self) -> bool {
        matches!(&self.source, Some(Source::Working { path, compare: false, .. })
            if path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("svg")))
    }

    fn needs_image(&self) -> bool {
        matches!(&self.source, Some(Source::Working { path, compare: false, .. })
            if !self.svg_source && crate::infrastructure::workspace::images::supported(path))
    }

    pub(crate) fn label_revision(&self) -> Option<&str> {
        match &self.source {
            Some(Source::Revision { id, .. }) => Some(id),
            _ => self.revision.as_deref().filter(|_| !self.remote),
        }
    }

    pub(super) fn editor_target(&self, document: &Document) -> Option<super::editor::Target> {
        if document.page.is_some()
            || document.text.len() > crate::domain::editor::LIMIT
            || self.pending_comparison.is_some()
        {
            return None;
        }
        self.source.as_ref()?.editable_target()
    }

    pub(crate) fn can_edit_comparison(&self) -> bool {
        self.working_comparison() && !self.loading && self.error.is_none() && self.editor.is_some()
    }

    fn comparison_editor_target(&self, document: &Document) -> Option<super::editor::Target> {
        if !self.working_comparison()
            || document.page.is_some()
            || document.text.len() > crate::domain::editor::LIMIT
            || document.comparison_failed
            || document
                .comparison
                .as_ref()
                .is_some_and(|comparison| comparison.deleted)
        {
            return None;
        }
        let (_, path) = self.working_paths()?;
        Some(super::editor::Target::Local(path.to_owned()))
    }

    pub(crate) fn commit_comparison(&self) -> bool {
        matches!(
            self.source,
            Some(Source::Commit { .. } | Source::Revision { .. })
        )
    }

    pub(in crate::app) fn historical_revision(&self, side: Side) -> Option<(&Path, &str)> {
        match self.source.as_ref()? {
            Source::Commit { root, commit, .. } => Some((
                root,
                match side {
                    Side::Before => commit.parents.first()?,
                    Side::After => &commit.id,
                },
            )),
            Source::Revision { root, id, .. } => Some((root, id)),
            _ => None,
        }
    }

    pub(crate) fn awaiting_editor(&self) -> bool {
        self.loading
            && self
                .document
                .as_ref()
                .is_some_and(|document| self.editor_target(document).is_some())
    }

    pub(super) fn is_open(&self) -> bool {
        self.git_log || self.source.is_some() || self.pending_comparison.is_some()
    }

    pub(super) fn working_paths(&self) -> Option<(&Path, &Path)> {
        match &self.source {
            Some(Source::Working { root, path, .. }) => Some((root, path)),
            _ => None,
        }
    }

    pub(crate) fn working_comparison(&self) -> bool {
        matches!(self.source, Some(Source::Working { compare: true, .. }))
    }

    pub(crate) fn comparison_received(&self) -> bool {
        matches!(
            &self.source,
            Some(Source::Remote {
                local_root: None,
                previous: Some(_),
                ..
            })
        )
    }
}

#[derive(Debug, Clone)]
struct Suspended {
    page: Option<TextPage>,
    fingerprint: [u8; 32],
    folding: Folding,
}

/// Tab state kept for a background project until the application closes.
struct Stashed {
    files: Vec<Preview>,
    closed: Vec<Preview>,
    active: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TabMenu {
    Open,
    Actions,
    Closed,
}

pub(crate) struct State {
    pub files: Vec<Preview>,
    pub menu: Option<iced::Point>,
    pub menu_kind: TabMenu,
    closed: Vec<Preview>,
    active: usize,
    root: Option<PathBuf>,
    stash: VecDeque<(PathBuf, Stashed)>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            // Keep an empty preview when no file is open.
            files: vec![Preview::default()],
            menu: None,
            menu_kind: TabMenu::Open,
            closed: Vec::new(),
            active: 0,
            root: None,
            stash: VecDeque::new(),
        }
    }
}

impl State {
    pub(super) fn adjacent(&self, forward: bool) -> Option<u64> {
        let count = self.files.len();
        if count < 2 {
            return None;
        }
        let step = if forward { 1 } else { count - 1 };
        Some(self.files[(self.active + step) % count].id)
    }

    pub(super) fn move_target(&self, right: bool) -> Option<usize> {
        self.active
            .checked_add_signed(if right { 1 } else { -1 })
            .filter(|index| *index < self.files.len())
    }

    fn trim_closed_documents(&mut self, budget: usize) {
        trim_documents(self.closed.iter_mut(), budget, false);
    }

    fn keeps_project_state(&self) -> bool {
        self.files.iter().any(|preview| preview.source.is_some()) || !self.closed.is_empty()
    }

    fn stash_project(&mut self, root: PathBuf) {
        let mut stashed = Stashed {
            files: std::mem::take(&mut self.files),
            closed: std::mem::take(&mut self.closed),
            active: self.active,
        };
        // Drafts keep their only copy. Open tabs retain memory before closures.
        let retained = trim_documents(stashed.files.iter_mut(), STASHED_DOCUMENT_BYTES, true);
        trim_documents(
            stashed.closed.iter_mut(),
            STASHED_DOCUMENT_BYTES - retained,
            false,
        );
        self.stash.retain(|(path, _)| *path != root);
        self.stash.push_back((root, stashed));
        while self.stash.len() > STASHED_PROJECTS {
            self.stash.pop_front();
        }
    }

    fn restore_project(&mut self, root: &Path) -> Option<Stashed> {
        let index = self.stash.iter().position(|(path, _)| path == root)?;
        self.stash.remove(index).map(|(_, stashed)| stashed)
    }
}

fn remember_project(
    sessions: &mut std::collections::BTreeMap<PathBuf, ProjectTabs>,
    root: &Path,
    previews: &[Preview],
    selected: usize,
) {
    let mut files = Vec::new();
    let mut active = None;
    for (index, preview) in previews.iter().enumerate() {
        let Some(Source::Working {
            root: source_root,
            path,
            compare,
        }) = &preview.source
        else {
            continue;
        };
        if preview.temporary || source_root != root {
            continue;
        }
        let Ok(path) = path.strip_prefix(root) else {
            continue;
        };
        // Workspace JSON can only store Unicode paths.
        if path.to_str().is_none() {
            continue;
        }
        if index == selected {
            active = Some(files.len());
        }
        files.push(ProjectTab {
            path: path.to_path_buf(),
            compare: *compare,
            editor: preview.editor_position(),
        });
    }
    if files.is_empty() {
        sessions.remove(root);
    } else {
        sessions.insert(root.to_path_buf(), ProjectTabs { files, active });
    }
}

/// Suspend the heaviest documents beyond `budget`, newest first, and report the
/// retained bytes. `keep_drafts` never suspends protected editors because they hold
/// the only copy of unsaved text.
fn trim_documents<'a>(
    previews: impl DoubleEndedIterator<Item = &'a mut Preview>,
    budget: usize,
    keep_drafts: bool,
) -> usize {
    let mut retained = 0;
    for preview in previews.rev() {
        if let Some(buffer) = &mut preview.editor {
            buffer.syntax = Default::default();
        }
        if keep_drafts
            && preview
                .editor
                .as_ref()
                .is_some_and(super::editor::Buffer::protected)
        {
            continue;
        }
        preview.image = None;
        let Some(document) = &preview.document else {
            continue;
        };
        let bytes = document.memory_bytes();
        if bytes <= budget - retained {
            retained += bytes;
        } else {
            suspend_preview(preview);
        }
    }
    retained
}

fn suspend_preview(preview: &mut Preview) {
    let Some(document) = preview.document.take() else {
        return;
    };
    let mut folding = std::mem::take(&mut preview.folding);
    folding.release_layout();
    preview.suspended = Some(Suspended {
        page: document.page,
        fingerprint: document.fingerprint,
        folding,
    });
    preview.editor_position = preview.editor_position();
    preview.editor = None;
}

impl App {
    pub(crate) fn is_editable_comparison(&self) -> bool {
        let tab = self.preview();
        self.workspace.preferences.diff_view == DiffView::SideBySide
            // A pending or failed refresh blocks hunk actions but keeps the existing split view.
            && tab.working_comparison()
            && tab.editor.is_some()
            && tab
                .document
                .as_ref()
                .is_some_and(|document| document.comparison.is_some())
    }

    pub(crate) fn active_local_file(&self) -> Option<PathBuf> {
        match self.preview().source.as_ref()? {
            Source::Working { path, .. } => Some(path.clone()),
            Source::Remote {
                local_root: Some(_),
                path,
                ..
            } => Some(path.clone()),
            Source::Remote {
                path,
                previous: Some(_),
                ..
            } => Some(path.clone()),
            _ => None,
        }
    }

    pub(super) fn open_remote_preview(
        &mut self,
        path: PathBuf,
        remote: String,
        origin: (String, String),
        text: Arc<String>,
        previous: Option<Arc<String>>,
    ) -> Task<Message> {
        if previous.is_some() {
            let Some(index) = self.tabs.files.iter().position(|preview| {
                preview.pending_comparison.as_ref() == Some(&(origin.0.clone(), path.clone()))
            }) else {
                return Task::none();
            };
            let prepared = self.tabs.files[index]
                .document
                .as_ref()
                .filter(|document| {
                    document.has_syntax() && document.page.is_none() && document.text == *text
                })
                .cloned();
            self.file_request += 1;
            let id = self.file_request;
            let source = Source::Remote {
                path,
                remote,
                identity: origin.0,
                label: origin.1,
                local_root: None,
                text,
                previous,
            };
            let preview = &mut self.tabs.files[index];
            preview.id = id;
            preview.source = Some(source.clone());
            preview.loading = true;
            preview.preparation = Preparation::Text;
            preview.error = None;
            // Reuse the exact local snapshot; a changed file follows normal preparation.
            if let Some(document) = prepared {
                preview.preparation = Preparation::Changes;
                let generation = self.generation;
                return Task::perform(source.compare(document), move |result| {
                    Message::FileLoaded(generation, id, result)
                });
            }
            // Keep the local snapshot visible until comparison preparation finishes.
            return self.read_preview(id, source);
        }
        self.navigation = super::Navigation::Files;
        self.open_source(Source::Remote {
            path,
            remote,
            identity: origin.0,
            label: origin.1,
            local_root: None,
            text,
            previous,
        })
    }
    pub(super) fn begin_remote_comparison(
        &mut self,
        profile: String,
        label: String,
        path: PathBuf,
        remote: String,
    ) -> Task<Message> {
        let Some(root) = self.workspace.directory().cloned() else {
            return Task::none();
        };
        if let Some(preview) = self.tabs.files.iter().find(|preview| {
            preview.pending_comparison.as_ref() == Some(&(profile.clone(), path.clone()))
        }) {
            return self.select_tab(preview.id);
        }
        self.navigation = super::Navigation::Files;
        let previous_request = self.file_request;
        let task = self.open_source(Source::Remote {
            path: path.clone(),
            remote,
            identity: profile.clone(),
            label,
            local_root: Some(root),
            text: Arc::new(String::new()),
            previous: None,
        });
        if self.file_request != previous_request {
            self.tabs.files[self.tabs.active].pending_comparison = Some((profile, path));
        }
        task
    }

    pub(super) fn load_search_page(&self, id: u64, serial: u64, line: usize) -> Task<Message> {
        self.load_line_preview(id, line, move |result| {
            Message::TextSearch(super::text_search::Event::Page(id, serial, result))
        })
    }

    pub(super) fn load_line_preview(
        &self,
        id: u64,
        line: usize,
        message: impl FnOnce(Result<Option<super::line_navigation::LoadedPage>, Failure>) -> Message
        + Send
        + 'static,
    ) -> Task<Message> {
        let Some(source) = self
            .preview()
            .source
            .clone()
            .filter(|_| self.preview().id == id)
        else {
            return Task::none();
        };
        Task::perform(source.read_line(line), move |result| {
            message(result.map(|page| {
                page.map(|(document, history)| super::line_navigation::LoadedPage {
                    document: Box::new(document),
                    history,
                })
            }))
        })
    }

    pub(super) fn accept_line_preview(
        &mut self,
        document: Document,
        history: Vec<TextCursor>,
    ) -> Task<Message> {
        self.file_request += 1;
        let id = self.file_request;
        let preview = &mut self.tabs.files[self.tabs.active];
        preview.id = id;
        preview.page_history = history;
        preview.loading = true;
        preview.preparation = Preparation::Text;
        preview.scroll_x = 0.;
        preview.scroll_y = 0.;
        self.continue_preview(id, Preparation::Text, Ok(document))
    }
    pub(super) fn active_preview(&self) -> Option<&Preview> {
        self.tabs.files.get(self.tabs.active)
    }

    pub(crate) fn preview(&self) -> &Preview {
        &self.tabs.files[self.tabs.active]
    }

    pub(super) fn preview_mut(&mut self) -> &mut Preview {
        &mut self.tabs.files[self.tabs.active]
    }

    pub(super) fn preview_for_request(&mut self, id: u64) -> Option<&mut Preview> {
        self.tabs.files.iter_mut().find(|preview| preview.id == id)
    }

    pub(super) fn open_file(&mut self, path: PathBuf) -> Task<Message> {
        self.open_working_file(path, false)
    }

    /// Open a file outside every project on its own.
    pub(super) fn open_standalone_file(&mut self, path: PathBuf) -> Task<Message> {
        let Some(root) = path.parent().map(Path::to_path_buf) else {
            return Task::none();
        };
        self.open_source(Source::Working {
            root,
            path,
            compare: false,
        })
    }

    pub(super) fn open_working_source(&mut self) -> Task<Message> {
        if self.navigation == super::Navigation::Settings {
            return Task::none();
        }
        let Some(source) = &self.preview().source else {
            return Task::none();
        };
        let (root, path) = match source {
            Source::Working {
                root,
                path,
                compare: true,
            } => (root, path.clone()),
            Source::Commit { root, file, .. } => (root, root.join(&file.path)),
            Source::Revision { root, path, .. } => (root, root.join(path)),
            _ => return Task::none(),
        };
        let root = self
            .workspace
            .directory()
            .filter(|project| path.starts_with(project))
            .unwrap_or(root)
            .clone();
        let position = self.working_source_anchor();
        let open = self.open_source(Source::Working {
            root,
            path: path.clone(),
            compare: false,
        });
        if self.preview().path.as_ref() != Some(&path)
            || self.preview().working_comparison()
            || self.preview().revision.is_some()
        {
            return open;
        }
        self.preview_mut().f4_position = position;
        Task::batch([open, self.reveal_working_position()])
    }

    pub(super) fn open_working_change(&mut self, path: PathBuf) -> Task<Message> {
        self.open_working_file(path, true)
    }

    fn open_working_file(&mut self, path: PathBuf, compare: bool) -> Task<Message> {
        let Some(root) = self.workspace.directory().cloned() else {
            return Task::none();
        };
        self.navigation = super::Navigation::Files;
        self.open_source(Source::Working {
            root,
            path,
            compare,
        })
    }

    pub(super) fn open_commit_file(&mut self, index: usize) -> Task<Message> {
        let Some(file) = self.modules.git.changed_files.get(index) else {
            return Task::none();
        };
        let Some(repo) = &self.repository else {
            return Task::none();
        };
        let Some(key) = self.modules.git.selected_commit.as_ref() else {
            return Task::none();
        };
        let Some(commit) = repo.commit(key).or_else(|| {
            self.modules
                .git
                .git_actions
                .history
                .revealed
                .as_ref()
                .filter(|entry| entry.key() == *key)
                .map(|entry| &entry.commit)
        }) else {
            return Task::none();
        };
        self.navigation = super::Navigation::Files;
        let files = self.tabs.files.iter().find(|tab| {
            matches!(&tab.source, Some(Source::Commit{root,commit,..}) if root==&key.root && commit.id==key.id)
                && !tab.commit_files.is_empty()
        }).map(|tab| tab.commit_files.clone()).unwrap_or_else(|| self.modules.git.changed_files.clone().into());
        self.open_commit_sibling(key.root.clone(), commit.clone(), file.clone(), files)
    }

    pub(super) fn open_git_revision(
        &mut self,
        root: PathBuf,
        path: String,
        id: String,
    ) -> Task<Message> {
        self.open_source(Source::Revision { root, path, id })
    }

    pub(super) fn preview_tree_file(&mut self, path: PathBuf) -> Task<Message> {
        let Some(root) = self.workspace.directory().cloned() else {
            return Task::none();
        };
        self.navigation = super::Navigation::Files;
        self.open_source_mode(
            Source::Working {
                root,
                path,
                compare: false,
            },
            self.workspace.preferences.preview_tab,
        )
    }

    pub(super) fn keep_preview_tabs(&mut self) {
        for tab in self.tabs.files.iter_mut().chain(
            self.tabs
                .stash
                .iter_mut()
                .flat_map(|(_, project)| project.files.iter_mut()),
        ) {
            tab.temporary = false;
        }
    }

    pub(super) fn keep_preview_tab(&mut self, id: u64) -> Task<Message> {
        let Some(tab) = self
            .tabs
            .files
            .iter_mut()
            .find(|tab| tab.id == id && tab.temporary)
        else {
            return Task::none();
        };
        tab.temporary = false;
        self.save()
    }

    fn open_source(&mut self, source: Source) -> Task<Message> {
        self.open_source_mode(source, false)
    }

    fn open_source_mode(&mut self, source: Source, temporary: bool) -> Task<Message> {
        self.remember_visit();
        let (path, title, revision) = match &source {
            Source::Remote {
                path,
                remote,
                label,
                identity,
                ..
            } => (
                path.clone(),
                format!("{label}: {remote}"),
                Some(format!("{identity}:{remote}")),
            ),
            Source::Working { path, .. } if path.ends_with(".DS_Store") => return Task::none(),
            Source::Working { root, path, .. } => (
                path.clone(),
                path.strip_prefix(root)
                    .unwrap_or(path)
                    .to_string_lossy()
                    .into_owned(),
                None,
            ),
            Source::Commit { root, commit, file } => (
                root.join(&file.path),
                file.path.clone(),
                Some(commit.id.clone()),
            ),
            Source::Revision { root, path, id } => (
                root.join(path),
                path.clone(),
                Some(format!("revision::{id}")),
            ),
        };
        let same_source = |preview: &Preview| {
            preview.path.as_ref() == Some(&path)
                && preview.revision == revision
                && preview.working_comparison()
                    == matches!(source, Source::Working { compare: true, .. })
        };
        let existing = self.tabs.files.iter().position(same_source);
        if let Some(index) = existing
            && (!matches!(source, Source::Remote { .. })
                || self.tabs.files[index]
                    .editor
                    .as_ref()
                    .is_some_and(super::editor::Buffer::protected))
            && self.tabs.files[index].error.is_none()
        {
            if !temporary {
                self.tabs.files[index].temporary = false;
            }
            return self.select_tab(self.tabs.files[index].id);
        }

        let editor_position = existing
            .and_then(|index| self.tabs.files[index].editor_position())
            .or_else(|| {
                self.tabs
                    .closed
                    .iter()
                    .rev()
                    .find(|preview| same_source(preview))
                    .and_then(Preview::editor_position)
            });
        let temporary = temporary && existing.is_none_or(|index| self.tabs.files[index].temporary);
        let index = existing.or_else(|| {
            if temporary
                && let Some(slot) = self.tabs.files.iter().position(|tab| {
                    tab.temporary && tab.editor.as_ref().is_none_or(|buffer| !buffer.protected())
                })
            {
                return Some(slot);
            }
            (self.tabs.files.len() == 1 && !self.tabs.files[0].is_open()).then_some(0)
        });
        if index.is_none() && !self.make_room_for_tab() {
            return Task::none();
        }

        if matches!(source, Source::Working { .. }) {
            self.files.selected_path = Some(path.clone());
        }
        self.modules.deployment.target = None;
        self.file_request += 1;
        let preview = Preview {
            temporary,
            remote: matches!(source, Source::Remote { .. }),
            id: self.file_request,
            title,
            path: Some(path),
            revision,
            loading: true,
            editor_position,
            source: Some(source.clone()),
            ..Preview::default()
        };
        if let Some(index) = index {
            self.tabs.files[index] = preview;
            self.tabs.active = index;
        } else {
            self.tabs.active = self.tabs.files.len();
            self.tabs.files.push(preview);
        }
        self.tabs.root = self.workspace.directory().cloned();
        Task::batch([
            self.read_preview(self.file_request, source),
            self.reveal_tab(),
        ])
    }

    pub(super) fn toggle_svg_source(&mut self, id: u64) -> Task<Message> {
        let preview = self.preview();
        if preview.id != id
            || !preview.local_svg()
            || preview.loading
            || preview
                .editor
                .as_ref()
                .is_some_and(super::editor::Buffer::protected)
        {
            return Task::none();
        }
        let Some(source) = preview.source.clone() else {
            return Task::none();
        };
        self.file_request += 1;
        let preview = &mut self.tabs.files[self.tabs.active];
        preview.id = self.file_request;
        preview.svg_source = !preview.svg_source;
        preview.image = None;
        preview.error = None;
        if preview.svg_source && preview.document.is_some() {
            return self.focus_active_editor();
        }
        preview.loading = true;
        preview.preparation = Preparation::Text;
        self.read_preview(self.file_request, source)
    }

    pub(super) fn zoom_image(&mut self, id: u64, zoom: ImageZoom) -> Task<Message> {
        let preview = self.preview_mut();
        if preview.id != id || preview.image.is_none() {
            return Task::none();
        }
        let next = match zoom {
            ImageZoom::In => (preview.image_zoom + 1).min(12),
            ImageZoom::Out => (preview.image_zoom - 1).max(-6),
            ImageZoom::Reset => 0,
        };
        if next == preview.image_zoom {
            return Task::none();
        }
        preview.image_zoom = next;
        operation::snap_to(
            image_scroll_id(id),
            operation::RelativeOffset {
                x: Some(0.5),
                y: Some(0.5),
            },
        )
    }

    fn read_preview(&self, id: u64, source: Source) -> Task<Message> {
        let svg_source = self
            .tabs
            .files
            .iter()
            .any(|tab| tab.id == id && tab.svg_source);
        self.read_preview_mode(id, source, svg_source)
    }

    fn read_preview_mode(&self, id: u64, source: Source, svg_source: bool) -> Task<Message> {
        let facts = if let Source::Working { root, path, .. } = &source {
            let (root, path) = (root.clone(), path.clone());
            let generation = self.generation;
            Task::perform(
                async move {
                    tokio::task::spawn_blocking(move || {
                        crate::infrastructure::workspace::file_facts::inspect(&root, &path)
                    })
                    .await
                    .ok()
                    .flatten()
                },
                move |facts| Message::FileFacts(generation, id, facts),
            )
        } else {
            Task::none()
        };
        Task::batch([facts, self.read_contents(id, source, svg_source)])
    }

    fn read_contents(&self, id: u64, source: Source, svg_source: bool) -> Task<Message> {
        let generation = self.generation;
        if let Source::Working {
            root,
            path,
            compare: false,
        } = &source
            && !svg_source
            && crate::infrastructure::workspace::images::supported(path)
        {
            let read = crate::infrastructure::workspace::images::read(root.clone(), path.clone());
            return Task::perform(read, move |result| {
                Message::ImageLoaded(
                    generation,
                    id,
                    result.map(|image| {
                        iced::widget::image::Handle::from_rgba(
                            image.width(),
                            image.height(),
                            image.into_raw(),
                        )
                    }),
                )
            });
        }
        Task::perform(
            async move {
                let target = source.editable_target();
                let result = match (source.read().await, target) {
                    (Ok(document), Some(target))
                        if document.page.is_none()
                            && document.text.len() <= crate::domain::editor::LIMIT =>
                    {
                        match tokio::task::spawn_blocking(move || {
                            let mut buffer =
                                super::editor::Buffer::new(document.text.clone(), target);
                            if let super::editor::Target::Local(path) = &buffer.target {
                                buffer.indentation =
                                    crate::infrastructure::editor::indentation(path);
                            }
                            (document, Box::new(buffer))
                        })
                        .await
                        {
                            Ok((document, buffer)) => {
                                return Message::EditorFileRead(generation, id, document, buffer);
                            }
                            Err(_) => Err(Failure::Read),
                        }
                    }
                    (result, _) => result,
                };
                Message::FilePrepared(generation, id, Preparation::Text, result)
            },
            std::convert::identity,
        )
    }

    pub(super) fn reload_large_preview(&mut self, id: u64) -> Task<Message> {
        if self.preview().id != id {
            return Task::none();
        }
        let Some(source) = self.preview().source.clone() else {
            return Task::none();
        };
        self.file_request += 1;
        let request = self.file_request;
        let preview = &mut self.tabs.files[self.tabs.active];
        preview.id = request;
        preview.loading = true;
        preview.preparation = Preparation::Text;
        preview.error = None;
        self.read_preview(request, source)
    }

    pub(super) fn read_file_part(&mut self, id: u64, direction: PageDirection) -> Task<Message> {
        if self.preview().id != id || self.preview().loading {
            return Task::none();
        }
        let Some(page) = self
            .preview()
            .document
            .as_ref()
            .and_then(|document| document.page)
        else {
            return Task::none();
        };
        let preview = &self.tabs.files[self.tabs.active];
        let cursor = match direction {
            PageDirection::Next => page.next,
            PageDirection::Previous => preview
                .page_history
                .iter()
                .rev()
                .find(|cursor| cursor.offset < page.cursor.offset)
                .copied(),
            PageDirection::Refresh => Some(page.cursor),
        };
        let (Some(cursor), Some(source)) = (cursor, preview.source.clone()) else {
            return Task::none();
        };
        self.file_request += 1;
        let request = self.file_request;
        let preview = &mut self.tabs.files[self.tabs.active];
        if cursor.offset > page.cursor.offset && preview.page_history.last() != Some(&page.cursor) {
            preview.page_history.push(page.cursor);
        }
        preview.id = request;
        preview.loading = true;
        preview.preparation = Preparation::Text;
        preview.error = None;
        preview.scroll_x = 0.;
        preview.scroll_y = 0.;
        let generation = self.generation;
        Task::perform(source.read_page(cursor, page.version), move |result| {
            Message::FilePrepared(generation, request, Preparation::Text, result)
        })
    }

    pub(super) fn continue_preview(
        &mut self,
        id: u64,
        stage: Preparation,
        result: Result<Document, Failure>,
    ) -> Task<Message> {
        let git_enabled = self.module_enabled(crate::modules::ModuleId::Git);
        let generation = self.generation;
        let Some(preview) = self.preview_for_request(id) else {
            return Task::none();
        };
        if !preview.loading || preview.preparation != stage {
            return Task::none();
        }
        let document = match result {
            Ok(document) => Arc::new(document),
            Err(error) => return self.finish_preview(id, Err(error)),
        };
        if let Some(page) = document.page {
            if preview
                .suspended
                .as_ref()
                .and_then(|suspended| suspended.page)
                .is_some_and(|previous| previous.cursor != page.cursor)
            {
                preview.scroll_x = 0.;
                preview.scroll_y = 0.;
            }
            preview
                .page_history
                .retain(|cursor| cursor.offset < page.cursor.offset);
        }
        let Some(source) = preview.source.clone() else {
            return Task::none();
        };
        if stage == Preparation::Text && preview.editor_target(&document).is_some() {
            return self.finish_preview(id, Ok(Arc::unwrap_or_clone(document)));
        }
        let git_comparison = matches!(source, Source::Commit { .. })
            || (git_enabled && preview.working_comparison());
        if !git_comparison || document.page.is_some() {
            preview.folding.refresh(&document);
            preview.document = Some(Arc::clone(&document));
        }
        preview.error = None;
        match stage {
            Preparation::Text => {
                preview.preparation = Preparation::Syntax;
                let extension = source.extension();
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            Document::new(document.text.clone(), &extension)
                                .with_page(document.page)
                        })
                        .await
                        .map_err(|_| Failure::Read)
                    },
                    move |result| {
                        Message::FilePrepared(generation, id, Preparation::Syntax, result)
                    },
                )
            }
            Preparation::Syntax => {
                if document.page.is_some()
                    || matches!(
                        source,
                        Source::Working { compare: false, .. } | Source::Revision { .. }
                    )
                    || (!git_enabled && matches!(source, Source::Working { .. }))
                {
                    return self.finish_preview(id, Ok(Arc::unwrap_or_clone(document)));
                }
                preview.preparation = Preparation::Changes;
                Task::perform(
                    source.compare_with(document, preview.diff_options),
                    move |result| Message::FileLoaded(generation, id, result),
                )
            }
            Preparation::Changes => Task::none(),
        }
    }

    pub(super) fn finish_preview(
        &mut self,
        id: u64,
        result: Result<Document, Failure>,
    ) -> Task<Message> {
        let collapse = self.workspace.preferences.collapse_unchanged;
        let Some(preview) = self.preview_for_request(id) else {
            return Task::none();
        };
        let focus = result.is_ok()
            && (preview.document.is_none() || preview.editor.is_none() || preview.error.is_some());
        preview.loading = false;
        if preview
            .editor
            .as_ref()
            .is_some_and(super::editor::Buffer::protected)
        {
            return Task::none();
        }
        if result.is_ok() && preview.comparison_received() {
            preview.pending_comparison = None;
        }
        match result {
            Ok(document) => {
                let suspended = preview.suspended.take().filter(|suspended| {
                    suspended.fingerprint == document.fingerprint
                        && suspended.folding.collapsed == (collapse && document.can_fold())
                });
                if let Some(mut suspended) = suspended {
                    suspended.folding.restore_layout(&document);
                    preview.folding = suspended.folding;
                } else if preview.document.as_ref().map(|old| old.fingerprint)
                    != Some(document.fingerprint)
                    || preview.folding.collapsed != (collapse && document.can_fold())
                {
                    preview.folding.collapsed = collapse;
                    preview.folding.refresh(&document);
                    if preview.folding.collapsed && preview.editor.is_none() {
                        preview.scroll_x = 0.;
                        preview.scroll_y = 0.;
                        preview.unfolded_scroll = (0., 0.);
                        preview.diff_scroll_x = 0.;
                        preview.diff_scroll_y = 0.;
                        preview.diff_unfolded_scroll = (0., 0.);
                    }
                }
                let target = preview
                    .editor_target(&document)
                    .or_else(|| preview.comparison_editor_target(&document));
                if let Some(target) = target {
                    if preview
                        .editor
                        .as_ref()
                        .is_none_or(|buffer| *buffer.document.text != document.text)
                    {
                        let buffer = super::editor::Buffer::new(document.text.clone(), target);
                        preview.install_editor(buffer);
                    }
                } else {
                    preview.editor = None;
                }
                preview.diff_options = document
                    .comparison
                    .as_ref()
                    .map(|c| c.options)
                    .unwrap_or_default();
                preview.document = Some(Arc::new(document));
                preview.error = None;
            }
            Err(error) => preview.error = Some(error),
        }
        if self.preview().id == id {
            let sync = if focus {
                self.scroll_working_comparison(id)
            } else {
                Task::none()
            };
            Task::batch([
                if focus {
                    self.focus_active_editor()
                } else {
                    Task::none()
                },
                sync,
                if focus {
                    self.prepare_typescript_navigation()
                } else {
                    Task::none()
                },
                self.restore_preview_scroll(),
                self.refresh_editor_marks(),
                self.reveal_working_position(),
            ])
        } else {
            Task::none()
        }
    }

    pub(super) fn refresh_saved_editor(&mut self, id: u64) -> Task<Message> {
        let Some(preview) = self.preview_for_request(id) else {
            return Task::none();
        };
        if preview.working_comparison()
            && preview
                .document
                .as_ref()
                .is_some_and(|document| document.comparison.is_some())
        {
            return Task::none();
        }
        if let (Some(Source::Remote { text, .. }), Some(buffer)) =
            (&mut preview.source, &preview.editor)
        {
            *text = buffer.document.saved.clone();
        }
        let Some(source) = preview.source.clone() else {
            return Task::none();
        };
        preview.loading = true;
        preview.preparation = Preparation::Text;
        self.read_preview(id, source)
    }

    pub(super) fn toggle_unchanged(&mut self, id: u64) -> Task<Message> {
        if self.preview().id != id {
            return Task::none();
        }
        let Some(_) = self
            .preview()
            .document
            .as_ref()
            .filter(|document| document.can_fold())
        else {
            return Task::none();
        };
        let collapse = !self.preview().folding.collapsed;
        self.workspace.preferences.collapse_unchanged = collapse;
        for preview in self
            .tabs
            .files
            .iter_mut()
            .chain(self.tabs.closed.iter_mut())
        {
            if let Some(document) = &preview.document
                && document.can_fold()
                && preview.folding.collapsed != collapse
            {
                if collapse {
                    preview.unfolded_scroll = (preview.scroll_x, preview.scroll_y);
                    preview.diff_unfolded_scroll = (preview.diff_scroll_x, preview.diff_scroll_y);
                    preview.scroll_x = 0.;
                    preview.scroll_y = 0.;
                    preview.diff_scroll_x = 0.;
                    preview.diff_scroll_y = 0.;
                } else {
                    (preview.scroll_x, preview.scroll_y) = preview.unfolded_scroll;
                    (preview.diff_scroll_x, preview.diff_scroll_y) = preview.diff_unfolded_scroll;
                }
                preview.folding.toggle(document);
            }
        }
        Task::batch([self.restore_preview_scroll(), self.save()])
    }

    pub(super) fn toggle_diff_view(&mut self, id: u64) -> Task<Message> {
        if self.preview().id != id
            || self
                .preview()
                .document
                .as_ref()
                .is_none_or(|document| document.comparison.is_none())
        {
            return Task::none();
        }
        self.workspace.preferences.diff_view = match self.workspace.preferences.diff_view {
            DiffView::Unified => DiffView::SideBySide,
            DiffView::SideBySide => DiffView::Unified,
        };
        Task::batch([
            self.restore_preview_scroll(),
            self.focus_active_editor(),
            self.save(),
        ])
    }

    pub(super) fn scroll_diff(&mut self, id: u64, side: Side, x: f32, y: f32) -> Task<Message> {
        if self.preview().id != id || self.workspace.preferences.diff_view != DiffView::SideBySide {
            return Task::none();
        }
        let editable = self.is_editable_comparison();
        let row_height = self.diff_row_height();
        let preview = self.preview_mut();
        if side == Side::After
            && let Some(after) = &mut preview.independent_after
        {
            *after = (x, y);
            return Task::none();
        }
        let moved_x = preview.diff_scroll_x != x;
        let moved_y = preview.diff_scroll_y != y;
        if !moved_x && !moved_y {
            return Task::none();
        }
        preview.diff_scroll_x = x;
        preview.diff_scroll_y = y;
        if editable
            && preview.independent_after.is_none()
            && let Some(comparison) = preview
                .document
                .as_ref()
                .and_then(|document| document.comparison.as_ref())
            && let Some(buffer) = preview.editor.as_mut()
        {
            use iced::advanced::graphics::text::Editor;
            if moved_x {
                buffer
                    .content
                    .scroll_horizontally(x, Editor::set_horizontal_scroll);
            }
            if moved_y {
                let row = y / row_height;
                let line = preview.folding.after_line_at(comparison, row as usize);
                let offset = buffer.content.with_editor(|editor| {
                    let scroll = editor.buffer().scroll();
                    scroll.line as f32 * row_height + scroll.vertical
                });
                let target = (line as f32 + row.fract()) * row_height;
                buffer
                    .content
                    .scroll_vertically(target - offset, Editor::scroll_by_pixels);
            }
        }
        self.restore_preview_scroll()
    }

    pub(super) fn scroll_working_comparison(&mut self, id: u64) -> Task<Message> {
        if self.preview().id != id
            || !self.is_editable_comparison()
            || self.preview().independent_after.is_some()
        {
            return Task::none();
        }
        let row_height = self.diff_row_height();
        let preview = self.preview_mut();
        let (Some(comparison), Some(buffer)) = (
            preview
                .document
                .as_ref()
                .and_then(|document| document.comparison.as_ref()),
            &preview.editor,
        ) else {
            return Task::none();
        };
        let position = buffer.view_position();
        let height = buffer.content.with_editor(|editor| {
            use iced::advanced::text::Editor as _;
            editor.bounds().height
        });
        let row = preview
            .folding
            .row_at_after_line(comparison, position.top_line);
        let count = preview.folding.side_len(comparison);
        let max_y = (count as f32 * row_height - height).max(0.);
        let x = position.scroll_x;
        let y = (row as f32 * row_height + position.scroll_y).min(max_y);
        if preview.diff_scroll_x == x && preview.diff_scroll_y == y {
            Task::none()
        } else {
            preview.diff_scroll_x = x;
            preview.diff_scroll_y = y;
            self.restore_preview_scroll()
        }
    }

    fn diff_row_height(&self) -> f32 {
        self.workspace.preferences.code_size as f32
            * (f32::from(self.workspace.preferences.code_line_height) / 100.)
    }

    pub(super) fn resize_diff(
        &mut self,
        id: u64,
        before_share: f32,
        finished: bool,
    ) -> Task<Message> {
        if self.preview().id != id || self.workspace.preferences.diff_view != DiffView::SideBySide {
            return Task::none();
        }
        self.workspace.preferences.diff_before_share =
            crate::domain::workspace::Preferences::clamp_diff_before_share(before_share);
        if finished { self.save() } else { Task::none() }
    }

    pub(super) fn expand_unchanged(
        &mut self,
        id: u64,
        range: std::ops::Range<usize>,
    ) -> Task<Message> {
        if self.preview().id == id {
            let preview = &mut self.tabs.files[self.tabs.active];
            if let Some(document) = &preview.document {
                preview.folding.expand(document, range);
            }
        }
        Task::none()
    }

    pub(super) fn move_active_tab(&mut self, right: bool) -> Task<Message> {
        self.tabs.menu = None;
        let Some(target) = self.tabs.move_target(right) else {
            return Task::none();
        };
        self.tabs.files.swap(self.tabs.active, target);
        self.tabs.active = target;
        Task::batch([self.reveal_tab(), self.save()])
    }

    pub(super) fn select_tab(&mut self, id: u64) -> Task<Message> {
        self.modules.deployment.target = None;
        self.tabs.menu = None;
        let Some(index) = self.tabs.files.iter().position(|preview| preview.id == id) else {
            return Task::none();
        };
        if self.preview().id != id {
            self.remember_visit();
            self.editor.menu = None;
            self.editor.rename = None;
            self.editor.renames.preview = None;
        }
        self.tabs.active = index;
        if self.preview().git_log
            && let Some(log) = self.logs.extra.get(&id)
        {
            let scroll = operation::scroll_to(
                log.git.widget_id("commit-history"),
                operation::AbsoluteOffset {
                    x: 0.,
                    y: log.git.history_scroll_y,
                },
            );
            return Task::batch([scroll, self.reveal_tab()]);
        }
        if self.preview().revision.is_none() {
            self.files.selected_path = self.preview().path.clone();
        }
        Task::batch([
            self.focus_selected_tab(),
            self.restore_preview_scroll(),
            self.reveal_tab(),
            self.refresh_preview(),
            self.refresh_editor_marks(),
        ])
    }

    pub(super) fn reconcile_file_tabs(
        &mut self,
        source: &std::path::Path,
        destination: Option<&std::path::Path>,
    ) -> Task<Message> {
        let mut active = self.preview().id;
        let old_index = self.tabs.active;
        let mut reload = Vec::new();
        self.tabs.closed.retain(|tab| !working_under(tab, source));
        for (_, stash) in &mut self.tabs.stash {
            let previous = stash.files.get(stash.active).map(|tab| tab.id);
            stash.files.retain(|tab| !working_under(tab, source));
            stash.closed.retain(|tab| !working_under(tab, source));
            stash.active = stash
                .files
                .iter()
                .position(|tab| Some(tab.id) == previous)
                .unwrap_or_else(|| stash.active.min(stash.files.len().saturating_sub(1)));
        }
        if let Some(destination) = destination {
            for tab in &mut self.tabs.files {
                let Some(Source::Working {
                    path,
                    root,
                    compare,
                }) = &mut tab.source
                else {
                    continue;
                };
                let Ok(relative) = path.strip_prefix(source) else {
                    continue;
                };
                let old_syntax = syntax_for(path);
                *path = if relative.as_os_str().is_empty() {
                    destination.to_path_buf()
                } else {
                    destination.join(relative)
                };
                tab.path = Some(path.clone());
                tab.title = path
                    .strip_prefix(root)
                    .unwrap_or(path)
                    .to_string_lossy()
                    .into_owned();
                self.file_request += 1;
                if active == tab.id {
                    active = self.file_request;
                }
                tab.id = self.file_request;
                if let Some(buffer) = &mut tab.editor {
                    buffer.target = super::editor::Target::Local(path.clone());
                } else if tab.loading
                    || tab.error.is_some()
                    || *compare
                    || old_syntax != syntax_for(path)
                {
                    tab.loading = true;
                    tab.error = None;
                    tab.preparation = Preparation::Text;
                    if let Some(source) = tab.source.clone() {
                        reload.push((tab.id, source));
                    }
                }
            }
        } else {
            self.tabs.files.retain(|tab| !working_under(tab, source));
        }
        if self.tabs.files.is_empty() {
            self.tabs.files.push(Preview::default());
        }
        self.tabs.active = self
            .tabs
            .files
            .iter()
            .position(|tab| tab.id == active)
            .unwrap_or_else(|| old_index.min(self.tabs.files.len() - 1));
        if self
            .changes
            .preview_pending
            .is_some_and(|id| !self.tabs.files.iter().any(|tab| tab.id == id))
        {
            self.changes.preview_pending = None;
        }
        self.modules.deployment.target = None;
        Task::batch(
            reload
                .into_iter()
                .map(|(id, source)| self.read_preview(id, source)),
        )
    }

    fn make_room_for_tab(&mut self) -> bool {
        if self.tabs.files.len() < OPEN_FILE_LIMIT {
            return true;
        }
        let Some(index) = self
            .tabs
            .files
            .iter()
            .position(|tab| tab.editor.as_ref().is_none_or(|buffer| !buffer.protected()))
        else {
            self.notifications
                .error(crate::i18n::Key::FileTabLimit, None);
            return false;
        };
        self.remove_tab(index);
        self.tabs.active = if index < self.tabs.active {
            self.tabs.active - 1
        } else {
            self.tabs.active.min(self.tabs.files.len() - 1)
        };
        true
    }

    fn remove_tab(&mut self, index: usize) {
        if index == self.tabs.active {
            self.remember_visit();
        }
        let closed = self.tabs.files.remove(index);
        let id = closed.id;
        if closed.git_log {
            self.logs.extra.remove(&id);
        }
        if closed.source.is_some() && !closed.temporary {
            // Bound cached documents while retaining recent closures in order.
            if self.tabs.closed.len() == 20 {
                self.tabs.closed.remove(0);
            }
            self.tabs.closed.push(closed);
            self.tabs.trim_closed_documents(CLOSED_DOCUMENT_BYTES);
        }
        if self.changes.preview_pending == Some(id) {
            self.changes.preview_pending = None;
        }
    }

    pub(crate) fn recently_closed(&self) -> impl Iterator<Item = &Preview> {
        self.tabs.closed.iter().rev().filter(|closed| {
            !self.tabs.files.iter().any(|open| {
                open.path == closed.path
                    && open.revision == closed.revision
                    && open.working_comparison() == closed.working_comparison()
            })
        })
    }

    pub(crate) fn unchanged_tab(&self, tab: &Preview) -> bool {
        !tab.working_comparison()
            && tab
                .editor
                .as_ref()
                .is_none_or(|buffer| !buffer.protected() && buffer.error.is_none())
            && (tab.remote
                || tab.revision.is_some()
                || tab.path.as_deref().is_none_or(|path| {
                    matches!(
                        self.changes.status.status(path, false),
                        None | Some(crate::domain::changes::FileStatus::Ignored)
                    )
                }))
    }

    pub(super) fn close_tabs(&mut self, unchanged_only: bool) -> Task<Message> {
        let active = self.preview().id;
        let mut targets = self
            .tabs
            .files
            .iter()
            .filter(|tab| !unchanged_only || self.unchanged_tab(tab))
            .map(|tab| tab.id)
            .collect::<Vec<_>>();
        // Close the active tab last so Reopen restores it first.
        targets.sort_by_key(|id| *id == active);
        let mut reveal = Task::none();
        for id in targets {
            reveal = self.close_tab(id);
        }
        reveal
    }

    pub(super) fn close_tab(&mut self, id: u64) -> Task<Message> {
        self.modules.deployment.target = None;
        self.tabs.menu = None;
        let Some(index) = self.tabs.files.iter().position(|preview| preview.id == id) else {
            return Task::none();
        };
        let active = self.preview().id;
        if self
            .text_search
            .file
            .as_ref()
            .is_some_and(|search| search.tab == id)
        {
            self.text_search.file = None;
        }
        if active == id {
            self.text_search.project = None;
            self.text_search.pinned = false;
        }
        self.remove_tab(index);
        if self.tabs.files.is_empty() {
            self.tabs.files.push(Preview::default());
            self.tabs.active = 0;
            let row = self.files.selected_path.as_ref().filter(|_| {
                self.file_panel_visible
                    && self.file_panel == crate::domain::workspace::FilePanel::Project
            });
            let fallback = if self.workspace.directory().is_some() {
                "empty-search"
            } else {
                "empty-new-space"
            };
            return crate::ui::focus::restore(
                row.map(|path| format!("project:{}", path.display()).into()),
                Some(fallback.into()),
            );
        }
        self.tabs.active = self
            .tabs
            .files
            .iter()
            .position(|preview| preview.id == active)
            .unwrap_or_else(|| {
                if self.workspace.preferences.editor_tabs.activate_left {
                    index.saturating_sub(1)
                } else {
                    index.min(self.tabs.files.len() - 1)
                }
            });
        if active != id {
            return self.reveal_tab();
        }
        self.select_tab(self.preview().id)
    }

    pub(super) fn reopen_selected(&mut self, id: u64) -> Task<Message> {
        self.tabs.menu = None;
        if !self.recently_closed().any(|tab| tab.id == id) {
            return Task::none();
        }
        if let Some(index) = self.tabs.closed.iter().position(|tab| tab.id == id) {
            let selected = self.tabs.closed.remove(index);
            self.tabs.closed.push(selected);
            return self.reopen_closed_tab();
        }
        Task::none()
    }

    pub(super) fn reopen_closed_tab(&mut self) -> Task<Message> {
        while let Some(mut preview) = self.tabs.closed.pop() {
            if self.tabs.files.iter().any(|open| {
                open.path == preview.path
                    && open.revision == preview.revision
                    && open.working_comparison() == preview.working_comparison()
            }) {
                continue;
            }
            let Some(source) = preview.source.clone() else {
                continue;
            };
            if !self.make_room_for_tab() {
                self.tabs.closed.push(preview);
                return Task::none();
            }
            self.file_request += 1;
            preview.id = self.file_request;
            preview.stage_pending = false;
            preview.f4_position = None;
            preview.language_suggestions_dismissed = false;
            preview.loading |=
                preview.document.is_none() || preview.error.is_some() || preview.needs_image();
            preview.preparation = Preparation::Text;
            preview.error = None;
            let read = if preview.loading {
                if let Some(page) = preview
                    .document
                    .as_ref()
                    .and_then(|document| document.page)
                    .or_else(|| {
                        preview
                            .suspended
                            .as_ref()
                            .and_then(|suspended| suspended.page)
                    })
                {
                    let (generation, id) = (self.generation, preview.id);
                    Task::perform(source.read_page(page.cursor, page.version), move |result| {
                        Message::FilePrepared(generation, id, Preparation::Text, result)
                    })
                } else {
                    self.read_preview_mode(preview.id, source, preview.svg_source)
                }
            } else {
                Task::none()
            };
            if self.tabs.files.len() == 1 && !self.tabs.files[0].is_open() {
                self.tabs.files[0] = preview;
            } else {
                self.tabs.files.push(preview);
            }
            return Task::batch([read, self.select_tab(self.file_request)]);
        }
        Task::none()
    }

    pub(super) fn remember_project_tabs(&mut self) {
        if self.workspace.preferences.restore_project_tabs {
            let sessions = &mut self.workspace.project_tabs;
            for (root, stashed) in &self.tabs.stash {
                remember_project(sessions, root, &stashed.files, stashed.active);
            }
            if let Some(root) = &self.tabs.root {
                remember_project(sessions, root, &self.tabs.files, self.tabs.active);
            }
        }
        self.workspace.prune_project_tabs();
    }

    fn restore_project_tabs(&mut self) -> Task<Message> {
        if !self.workspace.preferences.restore_project_tabs {
            return Task::none();
        }
        let Some(root) = self.tabs.root.clone() else {
            return Task::none();
        };
        let Some(session) = self.workspace.project_tabs.get(&root).cloned() else {
            return Task::none();
        };
        let mut reads = Vec::new();
        let mut active = None;
        for (index, tab) in session.files.into_iter().take(OPEN_FILE_LIMIT).enumerate() {
            if tab.path.ends_with(".DS_Store")
                || tab.path.as_os_str().is_empty()
                || !tab
                    .path
                    .components()
                    .all(|part| matches!(part, Component::Normal(_)))
            {
                continue;
            }
            reads.push(self.open_working_file(root.join(tab.path), tab.compare));
            self.preview_mut().editor_position = tab.editor;
            if session.active == Some(index) {
                active = Some(self.preview().id);
            }
        }
        if let Some(id) = active {
            reads.push(self.select_tab(id));
        }
        Task::batch(reads)
    }

    pub(super) fn sync_preview_project(&mut self) -> Task<Message> {
        let root = self.workspace.directory().cloned();
        let mut restored = false;
        if self.tabs.root != root {
            self.remember_project_tabs();
            if let Some(previous) = self.tabs.root.take()
                && self.tabs.keeps_project_state()
            {
                self.tabs.stash_project(previous);
            }
            let stashed = root
                .as_deref()
                .and_then(|root| self.tabs.restore_project(root));
            let stash = std::mem::take(&mut self.tabs.stash);
            self.tabs = State {
                root,
                stash,
                ..State::default()
            };
            if let Some(stashed) = stashed {
                self.tabs.files = stashed.files;
                self.tabs.closed = stashed.closed;
                self.tabs.active = stashed.active;
                restored = true;
            } else {
                return self.restore_project_tabs();
            }
        }
        if restored {
            let resuming: Vec<_> = self
                .tabs
                .files
                .iter()
                .filter(|preview| {
                    preview.loading
                        || (preview.needs_image() && preview.image.is_none())
                        || preview.source.is_some()
                            && (preview.document.is_none() || preview.error.is_some())
                })
                .map(|preview| preview.id)
                .collect();
            let reads: Vec<_> = resuming
                .into_iter()
                .filter_map(|id| self.resume_preview(id))
                .collect();
            return Task::batch(reads.into_iter().chain([
                self.focus_active_editor(),
                self.restore_preview_scroll(),
                self.reveal_tab(),
            ]));
        }
        for preview in &mut self.tabs.files {
            if preview.loading {
                preview.preparation = Preparation::Text;
            }
        }
        let reads = self
            .tabs
            .files
            .iter()
            .filter(|preview| preview.loading)
            .filter_map(|preview| {
                preview
                    .source
                    .clone()
                    .map(|source| self.read_preview(preview.id, source))
            });
        Task::batch(reads.chain([self.restore_preview_scroll(), self.reveal_tab()]))
    }

    /// Restart the background read of a restored preview that was still loading, was
    /// suspended, or failed before its project moved to the background.
    fn resume_preview(&mut self, id: u64) -> Option<Task<Message>> {
        let (source, resume_page) = {
            let preview = self.preview_for_request(id)?;
            let source = preview.source.clone()?;
            let settled = !preview.loading
                && preview.error.is_none()
                && if preview.needs_image() {
                    preview.image.is_some()
                } else {
                    preview.document.is_some()
                };
            if settled {
                return None;
            }
            preview.loading = true;
            preview.preparation = Preparation::Text;
            preview.error = None;
            let page = if preview.document.is_none() {
                preview
                    .document
                    .as_ref()
                    .and_then(|document| document.page)
                    .or_else(|| {
                        preview
                            .suspended
                            .as_ref()
                            .and_then(|suspended| suspended.page)
                    })
            } else {
                None
            };
            (source, page)
        };
        if let Some(page) = resume_page {
            let (generation, request) = (self.generation, id);
            return Some(Task::perform(
                source.read_page(page.cursor, page.version),
                move |result| Message::FilePrepared(generation, request, Preparation::Text, result),
            ));
        }
        Some(self.read_preview(id, source))
    }

    fn focus_selected_tab(&self) -> Task<Message> {
        let tab = self.preview();
        if self.editor_buffer().is_some() {
            return self.focus_active_editor();
        }
        let target = if tab.image.is_some() {
            format!("image-preview-{}", tab.id)
        } else if self.markdown_view_mode()
            == Some(crate::domain::workspace::MarkdownViewMode::Preview)
        {
            crate::ui::markdown::PREVIEW_FOCUS.to_owned()
        } else {
            "tab-actions-trigger".to_owned()
        };
        self.focus_tab_control(target)
    }

    pub(super) fn focus_active_editor(&self) -> Task<Message> {
        if self.editor_buffer().is_none() {
            return Task::none();
        }
        self.focus_tab_control(format!("text-editor-{}", self.preview().id))
    }

    fn focus_tab_control(&self, target: String) -> Task<Message> {
        if self.search_everywhere.dialog.is_some()
            || self.explain.setup.is_some()
            || self.file_search().is_some()
            || self.line_navigation.is_some()
            || self.editor.pending.is_some()
            || self.auth_dialog.is_some()
            || self.space_draft.is_some()
            || self.project_add.is_some()
        {
            return Task::none();
        }
        if self.file_panel_visible
            && matches!(
                self.file_panel,
                crate::domain::workspace::FilePanel::Changes
                    | crate::domain::workspace::FilePanel::Project
            )
        {
            return crate::ui::focus::focus_after_preview(target);
        }
        operation::focus(target)
    }

    pub(super) fn restore_preview_scroll(&self) -> Task<Message> {
        if self.workspace.preferences.diff_view == DiffView::SideBySide
            && self
                .preview()
                .document
                .as_ref()
                .is_some_and(|document| document.comparison.is_some())
        {
            let x = self.preview().diff_scroll_x;
            let y = self.preview().diff_scroll_y;
            return Task::batch([
                operation::scroll_to(Side::Before.scroll_id(), operation::AbsoluteOffset { x, y }),
                if self.is_editable_comparison() {
                    Task::none()
                } else {
                    let (x, y) = self.preview().independent_after.unwrap_or((x, y));
                    operation::scroll_to(
                        Side::After.scroll_id(),
                        operation::AbsoluteOffset { x, y },
                    )
                },
                operation::scroll_to(
                    crate::ui::code::comparison::CENTER_SCROLL_ID,
                    operation::AbsoluteOffset { x: 0., y },
                ),
            ]);
        }
        operation::scroll_to(
            "source-code",
            operation::AbsoluteOffset {
                x: self.preview().scroll_x,
                y: self.preview().scroll_y,
            },
        )
    }

    pub(super) fn reveal_tab(&self) -> Task<Message> {
        let offset = self.tabs.files[..self.tabs.active]
            .iter()
            .filter(|preview| !preview.title.is_empty())
            .map(|preview| {
                let label = crate::ui::tab_label::for_tab(self, preview);
                crate::ui::tab_label::width(&label)
            })
            .sum();
        operation::scroll_to("file-tabs", operation::AbsoluteOffset { x: offset, y: 0. })
    }
}

#[cfg(test)]
pub(super) mod tests;

impl App {
    pub(super) fn add_log_preview(&mut self, id: u64) -> bool {
        if !self.make_room_for_tab() {
            return false;
        }
        if self.tabs.files.len() == 1 && !self.tabs.files[0].is_open() {
            self.tabs.files.clear();
        }
        self.tabs.root = self.workspace.directory().cloned();
        self.tabs.files.push(Preview {
            id,
            git_log: true,
            title: self.i18n.text(crate::i18n::Key::Log),
            ..Default::default()
        });
        true
    }
    pub(super) fn clear_logs(&mut self) {
        self.logs = Default::default();
        let active = self.preview().id;
        self.tabs.files.retain(|tab| !tab.git_log);
        if self.tabs.files.is_empty() {
            self.tabs.files.push(Preview::default());
        }
        self.tabs.active = self
            .tabs
            .files
            .iter()
            .position(|tab| tab.id == active)
            .unwrap_or_default();
    }
}

//! Coordinate file and project searches without blocking the interface.
use super::{App, Message, editor};
use crate::{
    domain::text_search::{self, Excerpt, Options},
    i18n::Key,
    infrastructure::text_search::{Request, Results},
    ui::{
        floating::Placement,
        screens::text_search::{
            PREVIEW_ID, RESULT_HEIGHT, RESULTS_ID, reveal_preview_match, source,
        },
    },
};
use iced::{
    Task,
    widget::{operation, pane_grid, text_editor},
};
use std::{ops::Range, path::PathBuf, sync::Arc, time::Duration};
use tokio_util::sync::CancellationToken;

#[derive(Default)]
pub(crate) struct State {
    pub file: Option<Search>,
    pub project: Option<Search>,
    pub saved: Option<Search>,
    pub pinned: bool,
    pub file_window: Placement,
    pub project_window: Placement,
    pub panes: SearchPanes,
    last_click: Option<(usize, std::time::Instant)>,
    serial: u64,
    replacement_request: u64,
    cancelled: CancellationToken,
    preview_cancelled: CancellationToken,
}

pub(crate) enum SearchPane {
    Results,
    Preview,
}

pub(crate) struct SearchPanes(pub pane_grid::State<SearchPane>);

impl SearchPanes {
    pub(crate) fn results_only() -> &'static pane_grid::State<SearchPane> {
        static PANES: std::sync::LazyLock<pane_grid::State<SearchPane>> =
            std::sync::LazyLock::new(|| {
                let mut panes = SearchPanes::default().0;
                if let Some((&id, _)) = panes
                    .panes
                    .iter()
                    .find(|(_, pane)| matches!(pane, SearchPane::Results))
                {
                    panes.maximize(id);
                }
                panes
            });
        &PANES
    }
}

impl Default for SearchPanes {
    fn default() -> Self {
        Self(pane_grid::State::with_configuration(
            pane_grid::Configuration::Split {
                axis: pane_grid::Axis::Horizontal,
                ratio: 0.5,
                a: Box::new(pane_grid::Configuration::Pane(SearchPane::Results)),
                b: Box::new(pane_grid::Configuration::Pane(SearchPane::Preview)),
            },
        ))
    }
}
#[derive(Clone)]
pub(crate) struct Search {
    pub preview: Option<Arc<source::Preview>>,
    pub snippets: Arc<[source::Snippet]>,
    focus_request: u64,
    return_focus: Option<iced::widget::Id>,
    pub snippet_window: Range<usize>,
    pub query: String,
    pub replacement: String,
    pub replace: bool,
    pub options: Options,
    pub mask: String,
    pub folder: String,
    pub results: Results,
    pub selected: usize,
    pub error: Option<Key>,
    pub busy: bool,
    pub tab: u64,
    pub root: PathBuf,
}
impl Search {
    fn new(tab: u64, root: PathBuf) -> Self {
        Self {
            preview: None,
            snippets: Arc::new([]),
            focus_request: 0,
            return_focus: None,
            snippet_window: 0..0,
            query: String::new(),
            replacement: String::new(),
            replace: false,
            options: Options::default(),
            mask: String::new(),
            folder: String::new(),
            results: Results::default(),
            selected: 0,
            error: None,
            busy: false,
            tab,
            root,
        }
    }

    pub(crate) fn has_matches(&self) -> bool {
        !self.busy && self.error.is_none() && !self.results.hits.is_empty()
    }

    pub(super) fn prepare_results(&mut self) {
        const WINDOW: usize = 20;
        const EDGE: usize = 4;
        let count = self.results.hits.len();
        let range = &self.snippet_window;
        if range.contains(&self.selected)
            && (range.start == 0 || self.selected >= range.start + EDGE)
            && (range.end == count || self.selected + EDGE < range.end)
        {
            return;
        }
        let start = self
            .selected
            .saturating_sub(WINDOW / 2)
            .min(count.saturating_sub(WINDOW));
        let end = (start + WINDOW).min(count);
        if *range == (start..end) {
            return;
        }
        self.snippets = self.results.hits[start..end]
            .iter()
            .map(|hit| source::Snippet::for_match(&hit.path, &hit.found))
            .collect();
        self.snippet_window = start..end;
    }
}
#[derive(Debug, Clone)]
pub(crate) enum Event {
    Preview(u64, usize, CancellationToken, Option<Arc<source::Preview>>),
    Reveal(u64, u64, u8),
    Page(
        u64,
        u64,
        Result<Option<super::line_navigation::LoadedPage>, crate::domain::Failure>,
    ),
    Open(bool),
    OpenReplace,
    RememberFocus(bool, u64, iced::widget::Id),
    Step(bool),
    Jump(usize),
    ResultPage(bool),
    PageReady(u64, bool, usize),
    ScrollPreview(f32, f32),
    Place(bool, Placement),
    ResizePanes(pane_grid::ResizeEvent),
    AdjustPanes(bool),
    Query(bool, String),
    Replacement(String),
    ToggleReplace,
    Option(bool, u8),
    Mask(String),
    Folder(String),
    Run(bool, u64),
    Loaded(bool, u64, Results),
    Move(bool, bool),
    Select(usize),
    Activate,
    Close(bool),
    Replace(bool),
    Replaced {
        request: u64,
        serial: u64,
        tab: u64,
        original: Arc<String>,
        result: Result<Option<String>, crate::domain::Failure>,
    },
    Pin,
    Restore,
    Refresh,
}
impl App {
    pub(crate) fn file_search(&self) -> Option<&Search> {
        self.text_search
            .file
            .as_ref()
            .filter(|search| search.tab == self.preview().id)
    }
    pub(super) fn update_text_search(&mut self, event: Event) -> Task<Message> {
        match event {
            Event::Place(true, placement) => {
                let resized = placement.size != self.text_search.project_window.size;
                self.text_search.project_window = placement;
                if resized {
                    return self.reveal_search_preview();
                }
            }
            Event::Place(false, placement) => self.text_search.file_window = placement,
            Event::AdjustPanes(grow)
                if self
                    .text_search
                    .project
                    .as_ref()
                    .is_some_and(|search| search.preview.is_some()) =>
            {
                if let pane_grid::Node::Split { id, ratio, .. } = *self.text_search.panes.0.layout()
                {
                    let ratio = (ratio + if grow { 0.05 } else { -0.05 }).clamp(0.1, 0.9);
                    return self.update_text_search(Event::ResizePanes(pane_grid::ResizeEvent {
                        split: id,
                        ratio,
                    }));
                }
            }
            Event::ResizePanes(event) => {
                self.text_search.panes.0.resize(event.split, event.ratio);
                return self.reveal_search_preview();
            }
            Event::Preview(serial, index, cancelled, value)
                if serial == self.text_search.serial && !cancelled.is_cancelled() =>
            {
                if let Some(search) = self
                    .text_search
                    .project
                    .as_mut()
                    .filter(|search| search.selected == index)
                {
                    search.preview = value;
                    if let Some(preview) = &search.preview {
                        return reveal_preview_match(preview, true);
                    }
                }
            }
            Event::Reveal(id, serial, attempts)
                if self.preview().id == id
                    && self.text_search.serial == serial
                    && self.file_search().is_some() =>
            {
                if self.preview().loading && attempts < 100 {
                    return Task::perform(
                        async {
                            tokio::time::sleep(Duration::from_millis(50)).await;
                        },
                        move |_| Message::TextSearch(Event::Reveal(id, serial, attempts + 1)),
                    );
                }
                return self.schedule_search(false);
            }
            Event::Page(id, serial, Ok(Some(page)))
                if self.preview().id == id && self.text_search.serial == serial =>
            {
                let task = self.accept_line_preview(*page.document, page.history);
                return Task::batch([task, self.reveal_match()]);
            }
            Event::Page(id, serial, _)
                if self.preview().id == id && self.text_search.serial == serial =>
            {
                if let Some(search) = self.text_search.file.as_mut() {
                    search.error = Some(Key::LineNumberNotFound);
                }
            }
            Event::RememberFocus(project, request, id) => {
                if let Some(search) = self.search_mut(project)
                    && search.focus_request == request
                    && id
                        != iced::widget::Id::new(if project {
                            "project-search"
                        } else {
                            "file-search"
                        })
                {
                    search.return_focus = Some(id);
                }
            }
            Event::Open(_) | Event::OpenReplace => {
                let project = matches!(event, Event::Open(true));
                let replace = matches!(event, Event::OpenReplace);
                if replace && self.editor_buffer().is_none() {
                    return Task::none();
                }
                if self.editor.pending.is_some()
                    || self.auth_dialog.is_some()
                    || self.line_navigation.is_some()
                    || self.space_draft.is_some()
                    || self.project_add.is_some()
                    || self.navigation == super::Navigation::Settings
                {
                    return Task::none();
                }
                if self.text_search.project.is_some() {
                    return operation::focus("project-search");
                }
                if !project && self.file_search().is_some() {
                    if replace && let Some(search) = &mut self.text_search.file {
                        search.replace = true;
                        return operation::focus("file-replacement");
                    }
                    return operation::focus("file-search");
                }
                if !project && self.preview().document.is_none() && self.editor_buffer().is_none() {
                    return Task::none();
                }
                let Some(root) = self.workspace.directory().map(PathBuf::from) else {
                    return Task::none();
                };
                self.search_everywhere.dialog = None;
                let mut search = Search::new(self.preview().id, root);
                if let Some(selected) = self
                    .editor_buffer()
                    .and_then(|buffer| buffer.content.selection())
                    .filter(|text| !text.contains(['\n', '\r']))
                {
                    search.query = selected;
                }
                let request = self.text_search.serial.wrapping_add(1);
                search.focus_request = request;
                search.replace = replace;
                let input = if project {
                    self.text_search.pinned = false;
                    self.text_search.project = Some(search);
                    "project-search"
                } else {
                    let has_query = !search.query.is_empty();
                    self.text_search.file = Some(search);
                    if replace && has_query {
                        "file-replacement"
                    } else {
                        "file-search"
                    }
                };
                let focus = iced::advanced::widget::operate(
                    iced::advanced::widget::operation::focusable::find_focused(),
                )
                .map(move |id| Message::TextSearch(Event::RememberFocus(project, request, id)))
                .chain(operation::focus(input));
                return Task::batch([self.schedule_search(project), focus]);
            }
            Event::Query(project, value) => {
                if let Some(search) = self.search_mut(project) {
                    search.query = value.chars().take(1000).collect();
                }
                return self.schedule_search(project);
            }
            Event::Replacement(value) => {
                if let Some(search) = &mut self.text_search.file {
                    search.replacement = value;
                }
            }
            Event::ToggleReplace => {
                if let Some(search) = &mut self.text_search.file {
                    search.replace = !search.replace;
                    return operation::focus(if search.replace {
                        "file-replacement"
                    } else {
                        "file-search"
                    });
                }
            }
            Event::Option(project, option) => {
                if let Some(search) = self.search_mut(project) {
                    match option {
                        0 => search.options.case = !search.options.case,
                        1 => search.options.word = !search.options.word,
                        _ => search.options.regex = !search.options.regex,
                    }
                }
                return self.schedule_search(project);
            }
            Event::Mask(value) => {
                if let Some(search) = &mut self.text_search.project {
                    search.mask = value;
                }
                return self.schedule_search(true);
            }
            Event::Folder(value) => {
                if let Some(search) = &mut self.text_search.project {
                    search.folder = value;
                }
                return self.schedule_search(true);
            }
            Event::Run(project, serial) if serial == self.text_search.serial => {
                return self.run_search(project, serial);
            }
            Event::Loaded(project, serial, results) if serial == self.text_search.serial => {
                let root = self.workspace.directory().map(PathBuf::from);
                if let Some(search) = self
                    .search_mut(project)
                    .filter(|search| Some(&search.root) == root.as_ref())
                {
                    let previous = search
                        .results
                        .hits
                        .get(search.selected)
                        .map(|hit| (hit.path.clone(), hit.found.line, hit.found.byte_column));
                    search.results = results;
                    search.busy = false;
                    search.selected = previous
                        .and_then(|(path, line, column)| {
                            search.results.hits.iter().position(|hit| {
                                hit.path == path
                                    && (hit.found.line, hit.found.byte_column) == (line, column)
                            })
                        })
                        .unwrap_or(0);
                    search.snippet_window = 0..0;
                }
                if !project {
                    return self.reveal_match();
                }
                self.text_search.last_click = None;
                let task = self.load_search_context(true);
                if self.text_search.pinned {
                    self.text_search.saved = self.text_search.project.clone();
                }
                return task;
            }
            Event::Step(forward) => {
                let project = self.text_search.project.is_some();
                if project || self.file_search().is_some() {
                    return self.update_text_search(Event::Move(project, forward));
                }
            }
            Event::ScrollPreview(x, y) => {
                return operation::scroll_by(PREVIEW_ID, operation::AbsoluteOffset { x, y });
            }
            Event::ResultPage(forward) => {
                let serial = self.text_search.serial;
                return iced::widget::selector::find(iced::widget::Id::new(RESULTS_ID)).then(
                    move |item| {
                        let Some(bounds) = item.and_then(|item| item.visible_bounds()) else {
                            return Task::none();
                        };
                        let rows = (bounds.height / RESULT_HEIGHT).floor().max(1.) as usize;
                        Task::done(Message::TextSearch(Event::PageReady(serial, forward, rows)))
                    },
                );
            }
            Event::PageReady(serial, forward, rows) if self.text_search.serial == serial => {
                if let Some(search) = &self.text_search.project {
                    let next = if forward {
                        search.selected.saturating_add(rows)
                    } else {
                        search.selected.saturating_sub(rows)
                    };
                    return self.update_text_search(Event::Jump(next));
                }
            }
            Event::Jump(index) => {
                if let Some(search) = &mut self.text_search.project
                    && search.has_matches()
                {
                    search.selected = index.min(search.results.hits.len() - 1);
                    self.text_search.last_click = None;
                    return self.load_search_context(true);
                }
            }
            Event::Move(project, forward) => {
                self.text_search.last_click = None;
                if let Some(search) = self.search_mut(project) {
                    if search.busy || search.error.is_some() {
                        return Task::none();
                    }
                    let count = search.results.hits.len();
                    if count > 0 {
                        search.selected = if forward {
                            (search.selected + 1) % count
                        } else {
                            (search.selected + count - 1) % count
                        };
                    }
                }
                if !project {
                    return self.reveal_match();
                }
                return self.load_search_context(true);
            }
            Event::Select(index) => {
                let Some(search) = self.text_search.project.as_mut().filter(|search| {
                    !search.busy && search.error.is_none() && index < search.results.hits.len()
                }) else {
                    return Task::none();
                };
                let double = self.text_search.last_click.is_some_and(|(previous, time)| {
                    previous == index && time.elapsed() < Duration::from_millis(400)
                });
                self.text_search.last_click = Some((index, std::time::Instant::now()));
                if double {
                    return self.update_text_search(Event::Activate);
                }
                if search.selected == index {
                    return Task::none();
                }
                search.selected = index;
                return self.load_search_context(false);
            }
            Event::Activate => {
                if let Some(hit) = self
                    .text_search
                    .project
                    .as_ref()
                    .filter(|search| !search.busy && search.error.is_none())
                    .and_then(|search| search.results.hits.get(search.selected))
                    .cloned()
                {
                    let query = self
                        .text_search
                        .project
                        .as_ref()
                        .map(|search| search.query.clone())
                        .unwrap_or_default();
                    let options = self
                        .text_search
                        .project
                        .as_ref()
                        .map(|search| search.options.clone())
                        .unwrap_or_default();
                    self.text_search.project = None;
                    self.text_search.pinned = false;
                    self.text_search.last_click = None;
                    let task = self.open_file(hit.path.clone());
                    if self.preview().path.as_ref() != Some(&hit.path) {
                        return task;
                    }
                    let mut search = Search::new(
                        self.preview().id,
                        self.workspace
                            .directory()
                            .map(PathBuf::from)
                            .unwrap_or_default(),
                    );
                    search.query = query;
                    search.options = options;
                    search.results.hits.push(hit);
                    self.text_search.file = Some(search);
                    return Task::batch([
                        task,
                        operation::focus("file-search"),
                        Task::done(Message::TextSearch(Event::Reveal(
                            self.preview().id,
                            self.text_search.serial,
                            0,
                        ))),
                    ]);
                }
            }
            Event::Close(project) => {
                self.text_search.cancelled.cancel();
                self.text_search.serial += 1;
                let closed = if project {
                    self.text_search.pinned = false;
                    self.text_search.project.take()
                } else {
                    self.text_search.file.take()
                };
                let focus = closed
                    .filter(|search| search.tab == self.preview().id)
                    .and_then(|search| search.return_focus)
                    .unwrap_or_else(|| format!("text-editor-{}", self.preview().id).into());
                // Both searches share a cancellation token. Resume an interrupted file scan.
                let resume = if project && self.file_search().is_some_and(|search| search.busy) {
                    self.schedule_search(false)
                } else {
                    Task::none()
                };
                return Task::batch([resume, operation::focus(focus)]);
            }
            Event::Replace(all) => {
                let Some(search) = self.file_search() else {
                    return Task::none();
                };
                let Some(buffer) = self.editor_buffer() else {
                    return Task::none();
                };
                let Ok(pattern) = text_search::compile(&search.query, &search.options) else {
                    return Task::none();
                };
                if search.query.is_empty() {
                    return Task::none();
                }
                let original = Arc::clone(&buffer.document.text);
                let expand = search.options.regex;
                let selected = (!all).then_some(search.selected);
                let replacement = search.replacement.clone();
                let tab = search.tab;
                let serial = self.text_search.serial;
                self.text_search.replacement_request += 1;
                let request = self.text_search.replacement_request;
                return Task::perform(
                    async move {
                        let input = Arc::clone(&original);
                        let result = tokio::task::spawn_blocking(move || {
                            text_search::replace(
                                &input,
                                &pattern,
                                &replacement,
                                expand,
                                selected,
                                crate::domain::editor::LIMIT,
                            )
                        })
                        .await
                        .unwrap_or(Err(crate::domain::Failure::Unavailable));
                        Event::Replaced {
                            request,
                            serial,
                            tab,
                            original,
                            result,
                        }
                    },
                    Message::TextSearch,
                );
            }
            Event::Replaced {
                request,
                serial,
                tab,
                original,
                result,
            } if request == self.text_search.replacement_request
                && serial == self.text_search.serial
                && self.file_search().is_some_and(|search| search.tab == tab)
                && self
                    .editor_buffer()
                    .is_some_and(|buffer| Arc::ptr_eq(&buffer.document.text, &original)) =>
            {
                match result {
                    Ok(Some(text)) => return self.update_editor(editor::Event::Replace(tab, text)),
                    Ok(None) => {}
                    Err(crate::domain::Failure::TooLarge) => {
                        self.notifications.error(Key::EditorTooLarge, None)
                    }
                    Err(error) => self.notifications.error(super::error_key(error), None),
                }
            }
            Event::Pin => {
                self.text_search.saved = self.text_search.project.clone();
                self.text_search.pinned = true;
                return operation::focus("project-search");
            }
            Event::Restore => {
                let Some(mut saved) = self.text_search.saved.clone() else {
                    return Task::none();
                };
                self.text_search.cancelled.cancel();
                self.text_search.serial = self.text_search.serial.wrapping_add(1);
                saved.tab = self.preview().id;
                saved.focus_request = self.text_search.serial;
                saved.return_focus = Some("search-restore".into());
                self.text_search.project = Some(saved);
                self.text_search.pinned = true;
                self.text_search.last_click = None;
                self.text_search.cancelled = CancellationToken::new();
                if self
                    .text_search
                    .project
                    .as_ref()
                    .is_some_and(|search| search.preview.is_none())
                {
                    return Task::batch([
                        self.load_search_context(true),
                        operation::focus("project-search"),
                    ]);
                }
                return operation::focus("project-search");
            }
            Event::Refresh => {
                return Task::batch([
                    self.schedule_search(true),
                    operation::focus("project-search"),
                ]);
            }
            _ => {}
        }
        Task::none()
    }
    fn load_search_context(&mut self, reveal: bool) -> Task<Message> {
        self.text_search.preview_cancelled.cancel();
        self.text_search.preview_cancelled = self.text_search.cancelled.child_token();
        let cancelled = self.text_search.preview_cancelled.clone();
        let Some(search) = &mut self.text_search.project else {
            return Task::none();
        };
        search.prepare_results();
        let Some(hit) = search.results.hits.get(search.selected) else {
            return Task::none();
        };
        let Ok(pattern) = text_search::compile(&search.query, &search.options) else {
            return Task::none();
        };
        let serial = self.text_search.serial;
        let index = search.selected;
        let line = hit.found.line;
        let path = hit.path.clone();
        let buffer = self
            .tabs
            .files
            .iter()
            .filter_map(|tab| tab.editor.as_ref())
            .find_map(|buffer| match &buffer.target {
                editor::Target::Local(local) if *local == path => {
                    Some(buffer.document.text.clone())
                }
                _ => None,
            });
        let completion = cancelled.clone();
        let load = Task::perform(
            async move {
                let from_disk = if buffer.is_none() {
                    Some(
                        crate::infrastructure::text_search::preview(
                            path.clone(),
                            line,
                            cancelled.clone(),
                        )
                        .await?,
                    )
                } else {
                    None
                };
                tokio::task::spawn_blocking(move || {
                    if cancelled.is_cancelled() {
                        return None;
                    }
                    let excerpt = match buffer {
                        Some(text) => {
                            let window = Excerpt::window(line);
                            let mut excerpt = Excerpt::new(window.start);
                            for row in text.lines().skip(window.start).take(window.len()) {
                                excerpt.push(row);
                            }
                            excerpt
                        }
                        None => from_disk?,
                    };
                    (!excerpt.source.is_empty())
                        .then(|| Arc::new(source::Preview::new(path, line, excerpt, &pattern)))
                })
                .await
                .ok()
                .flatten()
            },
            move |value| {
                Message::TextSearch(Event::Preview(serial, index, completion.clone(), value))
            },
        );
        if reveal {
            let offset = index.saturating_sub(search.snippet_window.start + 2);
            Task::batch([
                load,
                operation::scroll_to(
                    RESULTS_ID,
                    operation::AbsoluteOffset {
                        x: 0.,
                        y: offset as f32 * RESULT_HEIGHT,
                    },
                ),
            ])
        } else {
            load
        }
    }
    fn search_mut(&mut self, project: bool) -> Option<&mut Search> {
        if project {
            self.text_search.project.as_mut()
        } else {
            self.text_search.file.as_mut()
        }
    }
    pub(super) fn schedule_search(&mut self, project: bool) -> Task<Message> {
        self.text_search.cancelled.cancel();
        self.text_search.cancelled = CancellationToken::new();
        self.text_search.serial += 1;
        let serial = self.text_search.serial;
        if let Some(search) = self.search_mut(project) {
            search.error = None;
            search.preview = None;
            if search.query.is_empty() {
                search.busy = false;
                search.results = Results::default();
                search.snippet_window = 0..0;
                return Task::none();
            }
            search.busy = true;
        }
        Task::perform(
            async {
                tokio::time::sleep(Duration::from_millis(180)).await;
            },
            move |_| Message::TextSearch(Event::Run(project, serial)),
        )
    }
    fn run_search(&mut self, project: bool, serial: u64) -> Task<Message> {
        let search = if project {
            self.text_search.project.as_ref()
        } else {
            self.file_search()
        };
        let Some(search) = search else {
            return Task::none();
        };
        if self.workspace.directory() != Some(&search.root) {
            return Task::none();
        }
        let Ok(pattern) = text_search::compile(&search.query, &search.options) else {
            if let Some(search) = self.search_mut(project) {
                search.error = Some(Key::FindInvalid);
                search.busy = false;
                search.results = Results::default();
            }
            return Task::none();
        };
        let folder = search.root.join(&search.folder);
        if !folder.starts_with(&search.root)
            || std::path::Path::new(&search.folder)
                .components()
                .any(|part| matches!(part, std::path::Component::ParentDir))
        {
            if let Some(search) = self.search_mut(project) {
                search.error = Some(Key::FindFolderInvalid);
                search.busy = false;
            }
            return Task::none();
        }

        if !project {
            let text = self
                .text_buffer()
                .map(|buffer| buffer.document.text.clone())
                .or_else(|| {
                    self.preview()
                        .document
                        .as_ref()
                        .filter(|document| document.page.is_none())
                        .map(|document| std::sync::Arc::new(document.text.clone()))
                });
            if let Some(text) = text {
                let query = search.query.clone();
                let path = self.preview().path.clone().unwrap_or_default();
                return Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            let hits = if query.is_empty() {
                                vec![]
                            } else {
                                text_search::matches(&text, &pattern, 10_000)
                            };
                            Results {
                                hits: hits
                                    .into_iter()
                                    .map(|found| crate::infrastructure::text_search::Hit {
                                        path: path.clone(),
                                        found,
                                    })
                                    .collect(),
                                ..Results::default()
                            }
                        })
                        .await
                        .unwrap_or_default()
                    },
                    move |results| Message::TextSearch(Event::Loaded(false, serial, results)),
                );
            }
        }
        let request = Request {
            root: search.root.clone(),
            folder,
            mask: search.mask.clone(),
            query: search.query.clone(),
            options: search.options.clone(),
            buffers: self.language_buffers().into_iter().collect(),
            file: if project {
                None
            } else {
                self.preview().path.clone()
            },
            cancelled: self.text_search.cancelled.clone(),
        };
        Task::perform(
            crate::infrastructure::text_search::search(request),
            move |results| Message::TextSearch(Event::Loaded(project, serial, results)),
        )
    }
    pub(super) fn reveal_match(&mut self) -> Task<Message> {
        let Some(found) = self
            .file_search()
            .and_then(|search| search.results.hits.get(search.selected))
            .map(|hit| hit.found.clone())
        else {
            return Task::none();
        };
        let id = self.preview().id;
        if let Some(buffer) = self
            .preview_for_request(id)
            .and_then(|tab| tab.editor.as_mut())
        {
            let line = found.line.saturating_sub(1);
            let Some(source) = buffer.content.line(line) else {
                return Task::none();
            };
            // A search result may predate an edit or a file reload.
            if source
                .text
                .get(found.byte_column..found.end_byte_column)
                .is_none()
            {
                return Task::none();
            }
            buffer.content.move_to(text_editor::Cursor {
                position: text_editor::Position {
                    line,
                    column: found.end_byte_column,
                },
                selection: Some(text_editor::Position {
                    line,
                    column: found.byte_column,
                }),
            });
        } else if self.reveal_source_line(found.line) {
            if let Some(preview) = self.preview_for_request(id)
                && let Some(document) = &preview.document
                && let Some(row) = document
                    .line_info
                    .iter()
                    .position(|info| info.number == found.line)
            {
                use crate::ui::code::selection::{Action, Lane, Position};
                preview.selection.update(
                    Action::Start(
                        Lane::Unified,
                        Position {
                            row,
                            byte: found.byte_column,
                        },
                    ),
                    document,
                );
                preview.selection.update(
                    Action::Extend(
                        Lane::Unified,
                        Position {
                            row,
                            byte: found.end_byte_column,
                        },
                    ),
                    document,
                );
                preview.selection.update(Action::End, document);
            }
            return self.restore_preview_scroll();
        } else if self
            .preview()
            .document
            .as_ref()
            .is_some_and(|document| document.page.is_some())
        {
            return self.load_search_page(id, self.text_search.serial, found.line);
        }
        Task::none()
    }
    fn reveal_search_preview(&self) -> Task<Message> {
        self.text_search
            .project
            .as_ref()
            .and_then(|search| search.preview.as_deref())
            .map_or_else(Task::none, |preview| reveal_preview_match(preview, false))
    }
}

impl State {
    pub(super) fn cancel(&mut self) {
        self.cancelled.cancel();
        self.serial += 1;
        self.file = None;
        self.project = None;
        self.saved = None;
        self.pinned = false;
    }
}
#[cfg(test)]
mod tests;

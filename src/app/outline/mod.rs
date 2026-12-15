//! Track the active draft and keep bookmarks separate for each project.
use super::{App, Message};
use crate::domain::{
    language::{
        Position,
        outline::{self, Item},
    },
    workspace::{Bookmark, FilePanel, MarkdownViewMode},
};
use iced::{Point, Task, widget::pane_grid};
use std::{collections::BTreeSet, path::PathBuf, sync::Arc};
#[cfg(test)]
mod tests;

/// Keep the tree pane mounted when the lower tool changes.
pub(crate) struct Dock {
    pub panes: pane_grid::State<FilePanel>,
    tree: pane_grid::Pane,
    lower: Option<pane_grid::Pane>,
    ratio: f32,
}

impl Default for Dock {
    fn default() -> Self {
        let (panes, tree) = pane_grid::State::new(FilePanel::Project);
        Self {
            panes,
            tree,
            lower: None,
            ratio: 0.56,
        }
    }
}
impl Dock {
    pub(super) fn selected(&self) -> Option<FilePanel> {
        self.panes.get(self.lower?).copied()
    }
    pub(super) fn show(&mut self, panel: FilePanel) {
        if let Some(lower) = self.lower.and_then(|id| self.panes.get_mut(id)) {
            *lower = panel;
        } else if let Some((pane, split)) =
            self.panes
                .split(pane_grid::Axis::Horizontal, self.tree, panel)
        {
            self.lower = Some(pane);
            self.panes.resize(split, self.ratio);
        }
    }
    pub(super) fn close(&mut self) {
        if let Some(id) = self.lower.take() {
            let _ = self.panes.close(id);
        }
    }
}

#[derive(Default)]
pub(crate) struct State {
    pub dock: Dock,
    source: Option<(u64, Arc<String>)>,
    request: u64,
    cancel: tokio_util::sync::CancellationToken,
    pub items: Vec<Item>,
    pub query: String,
    pub collapsed: BTreeSet<usize>,
    pub folded: BTreeSet<PathBuf>,
    pub flat: bool,
    pub alphabetical: bool,
    pub hide_fields: bool,
    pub menu: Option<Point>,
    pub editing: Option<(usize, String)>,
    panel: Option<(FilePanel, u64)>,
}

#[derive(Debug, Clone)]
pub(crate) enum Event {
    Resize(pane_grid::ResizeEvent),
    Loaded(u64, Vec<Item>),
    Filter(String),
    Menu(Option<Point>),
    Sort,
    Fields,
    Group,
    Fold(usize),
    Folder(PathBuf),
    Expand(bool),
    Go(usize),
    Toggle,
    Remove(usize),
    Rename(usize),
    Label(String),
    Apply,
    Cancel,
}

impl App {
    pub(crate) fn bookmarks(&self) -> &[Bookmark] {
        self.workspace
            .directory()
            .and_then(|root| self.workspace.bookmarks.get(root))
            .map_or(&[], Vec::as_slice)
    }
    pub(crate) fn bookmark_target(&self) -> Option<(PathBuf, u32)> {
        let tab = self.active_preview()?;
        let (root, path) = tab.working_paths()?;
        if tab.working_comparison() || root != self.workspace.directory()? {
            return None;
        }
        let buffer = tab.editor.as_ref()?;
        Some((
            path.strip_prefix(root).ok()?.to_owned(),
            buffer.content.cursor().position.line as u32,
        ))
    }

    pub(crate) fn lower_file_panel(&self) -> Option<FilePanel> {
        if self.file_panel_visible && self.file_panel == FilePanel::Project {
            self.outline.dock.selected()
        } else {
            None
        }
    }
    pub(super) fn sync_outline(&mut self, task: Task<Message>) -> Task<Message> {
        let panel = self
            .lower_file_panel()
            .map(|panel| (panel, self.generation));
        if self.outline.panel != panel {
            self.outline.panel = panel;
            self.outline.menu = None;
            self.outline.editing = None;
            self.outline.query.clear();
            self.outline.folded.clear();
        }
        let Some((FilePanel::Structure, _)) = panel else {
            self.outline.cancel.cancel();
            if self.outline.source.take().is_some() {
                self.outline.items.clear();
                self.outline.request += 1;
            }
            return task;
        };
        let current = self.active_preview().and_then(|tab| {
            if tab.working_comparison() || tab.loading {
                return None;
            }
            let (_, path) = tab.working_paths()?;
            Some((tab.id, path, &tab.editor.as_ref()?.document.text))
        });
        let Some((id, path, text)) = current else {
            self.outline.cancel.cancel();
            if self.outline.source.take().is_some() {
                self.outline.items.clear();
                self.outline.request += 1;
            }
            return task;
        };
        let same = self
            .outline
            .source
            .as_ref()
            .is_some_and(|(old, _)| *old == id);
        if same
            && self
                .outline
                .source
                .as_ref()
                .is_some_and(|(_, last)| Arc::ptr_eq(last, text))
        {
            return task;
        }
        let path = path.to_owned();
        let text = text.clone();
        if !same {
            self.outline.collapsed.clear();
            self.outline.items.clear();
        }
        self.outline.source = Some((id, text.clone()));
        self.outline.request += 1;
        let request = self.outline.request;
        self.outline.cancel.cancel();
        self.outline.cancel = Default::default();
        let cancel = self.outline.cancel.clone();
        Task::batch([
            task,
            Task::perform(
                async move {
                    if same {
                        tokio::time::sleep(std::time::Duration::from_millis(180)).await;
                    }
                    if cancel.is_cancelled() {
                        return Vec::new();
                    }
                    tokio::task::spawn_blocking(move || outline::parse(&path, &text))
                        .await
                        .unwrap_or_default()
                },
                move |rows| Message::Outline(Event::Loaded(request, rows)),
            ),
        ])
    }

    pub(super) fn update_outline(&mut self, event: Event) -> Task<Message> {
        if !matches!(event, Event::Loaded(..)) {
            self.outline.menu = None;
        }
        match event {
            Event::Resize(event) => {
                if event.ratio.is_finite() && self.lower_file_panel().is_some() {
                    let dock = &mut self.outline.dock;
                    dock.ratio = event.ratio.clamp(0.15, 0.85);
                    dock.panes.resize(event.split, dock.ratio);
                }
            }
            Event::Loaded(request, items) => {
                if request == self.outline.request {
                    self.outline.items = items;
                }
            }
            Event::Menu(point) => self.outline.menu = point,
            Event::Filter(s) => {
                self.outline.query = s;
                return iced::widget::operation::scroll_to(
                    "outline-browser",
                    iced::widget::operation::AbsoluteOffset { x: 0., y: 0. },
                );
            }
            Event::Fields => self.outline.hide_fields ^= true,
            Event::Group => self.outline.flat ^= true,
            Event::Sort => self.outline.alphabetical ^= true,
            Event::Fold(index) => {
                if !self.outline.collapsed.remove(&index) {
                    self.outline.collapsed.insert(index);
                }
            }
            Event::Folder(path) => {
                if !self.outline.folded.remove(&path) {
                    self.outline.folded.insert(path);
                }
            }
            Event::Expand(expand) => {
                self.outline.collapsed.clear();
                self.outline.folded.clear();
                if !expand {
                    self.outline.collapsed.extend(0..self.outline.items.len());
                    self.outline.folded = self.bookmarks().iter().map(|b| b.path.clone()).collect();
                }
            }
            Event::Go(index) => {
                let Some(root) = self.workspace.directory() else {
                    return Task::none();
                };
                let (path, position) = if self.lower_file_panel() == Some(FilePanel::Bookmarks) {
                    let Some(mark) = self.bookmarks().get(index) else {
                        return Task::none();
                    };
                    if mark
                        .path
                        .components()
                        .any(|c| !matches!(c, std::path::Component::Normal(_)))
                    {
                        return Task::none();
                    }
                    (
                        root.join(&mark.path),
                        Position {
                            line: mark.line,
                            character: 0,
                        },
                    )
                } else {
                    let Some(item) = self.outline.items.get(index) else {
                        return Task::none();
                    };
                    let Some((_, path)) = self.preview().working_paths() else {
                        return Task::none();
                    };
                    (path.to_owned(), item.position)
                };
                let mode = if self.workspace.preferences.markdown_view_mode
                    == MarkdownViewMode::Preview
                    && crate::domain::language::Language::for_path(&path)
                        == Some(crate::domain::language::Language::Markdown)
                    && self.markdown_view_mode().is_some()
                {
                    self.set_markdown_view_mode(self.preview().id, MarkdownViewMode::Split)
                } else {
                    Task::none()
                };
                return Task::batch([mode, self.jump_to_symbol(path, position)]);
            }
            Event::Rename(i) => {
                self.outline.editing = self.bookmarks().get(i).map(|b| (i, b.label.clone()));
                if self.outline.editing.is_some() {
                    return crate::ui::focus::focus_and_reveal("bookmark-label");
                }
            }
            Event::Label(label) => {
                if let Some((_, s)) = &mut self.outline.editing {
                    *s = label.chars().take(160).collect()
                }
            }
            Event::Cancel => {
                if let Some((i, _)) = self.outline.editing.take() {
                    return crate::ui::focus::focus_and_reveal(format!("bookmark-{i}"));
                }
            }
            Event::Apply | Event::Remove(_) | Event::Toggle => {
                let Some(root) = self.workspace.directory().cloned() else {
                    return Task::none();
                };
                let restore = match event {
                    Event::Apply if self.outline.query.is_empty() => self
                        .outline
                        .editing
                        .as_ref()
                        .map(|(i, _)| format!("bookmark-{i}")),
                    Event::Apply | Event::Remove(_) => Some("outline-filter".into()),
                    _ => None,
                };
                let target = self.bookmark_target();
                let marks = self.workspace.bookmarks.entry(root).or_default();
                match event {
                    Event::Toggle => {
                        let Some((path, line)) = target else {
                            return Task::none();
                        };
                        if let Some(i) = marks.iter().position(|b| b.path == path && b.line == line)
                        {
                            marks.remove(i);
                        } else {
                            marks.push(Bookmark {
                                path,
                                line,
                                label: String::new(),
                            });
                        }
                    }
                    Event::Remove(i) if i < marks.len() => {
                        marks.remove(i);
                    }
                    Event::Apply => {
                        if let Some((i, s)) = self.outline.editing.take()
                            && let Some(mark) = marks.get_mut(i)
                        {
                            mark.label = s.trim().to_owned();
                        }
                    }
                    _ => return Task::none(),
                }
                self.outline.editing = None;
                let saved = self.save();
                if let Some(id) = restore {
                    return Task::batch([saved, crate::ui::focus::focus_and_reveal(id)]);
                }
                return saved;
            }
        }
        Task::none()
    }
}

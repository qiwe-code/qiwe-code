//! Navigate to language-server definitions using existing file tabs.

use super::{Event, Target, semantic_source::Snapshot};
use crate::{
    app::{App, Message},
    domain::language::{Position, Range},
    i18n::Key,
    infrastructure::language_server::usage_previews,
    ui::{code, theme::Tone},
};
use iced::{Task, widget::text_editor};
use serde_json::Value;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
use tokio_util::sync::CancellationToken;

#[cfg(test)]
mod tests;

#[derive(Debug, Clone)]
pub(crate) struct Excerpt {
    pub highlight: std::ops::Range<usize>,
    pub colors: Arc<Vec<(String, Tone)>>,
}

#[derive(Debug, Clone)]
pub(crate) struct Definition {
    pub path: PathBuf,
    pub range: Range,
    pub context: Option<String>,
    pub excerpt: Option<Excerpt>,
}

#[derive(Debug, Clone)]
pub(crate) struct HistoricalTarget {
    pub tab: u64,
    pub root: PathBuf,
    pub path: String,
    pub revision: String,
    pub position: Position,
}

#[derive(Debug, Clone)]
pub(crate) struct Locations {
    pub targets: Vec<Definition>,
    pub usages: Option<String>,
    drafts: Vec<(PathBuf, Arc<String>)>,
}

impl Locations {
    pub(super) fn definitions(targets: Vec<Definition>) -> Self {
        Self {
            targets,
            usages: None,
            drafts: Vec::new(),
        }
    }
    pub(super) fn usages(
        mut targets: Vec<Definition>,
        symbol: String,
        drafts: Vec<(PathBuf, Arc<String>)>,
    ) -> Self {
        targets.sort_by(|a, b| {
            a.path.cmp(&b.path).then_with(|| {
                (a.range.start.line, a.range.start.character)
                    .cmp(&(b.range.start.line, b.range.start.character))
            })
        });
        targets.dedup_by(|a, b| a.path == b.path && a.range.start == b.range.start);
        Self {
            targets,
            usages: Some(symbol),
            drafts,
        }
    }

    async fn excerpts(
        positions: Vec<(PathBuf, Range)>,
        drafts: Vec<(PathBuf, Arc<String>)>,
        cancel: CancellationToken,
    ) -> std::io::Result<Vec<Option<Excerpt>>> {
        tokio::task::spawn_blocking(move || {
            if cancel.is_cancelled() {
                return Err(std::io::ErrorKind::Interrupted.into());
            }
            let languages: Vec<_> = positions
                .iter()
                .map(|(path, _)| code::syntax_for(path))
                .collect();
            let mut syntax = std::collections::HashMap::new();
            languages
                .into_iter()
                .zip(usage_previews::read(positions, drafts, &cancel)?)
                .map(|(language, excerpt)| {
                    if cancel.is_cancelled() {
                        return Err(std::io::ErrorKind::Interrupted.into());
                    }
                    Ok(excerpt.map(|excerpt| {
                        let colors = syntax.entry((language, excerpt.text)).or_insert_with_key(
                            |(language, text)| {
                                Arc::new(code::snippets::colored_line(language, text))
                            },
                        );
                        Excerpt {
                            highlight: excerpt.highlight,
                            colors: Arc::clone(colors),
                        }
                    }))
                })
                .collect()
        })
        .await
        .map_err(std::io::Error::other)?
    }
}

impl Definition {
    fn declares(&self, path: &Path, start: Position, name: &str) -> bool {
        if self.path != path || self.range.start.line != start.line {
            return false;
        }
        if self.range.start == start {
            return true;
        }
        // A server can include a leading sigil, such as the dot in a CSS class selector.
        self.range.start.character.checked_add(1) == Some(start.character)
            && self.range.end.line == start.line
            && start
                .character
                .checked_add(name.encode_utf16().count() as u32)
                == Some(self.range.end.character)
    }
}

/// Byte range in one shaped editor line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Symbol {
    pub line: usize,
    pub bytes: std::ops::Range<usize>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Location {
    Definition,
    Type,
    Implementation,
    References,
}

impl Location {
    fn method(self) -> &'static str {
        match self {
            Self::Definition => "textDocument/definition",
            Self::Type => "textDocument/typeDefinition",
            Self::Implementation => "textDocument/implementation",
            Self::References => "textDocument/references",
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) enum Origin {
    Caret(text_editor::Position, u64),
    Hover(u64),
    Click(text_editor::Position, u64),
    Package(text_editor::Position, u64),
}

pub(super) struct Hover {
    tab: u64,
    generation: u64,
    session: u64,
    snapshot: Arc<String>,
    symbol: Symbol,
    revision: u64,
    cancel: tokio_util::sync::CancellationToken,
    targets: Option<Vec<Definition>>,
}

impl Drop for Hover {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

pub(crate) struct Search {
    revision: u64,
    session: u64,
    tab: u64,
    source: Snapshot,
    caret: Option<text_editor::Position>,
    pub anchor: text_editor::Position,
    pub(super) cancel: CancellationToken,
}

pub(crate) struct Notice {
    tab: u64,
    revision: u64,
    source: Snapshot,
    caret: Option<text_editor::Position>,
    pub anchor: text_editor::Position,
    pub key: Key,
}

impl Drop for Search {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

impl App {
    pub(crate) fn definition_link(&self) -> Option<&Symbol> {
        let hover = self.editor.definition_hover.as_ref()?;
        hover.targets.as_ref().filter(|list| !list.is_empty())?;
        Some(&hover.symbol)
    }

    pub(in crate::app) fn clear_definition_hover(&mut self) {
        self.editor.definition_hover = None;
    }

    pub(in crate::app) fn dismiss_stale_definition_hover(&mut self) {
        if self.editor.location_notice.as_ref().is_some_and(|notice| {
            self.navigation != crate::app::Navigation::Files
                || self.preview().id != notice.tab
                || !notice.source.matches(self)
                || notice.source.caret(self) != notice.caret
        }) {
            self.editor.location_notice = None;
        }
        if self.editor.location_search.as_ref().is_some_and(|search| {
            self.navigation != crate::app::Navigation::Files
                || self.preview().id != search.tab
                || self.editor.session_revision != search.session
                || !search.source.matches(self)
                || search
                    .caret
                    .is_some_and(|caret| search.source.caret(self) != Some(caret))
        }) {
            self.editor.location_search = None;
            self.editor.definition_request = None;
        }
        if self
            .editor
            .definition_request
            .is_some_and(|(tab, _)| self.preview().id != tab)
        {
            self.editor.definition_request = None;
            self.editor.definitions.clear();
            self.editor.usage_symbol = None;
            self.editor.definition_anchor = None;
            self.editor.location_previews = None;
        }
        if let Some(hover) = &self.editor.definition_hover
            && (hover.generation != self.generation
                || hover.session != self.editor.session_revision
                || hover.tab != self.preview().id
                || self.navigation == crate::app::Navigation::Settings
                || self
                    .editor_buffer()
                    .is_none_or(|buffer| !Arc::ptr_eq(&buffer.document.text, &hover.snapshot)))
        {
            self.editor.definition_hover = None;
        }
    }

    pub(super) fn point_at_definition(
        &mut self,
        tab: u64,
        symbol: Option<Symbol>,
        click: bool,
    ) -> Task<Message> {
        if tab != self.preview().id {
            return Task::none();
        }
        let Some(symbol) = symbol else {
            self.editor.definition_hover = None;
            return Task::none();
        };
        self.dismiss_stale_definition_hover();
        if let Some(hover) = &self.editor.definition_hover
            && hover.symbol == symbol
        {
            if !click {
                return Task::none();
            }
            if let Some(targets) = &hover.targets
                && let Some(buffer) = self.editor_buffer()
                && let Target::Local(path) = &buffer.target
                && let Some(line) = buffer.content.line(symbol.line)
                && let Some(prefix) = line.text.get(..symbol.bytes.start)
                && let Some(name) = line.text.get(symbol.bytes.clone())
            {
                let start = Position {
                    line: symbol.line as u32,
                    character: prefix.encode_utf16().count() as u32,
                };
                if !targets
                    .iter()
                    .any(|target| target.declares(path, start, name))
                {
                    let Some((source, _)) = Snapshot::current(self) else {
                        return Task::none();
                    };
                    let anchor = text_editor::Position {
                        line: symbol.line,
                        column: symbol.bytes.start,
                    };
                    return self.follow_definitions(
                        Locations::definitions(targets.clone()),
                        source,
                        anchor,
                    );
                }
            }
        }
        self.editor.definition_hover = None;
        let Some(buffer) = self.editor_buffer() else {
            return Task::none();
        };
        if !matches!(buffer.target, Target::Local(_)) {
            return Task::none();
        }
        let Some(line) = buffer.content.line(symbol.line) else {
            return Task::none();
        };
        let Some(name) = line.text.get(symbol.bytes.clone()) else {
            return Task::none();
        };
        // Ask inside the name, past identifier prefixes such as the dollar sign in $PORT.
        let column = symbol.bytes.start + name.char_indices().nth(1).map_or(0, |(index, _)| index);
        let cursor = text_editor::Position {
            line: symbol.line,
            column,
        };
        let snapshot = buffer.document.text.clone();
        self.editor.definition_revision += 1;
        let revision = self.editor.definition_revision;
        if click {
            return self.begin_location_search(
                cursor,
                Location::Definition,
                Origin::Click(cursor, revision),
            );
        }
        let cancel = tokio_util::sync::CancellationToken::new();
        self.editor.definition_hover = Some(Hover {
            tab,
            generation: self.generation,
            session: self.editor.session_revision,
            snapshot,
            symbol,
            revision,
            cancel: cancel.clone(),
            targets: None,
        });
        self.request_locations_at(
            cursor,
            Location::Definition,
            Origin::Hover(revision),
            cancel,
        )
    }

    pub(super) fn request_locations(&mut self, location: Location) -> Task<Message> {
        let Some(cursor) = Snapshot::current(self).and_then(|(source, _)| source.caret(self))
        else {
            return Task::none();
        };
        self.editor.definition_revision += 1;
        let revision = self.editor.definition_revision;
        self.begin_location_search(cursor, location, Origin::Caret(cursor, revision))
    }

    fn begin_location_search(
        &mut self,
        cursor: text_editor::Position,
        location: Location,
        origin: Origin,
    ) -> Task<Message> {
        let Some((source, _)) = Snapshot::current(self) else {
            return Task::none();
        };
        if self.workspace.directory().is_none()
            || source
                .line(self, cursor.line)
                .is_none_or(|line| line.get(..cursor.column).is_none())
        {
            return Task::none();
        }
        // Release the language session if the modifier key also started a pointer lookup.
        self.clear_definition_hover();
        let cancel = CancellationToken::new();
        let tab = self.preview().id;
        let revision = self.editor.definition_revision;
        self.editor.definition_request = Some((tab, revision));
        self.editor.definitions.clear();
        self.editor.usage_symbol = None;
        self.editor.definition_anchor = None;
        self.editor.location_notice = None;
        self.editor.location_previews = None;
        self.editor.location_search = Some(Search {
            tab,
            revision,
            session: self.editor.session_revision,
            source,
            caret: matches!(origin, Origin::Caret(..)).then_some(cursor),
            anchor: cursor,
            cancel: cancel.clone(),
        });
        self.request_locations_at(cursor, location, origin, cancel)
    }

    pub(in crate::app) fn request_dependency_at_caret(
        &self,
        request: u64,
        cancel: tokio_util::sync::CancellationToken,
    ) -> Task<Message> {
        let Some(cursor) = Snapshot::current(self).and_then(|(source, _)| source.caret(self))
        else {
            return Task::done(Message::Dependencies(
                crate::app::dependencies::Event::Located(request, vec![]),
            ));
        };
        self.request_locations_at(
            cursor,
            Location::Definition,
            Origin::Package(cursor, request),
            cancel,
        )
    }

    fn request_locations_at(
        &self,
        cursor: text_editor::Position,
        location: Location,
        origin: Origin,
        cancel: CancellationToken,
    ) -> Task<Message> {
        use crate::infrastructure::language_server::service::Query;
        let Some((source, path)) = Snapshot::current(self) else {
            return Task::none();
        };
        let Some(root) = self.workspace.directory().map(ToOwned::to_owned) else {
            return Task::none();
        };
        let tab = self.preview().id;
        let Some(line) = source.line(self, cursor.line) else {
            return Task::none();
        };
        let Some(prefix) = line.get(..cursor.column) else {
            return Task::none();
        };
        let position = Position {
            line: cursor.line as u32,
            character: prefix.encode_utf16().count() as u32,
        };
        let token = crate::domain::language::hover::word(
            &line,
            cursor.column,
            crate::domain::language::hover::is_stylesheet(&path),
        )
        .map(|bytes| {
            (
                line[bytes.clone()].to_owned(),
                line[bytes.start..cursor.column].encode_utf16().count() as u32,
            )
        });
        let generation = self.generation;
        let service = Arc::clone(&self.editor.languages);
        let session_revision = self.editor.session_revision;
        let configured = self.workspace.preferences.language_servers.clone();
        let buffers = self.language_buffers();
        Task::future(async move {
            let method = location.method();
            if matches!(origin, Origin::Hover(_)) {
                tokio::select! {
                    () = cancel.cancelled() => return None,
                    () = tokio::time::sleep(std::time::Duration::from_millis(100)) => {}
                }
            }
            let query = Query::Cancellable(method, cancel.clone());
            let text = match source.load(&path).await {
                Ok(text) => text,
                Err(key) => {
                    return Some(Event::Definitions(
                        generation,
                        tab,
                        source,
                        origin,
                        Err(key),
                    ));
                }
            };
            let Some(position) = source.absolute_position(&text, position) else {
                return Some(Event::Definitions(
                    generation,
                    tab,
                    source,
                    origin,
                    Err(crate::i18n::Key::EditorConflict),
                ));
            };
            let mut service = tokio::select! {
                () = cancel.cancelled() => return None,
                lock = service.lock() => lock,
            };
            service.configure(&configured);
            let drafts = if matches!(location, Location::Definition | Location::References)
                && !matches!(origin, Origin::Hover(_) | Origin::Package(..))
            {
                buffers.clone()
            } else {
                Vec::new()
            };
            service.maintain(&root, buffers).await;
            let result = service.request(&root, &path, &text, position, query).await;
            let definitions = async {
                let mut targets = parse(result?, &root);
                let (name, offset) = token
                    .as_ref()
                    .map_or(("", 0), |(name, offset)| (name.as_str(), *offset));
                let start = Position {
                    line: position.line,
                    character: position.character - offset,
                };
                let is_declaration = |target: &Definition| target.declares(&path, start, name);
                let on_declaration = matches!(location, Location::Definition)
                    && !matches!(origin, Origin::Hover(_) | Origin::Package(..))
                    && targets.iter().any(is_declaration);
                if on_declaration {
                    let result = service
                        .request(
                            &root,
                            &path,
                            &text,
                            position,
                            Query::Cancellable(Location::References.method(), cancel.clone()),
                        )
                        .await?;
                    targets = parse(result, &root);
                    targets.retain(|target| !is_declaration(target));
                }
                drop(service);
                let mut targets = tokio::select! {
                    ()=cancel.cancelled()=>return Err(std::io::ErrorKind::Interrupted.into()),
                    paths=prepare_paths(targets, root, !matches!(origin, Origin::Caret(..)), cancel.clone())=>paths?,
                };
                if matches!(origin, Origin::Package(..)) {
                    for target in &mut targets {
                        if let Ok(path) = tokio::fs::canonicalize(&target.path).await {
                            target.path = path;
                        }
                    }
                }
                if on_declaration || matches!(location, Location::References) {
                    let symbol = token.map(|(name, _)| name).unwrap_or_default();
                    Ok(Locations::usages(targets, symbol, drafts))
                } else {
                    Ok(Locations::definitions(targets))
                }
            }
            .await
            .map_err(super::language_error);
            Some(Event::Definitions(
                generation,
                tab,
                source,
                origin,
                definitions,
            ))
        })
        .and_then(move |event| {
            Task::done(Message::Editor(Event::SessionResult(
                session_revision,
                Box::new(event),
            )))
        })
    }

    pub(super) fn receive_definitions(
        &mut self,
        generation: u64,
        tab: u64,
        source: Snapshot,
        origin: Origin,
        definitions: Result<Locations, crate::i18n::Key>,
    ) -> Task<Message> {
        if generation != self.generation || self.preview().id != tab || !source.matches(self) {
            return Task::none();
        }
        if let Origin::Click(_, revision) | Origin::Caret(_, revision) = origin
            && self
                .editor
                .location_search
                .as_ref()
                .is_some_and(|search| search.revision == revision)
        {
            self.editor.location_search = None;
        }
        match origin {
            Origin::Package(cursor, request) if source.caret(self) == Some(cursor) => {
                let paths = definitions
                    .map(|found| found.targets.into_iter().map(|d| d.path).collect())
                    .unwrap_or_default();
                return self
                    .update_dependencies(crate::app::dependencies::Event::Located(request, paths));
            }
            Origin::Hover(revision) => {
                if let Some(hover) = &mut self.editor.definition_hover
                    && hover.revision == revision
                {
                    hover.targets =
                        Some(definitions.map(|found| found.targets).unwrap_or_default());
                }
            }
            Origin::Click(anchor, revision)
                if self.editor.definition_request == Some((tab, revision)) =>
            {
                self.editor.definition_request = None;
                if let Ok(found) = definitions {
                    return self.follow_definitions(found, source, anchor);
                }
            }
            Origin::Caret(cursor, revision)
                if self.editor.definition_request == Some((tab, revision))
                    && source.caret(self) == Some(cursor) =>
            {
                match definitions {
                    Err(key) => self.notifications.error(key, None),
                    Ok(found) => return self.follow_definitions(found, source, cursor),
                }
            }
            _ => {}
        }
        Task::none()
    }

    fn follow_definitions(
        &mut self,
        found: Locations,
        source: Snapshot,
        anchor: text_editor::Position,
    ) -> Task<Message> {
        self.editor.definition_hover = None;
        self.editor.location_notice = None;
        self.editor.location_previews = None;
        let tab = self.preview().id;
        let revision = self.editor.definition_revision;
        self.editor.definition_request = Some((tab, revision));
        self.editor.definition_selected = 0;
        self.editor.definition_anchor = Some(anchor);
        self.editor.definition_side = source.comparison_side();
        self.editor.usage_symbol = found.usages;
        self.editor.definitions = found.targets;
        if self.editor.definitions.is_empty() {
            let key = if self.editor.usage_symbol.is_some() {
                crate::i18n::Key::EditorNoUsages
            } else {
                crate::i18n::Key::EditorNoLocations
            };
            self.editor.location_notice = Some(Notice {
                tab,
                revision,
                caret: source.caret(self),
                source,
                anchor,
                key,
            });
            return Task::perform(
                async { tokio::time::sleep(std::time::Duration::from_millis(2400)).await },
                move |()| Message::Editor(Event::ClearLocationNotice(revision)),
            );
        } else if self.editor.definitions.len() == 1 && self.editor.usage_symbol.is_none() {
            return self.open_definition(0);
        }
        if self.editor.usage_symbol.is_none() {
            return Task::none();
        }
        let positions = self
            .editor
            .definitions
            .iter()
            .map(|target| (target.path.clone(), target.range))
            .collect();
        let cancel = CancellationToken::new();
        self.editor.location_previews = Some(cancel.clone().drop_guard());
        Task::perform(
            Locations::excerpts(positions, found.drafts, cancel),
            move |result| {
                Message::Editor(Event::LocationPreviews(tab, revision, source, result.ok()))
            },
        )
    }

    pub(super) fn clear_location_notice(&mut self, revision: u64) {
        if self
            .editor
            .location_notice
            .as_ref()
            .is_some_and(|notice| notice.revision == revision)
        {
            self.editor.location_notice = None;
        }
    }

    pub(super) fn receive_location_previews(
        &mut self,
        tab: u64,
        revision: u64,
        source: Snapshot,
        excerpts: Option<Vec<Option<Excerpt>>>,
    ) {
        if self.preview().id != tab || self.editor.definition_request != Some((tab, revision)) {
            return;
        }
        self.editor.location_previews = None;
        if let Some(excerpts) = excerpts
            && source.matches(self)
        {
            for (definition, excerpt) in self.editor.definitions.iter_mut().zip(excerpts) {
                definition.excerpt = excerpt;
            }
        }
    }

    pub(super) fn open_definition(&mut self, index: usize) -> Task<Message> {
        let Some(target) = self.editor.definitions.get(index).cloned() else {
            return Task::none();
        };
        self.editor.definitions.clear();
        self.editor.definition_request = None;
        self.editor.location_previews = None;
        let side = self.editor.definition_side.take();
        if let Some(side) = side
            && let Some((root, revision)) = self.preview().historical_revision(side)
        {
            if self.preview().path.as_ref() == Some(&target.path)
                && self
                    .preview()
                    .document
                    .as_ref()
                    .is_some_and(|document| document.comparison.is_some())
            {
                return self.jump_within_comparison(target, side);
            }
            if let Ok(relative) = target.path.strip_prefix(root) {
                let path = relative
                    .components()
                    .map(|part| part.as_os_str().to_str())
                    .collect::<Option<Vec<_>>>()
                    .map(|segments| segments.join("/"));
                if let Some(path) = path {
                    let destination = HistoricalTarget {
                        tab: self.preview().id,
                        root: root.to_owned(),
                        path,
                        revision: revision.to_owned(),
                        position: target.range.start,
                    };
                    if self.preview().path.as_ref() == Some(&target.path) {
                        return self.open_historical_definition(destination);
                    }
                    return self.resolve_historical_target(destination, target.path);
                }
            }
        }
        self.jump_to_definition(target)
    }

    fn resolve_historical_target(
        &self,
        mut target: HistoricalTarget,
        working: PathBuf,
    ) -> Task<Message> {
        let draft = self
            .language_buffers()
            .into_iter()
            .find_map(|(path, text)| (path == working).then_some(text));
        Task::perform(
            async move {
                let (current, historical) = tokio::join!(
                    async {
                        if let Some(text) = draft {
                            Ok(text)
                        } else {
                            crate::infrastructure::workspace::read(target.root.clone(), working)
                                .await
                                .map(Arc::new)
                        }
                    },
                    crate::infrastructure::repository::blob(
                        target.root.clone(),
                        target.revision.clone(),
                        target.path.clone()
                    ),
                );
                if let (Ok(current), Ok(historical)) = (current, historical)
                    && let Some(position) = crate::app::tabs::position::map_source_position(
                        &current,
                        &historical,
                        target.position,
                    )
                {
                    target.position = position;
                }
                target
            },
            |target| Message::Editor(Event::HistoricalDefinition(target)),
        )
    }
}

/// Open a linked dependency from its real directory when it lives outside the project.
async fn prepare_paths(
    mut targets: Vec<Definition>,
    root: PathBuf,
    existing_only: bool,
    cancel: CancellationToken,
) -> std::io::Result<Vec<Definition>> {
    if targets.is_empty() {
        return Ok(targets);
    }
    tokio::task::spawn_blocking(move || {
        use std::collections::HashMap;

        let root = root.canonicalize().ok();
        let mut files = HashMap::new();
        for target in targets.iter() {
            if cancel.is_cancelled() {
                return Err(std::io::ErrorKind::Interrupted.into());
            }
            if files.contains_key(&target.path) {
                continue;
            }
            let resolved = target.path.canonicalize().ok();
            let resolved = if existing_only {
                if let Some(path) = resolved
                    && path.is_file()
                {
                    Some(path)
                } else {
                    None
                }
            } else {
                resolved
            };
            files.insert(target.path.clone(), resolved);
        }
        targets.retain_mut(|target| {
            let Some(resolved) = files.get(&target.path).and_then(Option::as_ref) else {
                return !existing_only;
            };
            if root
                .as_ref()
                .is_some_and(|root| !resolved.starts_with(root))
            {
                target.path.clone_from(resolved);
            }
            true
        });
        Ok(targets)
    })
    .await
    .map_err(std::io::Error::other)?
}

fn parse(value: Value, root: &std::path::Path) -> Vec<Definition> {
    // File URLs omit the Windows verbatim prefix used by canonical project paths.
    let server_root = url::Url::from_directory_path(root)
        .ok()
        .and_then(|uri| uri.to_file_path().ok());
    let values = match value {
        Value::Array(values) => values,
        Value::Null => return Vec::new(),
        value => vec![value],
    };
    values
        .into_iter()
        .filter_map(|value| {
            let uri = value["uri"]
                .as_str()
                .or_else(|| value["targetUri"].as_str())?;
            let uri = url::Url::parse(uri).ok()?;
            if uri.scheme() != "file" {
                return None;
            }
            let path = uri.to_file_path().ok()?;
            let path = server_root
                .as_ref()
                .and_then(|base| path.strip_prefix(base).ok())
                .map(|relative| root.join(relative))
                .unwrap_or(path);
            let range = serde_json::from_value(
                value
                    .get("targetSelectionRange")
                    .or_else(|| value.get("range"))?
                    .clone(),
            )
            .ok()?;
            Some(Definition {
                path,
                range,
                context: value["context"].as_str().map(str::to_owned),
                excerpt: None,
            })
        })
        .collect()
}

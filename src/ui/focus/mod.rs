//! Move focus between form fields or tree rows and keep the focused item visible.

mod control;
pub(crate) use control::{
    ScrollText, adjustable, control, draw_focus_ring, indexed_row, menu_row, menu_row_with_id,
    menu_trigger, optional_setting, reading, setting, tree_link, tree_row,
};

use crate::ui::theme::iced;
use iced::{
    Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector,
    advanced::{
        Clipboard, Layout, Shell, Widget, layout, mouse, overlay, renderer,
        widget::{
            Operation, Tree,
            operation::{self, Outcome, focusable},
            tree,
        },
    },
    keyboard::{self, key::Named},
};

/// Give enabled buttons the same action for a click, Enter, and Space.
pub(crate) trait KeyboardButton<'a, M> {
    fn keyboard_action(
        self,
        id: impl Into<iced::widget::Id>,
        action: impl Into<Option<M>>,
    ) -> Element<'a, M>;
}

impl<'a, M: Clone + 'a> KeyboardButton<'a, M> for iced::widget::Button<'a, M> {
    fn keyboard_action(
        self,
        id: impl Into<iced::widget::Id>,
        action: impl Into<Option<M>>,
    ) -> Element<'a, M> {
        match action.into() {
            Some(message) => setting(id, self.on_press(message.clone()), message),
            None => self.into(),
        }
    }
}

pub(crate) fn modal_scope<'a, Message: 'a>(content: Element<'a, Message>) -> Element<'a, Message> {
    Element::new(Input {
        navigation: None,
        content,
        scope: Scope::Modal,
    })
}

pub(crate) fn form<'a, Message: 'a>(content: Element<'a, Message>) -> Element<'a, Message> {
    Element::new(Input {
        navigation: None,
        content,
        scope: Scope::Form,
    })
}

/// Use the same options and callback for the pointer and arrow keys.
pub(crate) fn select<'a, M: Clone + 'a, T: ToString + PartialEq + Clone + 'a>(
    id: impl Into<iced::widget::Id>,
    options: Vec<T>,
    selected: Option<T>,
    width: Length,
    change: impl Fn(T) -> M + Clone + 'a,
) -> Element<'a, M> {
    let Some(first) = options.first() else {
        return crate::ui::theme::Select::Standard
            .view(options, selected, change)
            .width(width)
            .into();
    };
    let index = options
        .iter()
        .position(|name| Some(name) == selected.as_ref());
    let (previous, next) = match index {
        Some(i) => (i.checked_sub(1).map(|j| &options[j]), options.get(i + 1)),
        None => (Some(first), Some(first)),
    };
    let previous = previous.cloned();
    let next = next.cloned();
    let field = crate::ui::theme::Select::Standard
        .view(options, selected, change.clone())
        .width(width);
    adjustable(id, field, move |forward| {
        let option = if forward { &next } else { &previous };
        option.clone().map(&change)
    })
}

const FILE_TREE: &str = "workspace-file-tree";

pub(crate) fn focus_after_preview<M: Send + 'static>(editor: String) -> iced::Task<M> {
    let rows = operation::scope(FILE_TREE.into(), focusable::count());
    iced::advanced::widget::operate(rows).then(move |count| {
        if count.focused.is_some() {
            iced::Task::none()
        } else {
            iced::widget::operation::focus(editor.clone())
        }
    })
}

pub(crate) fn tree<'a, Message: 'a>(content: Element<'a, Message>) -> Element<'a, Message> {
    file_list(iced::widget::container(content).id(FILE_TREE).into(), false)
}

pub(crate) fn file_list<'a, Message: 'a>(
    content: Element<'a, Message>,
    popup: bool,
) -> Element<'a, Message> {
    Element::new(Input {
        navigation: None,
        content,
        scope: Scope::Tree { popup },
    })
}

/// Navigate rows within a form without creating another F6 stop.
pub(crate) fn rows<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    Element::new(Input {
        navigation: None,
        content: content.into(),
        scope: Scope::Rows(None),
    })
}

/// Keep focus on a live list's row after inserts and removals. Wrap its scrollable
/// and optional empty-list fallback so any replacement row can also be revealed.
/// If the fallback was removed too, stay on the first enabled control in the list.
pub(crate) fn retain_rows<'a, M: 'a>(
    content: impl Into<Element<'a, M>>,
    fallback: Option<&'static str>,
) -> Element<'a, M> {
    Element::new(Input {
        navigation: None,
        content: content.into(),
        scope: Scope::RetainRows(fallback, None),
    })
}

/// A viewport change has its own focus policy. Only retain rows on the same page.
pub(crate) fn retain_page<'a, M: 'a>(
    content: Element<'a, M>,
    list: u64,
    start: usize,
) -> Element<'a, M> {
    Element::new(Input {
        navigation: None,
        content,
        scope: Scope::RetainRows(None, Some((list, start))),
    })
}

/// Keep the filter and its results within a larger panel's Tab order.
pub(crate) fn filtered_rows<'a, M: 'a>(
    content: Element<'a, M>,
    filter: &'static str,
) -> Element<'a, M> {
    Element::new(Input {
        navigation: None,
        content,
        scope: Scope::Rows(Some(filter)),
    })
}

/// Tab includes secondary actions. Arrows move between results or enter from the filter.
pub(crate) fn filtered_list<'a, M: 'a>(
    content: impl Into<Element<'a, M>>,
    filter: &'static str,
) -> Element<'a, M> {
    Element::new(Input {
        navigation: None,
        content: form(content.into()),
        scope: Scope::Filtered(filter),
    })
}

/// Include a region in F6 traversal without intercepting its own editing keys.
pub(crate) fn panel<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    Element::new(Input {
        navigation: None,
        content: content.into(),
        scope: Scope::Panel,
    })
}

/// Tab moves between the controls of the active toolbar.
pub(crate) fn toolbar<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    panel(form(content.into()))
}

/// Give the top floating toolbar the first Shift+F6 when no panel has focus.
pub(crate) fn floating_toolbar<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    Element::new(Input {
        navigation: None,
        content: form(content.into()),
        scope: Scope::FloatingPanel,
    })
}

/// Enter a form at its main field, retaining visual Tab order inside the form.
pub(crate) fn primary_field<'a, M: 'a>(
    content: impl Into<Element<'a, M>>,
    id: &'static str,
) -> Element<'a, M> {
    Element::new(Input {
        navigation: None,
        content: form(content.into()),
        scope: Scope::Primary(id),
    })
}

/// Use horizontal arrows within one row of a larger focus region.
pub(crate) fn inline_strip<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    Element::new(Input {
        navigation: None,
        content: content.into(),
        scope: Scope::InlineStrip,
    })
}

/// Treat enabled actions as one result for vertical navigation and paging.
pub(crate) fn action_row<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    Element::new(Input {
        navigation: None,
        content: content.into(),
        scope: Scope::ActionRow,
    })
}

/// Traverse a horizontal row of buttons without changing the selected item.
pub(crate) fn strip<'a, M: 'a>(
    content: impl Into<Element<'a, M>>,
    enabled: bool,
) -> Element<'a, M> {
    Element::new(Input {
        navigation: None,
        content: content.into(),
        scope: if enabled {
            Scope::Strip { header: false }
        } else {
            Scope::Inactive
        },
    })
}

/// Header forms participate in reverse F6 while text inputs retain horizontal arrows.
pub(crate) fn header_form<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    Element::new(Input {
        navigation: None,
        content: form(content.into()),
        scope: Scope::HeaderForm,
    })
}

/// Put header controls before the first workspace panel in the reverse F6 cycle.
pub(crate) fn header_strip<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    Element::new(Input {
        navigation: None,
        content: content.into(),
        scope: Scope::Strip { header: true },
    })
}

const WORKSPACE: &str = "workspace-focus";

pub(crate) fn panels<'a, Message: 'a>(
    content: Element<'a, Message>,
    shortcuts: &crate::domain::shortcuts::Shortcuts,
) -> Element<'a, Message> {
    Element::new(Input {
        navigation: None,
        content: iced::widget::container(content).id(WORKSPACE).into(),
        scope: Scope::Panels([shortcuts.claims_f6(false), shortcuts.claims_f6(true)]),
    })
}

pub(crate) fn settings<'a, Message: 'a>(
    content: Element<'a, Message>,
    shortcuts: &crate::domain::shortcuts::Shortcuts,
) -> Element<'a, Message> {
    // Only Close Tab also acts on a secondary window.
    let close = shortcuts.binding(crate::domain::shortcuts::Command::CloseTab);
    Element::new(Input {
        navigation: None,
        content,
        scope: Scope::Settings([close.is_f6(false), close.is_f6(true)]),
    })
}

pub(crate) fn menu<'a, Message: 'a>(content: Element<'a, Message>) -> Element<'a, Message> {
    Element::new(Input {
        navigation: None,
        content,
        scope: Scope::Menu,
    })
}

#[derive(Clone, Copy, PartialEq)]
enum Scope {
    Modal,
    Panel,
    FloatingPanel,
    HeaderForm,
    Primary(&'static str),
    Filtered(&'static str),
    Rows(Option<&'static str>),
    RetainRows(Option<&'static str>, Option<(u64, usize)>),
    InlineStrip,
    ActionRow,
    Strip { header: bool },
    Inactive,
    Panels([bool; 2]),
    Settings([bool; 2]),
    Menu,
    Form,
    Tree { popup: bool },
}

/// Shared keyboard geometry for fixed-height lists with offscreen rows.
#[derive(Clone, Copy)]
pub(crate) struct VirtualRows {
    total: usize,
    height: f32,
    visible: f32,
    maximum: f32,
    offset: f32,
    pub start: usize,
    pub end: usize,
}

impl VirtualRows {
    pub fn new(total: usize, height: f32, viewport: f32, offset: f32) -> Self {
        let visible = viewport.max(height);
        let maximum = (total as f32 * height - visible).max(0.);
        // Anchor the widget range to the saved position. Appending rows changes
        // the scroll limit and must not move existing controls in the widget tree.
        let anchor = if offset >= total as f32 * height {
            maximum
        } else {
            offset
        };
        let start = ((anchor / height) as usize).saturating_sub(8);
        let offset = offset.clamp(0., maximum);
        let end = (start + (visible / height).ceil() as usize + 16).min(total);
        Self {
            total,
            height,
            visible,
            maximum,
            offset,
            start,
            end,
        }
    }

    pub fn first_visible(self) -> usize {
        ((self.offset / self.height).ceil() as usize)
            .max(self.start)
            .min(self.total.saturating_sub(1))
    }

    /// Keep local arrows synchronous. Only rebuild when scrolling or paging.
    pub fn navigate(self, row: usize, key: Named) -> Option<(usize, f32, f32)> {
        let Self {
            total,
            height,
            visible,
            maximum,
            offset,
            start,
            end,
        } = self;
        let current = start + row;
        if current >= total {
            return None;
        }
        let page = (visible / height).floor() as usize;
        let target = match key {
            Named::ArrowUp => current.saturating_sub(1),
            Named::ArrowDown => current + 1,
            Named::PageUp => current.saturating_sub(page),
            Named::PageDown => current + page,
            Named::Home => 0,
            Named::End => total - 1,
            _ => return None,
        }
        .min(total - 1);
        let top = target as f32 * height;
        let desired = match key {
            Named::PageUp => offset - page as f32 * height,
            Named::PageDown => offset + page as f32 * height,
            _ => offset,
        };
        let y = desired
            .clamp(top - (visible - height), top)
            .clamp(0., maximum);
        if y == offset
            && !matches!(key, Named::PageUp | Named::PageDown)
            && (start..end).contains(&target)
        {
            return None;
        }
        Some((target, y, maximum - y))
    }
}

/// Let a virtual list request rows outside the current widget range.
pub(crate) fn virtual_list<'a, M: 'a>(
    content: impl Into<Element<'a, M>>,
    first_visible: iced::widget::Id,
    navigate: impl Fn(usize, Named) -> Option<M> + 'a,
) -> Element<'a, M> {
    Element::new(Input {
        content: content.into(),
        scope: Scope::Tree { popup: false },
        navigation: Some(Navigation {
            first_visible,
            navigate: Box::new(navigate),
        }),
    })
}

struct Navigation<'a, M> {
    first_visible: iced::widget::Id,
    navigate: Box<dyn Fn(usize, Named) -> Option<M> + 'a>,
}

struct Input<'a, Message> {
    content: Element<'a, Message>,
    scope: Scope,
    navigation: Option<Navigation<'a, Message>>,
}

struct RowFocus {
    previous: Option<(iced::widget::Id, usize)>,
    page: Option<(u64, usize)>,
}

impl<Message> Widget<Message, Theme, Renderer> for Input<'_, Message> {
    fn tag(&self) -> tree::Tag {
        if matches!(self.scope, Scope::RetainRows(..)) {
            tree::Tag::of::<RowFocus>()
        } else {
            tree::Tag::stateless()
        }
    }
    fn state(&self) -> tree::State {
        if let Scope::RetainRows(_, page) = self.scope {
            tree::State::new(RowFocus {
                previous: None,
                page,
            })
        } else {
            tree::State::None
        }
    }
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }
    fn diff(&self, tree: &mut Tree) {
        if let Scope::RetainRows(_, page) = self.scope {
            let focus = tree.state.downcast_mut::<RowFocus>();
            focus.previous = if focus.page == page {
                control::focused_row(&tree.children[0])
            } else {
                None
            };
            focus.page = page;
        }
        tree.diff_children(std::slice::from_ref(&self.content));
    }
    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }
    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let node = self
            .content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits);
        if let Scope::RetainRows(fallback, _) = self.scope
            && let Some((id, index)) = tree.state.downcast_mut::<RowFocus>().previous.take()
        {
            let layout = Layout::new(&node);
            let mut rows = TreeRows {
                restore: Some(id),
                fallback,
                ..Default::default()
            };
            self.operate(tree, layout, renderer, &mut rows);
            if rows.focused.is_none()
                && !rows.other_focus
                && let Some(target) = rows
                    .matched
                    .or_else(|| {
                        rows.indices
                            .get(index)
                            .or_else(|| rows.indices.last())
                            .copied()
                    })
                    .or(rows.empty_target)
                    .or_else(|| (fallback.is_some() && rows.fields > 0).then_some(0))
            {
                self.focus_field(tree, layout, renderer, target);
            }
        }
        node
    }
    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        let panel = matches!(
            self.scope,
            Scope::Tree { popup: false }
                | Scope::Filtered(_)
                | Scope::Panel
                | Scope::FloatingPanel
                | Scope::HeaderForm
                | Scope::Primary(_)
                | Scope::Strip { .. }
        );
        if self.scope == Scope::ActionRow {
            operation.custom(None, layout.bounds(), &mut ActionBoundary::Start);
        }
        if panel {
            let preferred = match self.scope {
                Scope::Primary(id) => Some(iced::widget::Id::new(id)),
                _ => self
                    .navigation
                    .as_ref()
                    .map(|nav| nav.first_visible.clone()),
            };
            operation.custom(None, layout.bounds(), &mut PanelBoundary::Start(preferred));
        }
        self.content
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
        if self.scope == Scope::ActionRow {
            operation.custom(None, layout.bounds(), &mut ActionBoundary::End);
        }
        if panel {
            operation.custom(
                None,
                layout.bounds(),
                &mut PanelBoundary::End {
                    header: matches!(
                        self.scope,
                        Scope::Strip { header: true } | Scope::HeaderForm
                    ),
                    floating: self.scope == Scope::FloatingPanel,
                },
            );
        }
    }
    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        if let Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(key),
            modifiers,
            ..
        }) = event
        {
            let target = match (self.scope, key) {
                (Scope::Panels(claimed) | Scope::Settings(claimed), Named::F6)
                    if (modifiers.is_empty() || *modifiers == keyboard::Modifiers::SHIFT)
                        && !claimed[usize::from(modifiers.shift())] =>
                {
                    let mut panels = Panels::default();
                    self.operate(tree, layout, renderer, &mut panels);
                    panels.next(modifiers.shift())
                }
                (
                    Scope::Tree { .. } | Scope::Menu | Scope::Filtered(_) | Scope::Rows(_),
                    Named::ArrowUp
                    | Named::ArrowDown
                    | Named::ArrowLeft
                    | Named::ArrowRight
                    | Named::Home
                    | Named::PageUp
                    | Named::PageDown
                    | Named::End,
                ) if modifiers.is_empty() => {
                    let mut rows = TreeRows {
                        paging: matches!(key, Named::PageUp | Named::PageDown),
                        menu: self.scope == Scope::Menu,
                        filter: match self.scope {
                            Scope::Filtered(id) | Scope::Rows(Some(id)) => {
                                Some(iced::widget::Id::new(id))
                            }
                            _ => None,
                        },
                        ..Default::default()
                    };
                    self.operate(tree, layout, renderer, &mut rows);
                    if let Some(nav) = &self.navigation
                        && let Some((row, _)) = rows.focused
                        && let Some(message) = (nav.navigate)(row, *key)
                    {
                        shell.publish(message);
                        shell.capture_event();
                        return;
                    }
                    let target = if matches!(self.scope, Scope::Menu | Scope::Tree { popup: true })
                        && rows.focused.is_none()
                        && !rows.depths.is_empty()
                        && !rows.other_focus
                    {
                        match key {
                            Named::ArrowDown | Named::Home => Some(0),
                            Named::ArrowUp | Named::End => Some(rows.depths.len() - 1),
                            _ => None,
                        }
                    } else {
                        rows.target(*key)
                    };
                    target.map(|index| rows.indices[index])
                }
                (
                    Scope::Strip { .. } | Scope::InlineStrip | Scope::ActionRow,
                    Named::ArrowLeft | Named::ArrowRight | Named::Home | Named::End,
                ) if modifiers.is_empty() => {
                    let mut count = focusable::count();
                    self.operate(
                        tree,
                        layout,
                        renderer,
                        &mut operation::black_box(&mut count),
                    );
                    match count.finish() {
                        Outcome::Some(count) => count.focused.map(|index| match key {
                            Named::Home => 0,
                            Named::End => count.total - 1,
                            Named::ArrowLeft => (index + count.total - 1) % count.total,
                            _ => (index + 1) % count.total,
                        }),
                        _ => None,
                    }
                }
                (
                    Scope::Form
                    | Scope::Modal
                    | Scope::Settings(_)
                    | Scope::Menu
                    | Scope::Strip { .. },
                    Named::Tab,
                ) if modifiers.is_empty() || *modifiers == keyboard::Modifiers::SHIFT => {
                    let mut count = focusable::count();
                    self.operate(
                        tree,
                        layout,
                        renderer,
                        &mut operation::black_box(&mut count),
                    );
                    match count.finish() {
                        Outcome::Some(count)
                            if count.total > 0
                                && (!matches!(self.scope, Scope::Form | Scope::Strip { .. })
                                    || count.focused.is_some()) =>
                        {
                            Some(if modifiers.shift() {
                                (count.focused.unwrap_or(0) + count.total - 1) % count.total
                            } else {
                                count.focused.map_or(0, |index| (index + 1) % count.total)
                            })
                        }
                        _ => None,
                    }
                }
                _ => None,
            };
            if let Some(target) = target {
                self.focus_field(tree, layout, renderer, target);
                shell.request_redraw();
                shell.capture_event();
                return;
            }
        }
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
        if (self.scope == Scope::Modal && !matches!(event, Event::Window(_)))
            || (self.scope == Scope::Menu
                && matches!(event, Event::Keyboard(keyboard::Event::KeyPressed { .. })))
        {
            shell.capture_event();
        }
    }
    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }
    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
    }
    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

/// A focused shell owns F6. Shift+F6 returns to its preceding toolbar.
pub(crate) struct FocusedShell;

enum PanelBoundary {
    Start(Option<iced::widget::Id>),
    End { header: bool, floating: bool },
}

#[derive(Default)]
struct Panels {
    index: usize,
    start: Option<usize>,
    preferred: Option<iced::widget::Id>,
    targets: Vec<usize>,
    first_panel: usize,
    floating: Option<usize>,
    active: Option<usize>,
    shell: bool,
}

impl Operation for Panels {
    fn traverse(&mut self, visit: &mut dyn FnMut(&mut dyn Operation)) {
        visit(self);
    }

    fn custom(
        &mut self,
        _: Option<&iced::widget::Id>,
        _: Rectangle,
        state: &mut dyn std::any::Any,
    ) {
        if state.is::<FocusedShell>() {
            self.shell = true;
            self.active = Some(self.targets.len());
        }
        match state.downcast_ref::<PanelBoundary>() {
            Some(PanelBoundary::Start(preferred)) => {
                self.start = Some(self.index);
                self.preferred = preferred.clone();
            }
            Some(PanelBoundary::End { header, floating }) => {
                if let Some(start) = self.start.take()
                    && self.index > start
                {
                    if *floating {
                        self.floating = Some(start);
                    }
                    self.targets.push(start);
                    if *header {
                        self.first_panel = self.targets.len();
                    }
                }
            }
            None => {}
        }
    }

    fn focusable(
        &mut self,
        id: Option<&iced::widget::Id>,
        _: Rectangle,
        field: &mut dyn focusable::Focusable,
    ) {
        if self.start.is_some() && id.is_some() && id == self.preferred.as_ref() {
            self.start = Some(self.index);
        }
        if self.start.is_some() && field.is_focused() {
            self.active = Some(self.targets.len());
        }
        self.index += 1;
    }
}

impl Panels {
    fn next(&self, reverse: bool) -> Option<usize> {
        let count = self.targets.len();
        if count == 0 || (self.shell && !reverse) {
            return None;
        }
        if reverse && self.active.is_none() && self.floating.is_some() {
            return self.floating;
        }
        let index = if reverse {
            (self.active.unwrap_or(self.first_panel) + count - 1) % count
        } else {
            self.active
                .map_or(self.first_panel % count, |index| (index + 1) % count)
        };
        Some(self.targets[index])
    }
}

enum ActionBoundary {
    Start,
    End,
}

struct RowInfo {
    menu: bool,
    depth: usize,
    expanded: Option<bool>,
    focused: bool,
}

#[derive(Default)]
struct TreeRows {
    restore: Option<iced::widget::Id>,
    matched: Option<usize>,
    fallback: Option<&'static str>,
    empty_target: Option<usize>,
    action_start: Option<usize>,
    paging: bool,
    entering_height: Option<f32>,
    viewport_height: Option<f32>,
    page_height: Option<f32>,
    positions: Vec<f32>,
    menu: bool,
    fields: usize,
    filter: Option<iced::widget::Id>,
    filter_focused: bool,
    other_focus: bool,
    indices: Vec<usize>,
    depths: Vec<usize>,
    focused: Option<(usize, Option<bool>)>,
}

impl<Message> Input<'_, Message> {
    fn focus_field(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        target: usize,
    ) {
        let mut focus = FocusField {
            target,
            ..Default::default()
        };
        self.operate(tree, layout, renderer, &mut focus);
        if !focus.offsets.is_empty() {
            self.operate(
                tree,
                layout,
                renderer,
                &mut Reveal {
                    next: 0,
                    offsets: focus.offsets,
                },
            );
        }
    }
}

impl Operation for TreeRows {
    fn traverse(&mut self, visit: &mut dyn FnMut(&mut dyn Operation)) {
        let previous = self.viewport_height;
        if let Some(height) = self.entering_height.take() {
            self.viewport_height = Some(height);
        }
        visit(self);
        self.viewport_height = previous;
    }

    fn scrollable(
        &mut self,
        _: Option<&iced::widget::Id>,
        bounds: Rectangle,
        content: Rectangle,
        _: Vector,
        _: &mut dyn operation::Scrollable,
    ) {
        if self.paging && content.height > bounds.height {
            self.entering_height = Some(bounds.height);
        }
    }

    fn custom(
        &mut self,
        id: Option<&iced::widget::Id>,
        bounds: Rectangle,
        state: &mut dyn std::any::Any,
    ) {
        if !self.menu
            && let Some(boundary) = state.downcast_ref::<ActionBoundary>()
        {
            self.action_start = match boundary {
                ActionBoundary::Start => Some(self.fields),
                ActionBoundary::End => None,
            };
        }
        if let Some(row) = state.downcast_ref::<RowInfo>()
            && row.menu == self.menu
        {
            if id.is_some() && id == self.restore.as_ref() {
                self.matched = Some(self.fields);
            }
            self.indices.push(self.fields);
            if self.paging {
                self.positions.push(bounds.y);
            }
            if row.focused {
                self.page_height = self.viewport_height;
                self.focused = Some((self.depths.len(), row.expanded));
            }
            self.depths.push(row.depth);
        }
    }
    fn focusable(
        &mut self,
        id: Option<&iced::widget::Id>,
        bounds: Rectangle,
        field: &mut dyn focusable::Focusable,
    ) {
        if let Some(start) = self.action_start {
            if self.fields == start {
                self.indices.push(start);
                self.depths.push(0);
                if self.paging {
                    self.positions.push(bounds.y);
                }
            }
            if field.is_focused() {
                self.page_height = self.viewport_height;
                self.focused = Some((self.depths.len() - 1, None));
            }
        }
        if let Some(target) = self.fallback
            && id == Some(&iced::widget::Id::new(target))
        {
            self.empty_target = Some(self.fields);
        }
        self.filter_focused |= field.is_focused() && id.is_some() && id == self.filter.as_ref();
        self.other_focus |= field.is_focused() && self.indices.last() != Some(&self.fields);
        self.fields += 1;
    }
}

impl TreeRows {
    fn target(&self, key: Named) -> Option<usize> {
        if self.filter_focused && !self.indices.is_empty() {
            return match key {
                Named::ArrowDown => Some(0),
                Named::ArrowUp => Some(self.indices.len() - 1),
                _ => None,
            };
        }
        let (index, expanded) = self.focused?;
        let depth = self.depths[index];
        match key {
            Named::Home => Some(0),
            Named::End => Some(self.depths.len() - 1),
            Named::PageUp | Named::PageDown if self.paging => {
                let last = self.positions.len() - 1;
                let y = self.positions[index];
                let height = self.page_height.unwrap_or(f32::INFINITY);
                if key == Named::PageDown {
                    Some(
                        (index + 1..=last)
                            .find(|&i| self.positions[i] - y >= height)
                            .unwrap_or(last),
                    )
                } else {
                    Some(
                        (0..index)
                            .rev()
                            .find(|&i| y - self.positions[i] >= height)
                            .unwrap_or(0),
                    )
                }
            }
            Named::ArrowUp => Some(index.saturating_sub(1)),
            Named::ArrowDown => Some((index + 1).min(self.depths.len() - 1)),
            Named::ArrowLeft if expanded != Some(true) => self.depths[..index]
                .iter()
                .rposition(|parent| *parent < depth),
            Named::ArrowRight if expanded == Some(true) => self
                .depths
                .get(index + 1)
                .filter(|child| **child > depth)
                .map(|_| index + 1),
            // Let the focused folder handle expansion and collapse.
            _ => None,
        }
    }
}

/// Resolve the target after the overlay closes, when rows may have changed or disappeared.
pub(crate) fn restore<M: Send + 'static>(
    origin: Option<iced::widget::Id>,
    fallback: Option<iced::widget::Id>,
) -> iced::Task<M> {
    Restore {
        choices: [origin, fallback],
        ..Default::default()
    }
    .run()
}

/// A background result may replace a focused widget. Respect any later focus change.
pub(crate) fn focus_if_idle<M: Send + 'static>(id: impl Into<iced::widget::Id>) -> iced::Task<M> {
    Restore {
        choices: [Some(id.into()), None],
        idle_only: true,
        ..Default::default()
    }
    .run()
}

#[derive(Default)]
struct Restore {
    idle_only: bool,
    occupied: bool,
    choices: [Option<iced::widget::Id>; 2],
    found: [Option<usize>; 2],
    panels: Panels,
}

impl Restore {
    fn run<M: Send + 'static>(self) -> iced::Task<M> {
        iced::advanced::widget::operate(operation::scope(WORKSPACE.into(), self)).discard()
    }
}

impl Operation for Restore {
    fn traverse(&mut self, visit: &mut dyn FnMut(&mut dyn Operation)) {
        visit(self);
    }

    fn custom(
        &mut self,
        id: Option<&iced::widget::Id>,
        bounds: Rectangle,
        state: &mut dyn std::any::Any,
    ) {
        self.panels.custom(id, bounds, state);
    }

    fn focusable(
        &mut self,
        id: Option<&iced::widget::Id>,
        bounds: Rectangle,
        field: &mut dyn focusable::Focusable,
    ) {
        if self.idle_only && field.is_focused() && id != self.choices[0].as_ref() {
            self.occupied = true;
        }
        for (choice, found) in self.choices.iter().zip(&mut self.found) {
            if id.is_some() && id == choice.as_ref() && found.is_none() {
                *found = Some(self.panels.index);
            }
        }
        self.panels.focusable(id, bounds, field);
    }

    fn finish(&self) -> Outcome<()> {
        if self.idle_only && (self.occupied || self.panels.shell || self.found[0].is_none()) {
            return Outcome::None;
        }
        let Some(target) = self
            .found
            .into_iter()
            .flatten()
            .next()
            .or_else(|| self.panels.targets.get(self.panels.first_panel).copied())
            .or_else(|| self.panels.targets.first().copied())
            .or_else(|| (self.panels.index > 0).then_some(0))
        else {
            return Outcome::None;
        };
        Outcome::Chain(Box::new(FocusField {
            target,
            ..Default::default()
        }))
    }
}

/// Reveal a field inside a dialog without clearing focus behind it.
pub(crate) fn focus_in<M: Send + 'static>(
    scope: &'static str,
    target: &'static str,
) -> iced::Task<M> {
    let focus = FocusField {
        id: Some(target.into()),
        ..Default::default()
    };
    iced::advanced::widget::operate(operation::scope(scope.into(), focus)).discard()
}

/// Restore keyboard focus to a replacement control and reveal it inside its scrollers.
pub(crate) fn focus_and_reveal<M: Send + 'static>(
    id: impl Into<iced::widget::Id>,
) -> iced::Task<M> {
    iced::advanced::widget::operate(FocusField {
        id: Some(id.into()),
        ..Default::default()
    })
    .discard()
}

#[derive(Default)]
struct FocusField {
    action_bounds: Option<Rectangle>,
    id: Option<iced::widget::Id>,
    index: usize,
    target: usize,
    next_scroll: usize,
    entering: Option<ScrollArea>,
    ancestors: Vec<ScrollArea>,
    offsets: Vec<(usize, Vector)>,
}

struct ScrollArea {
    index: usize,
    bounds: Rectangle,
    offset: Vector,
    maximum: Vector,
}

impl Operation for FocusField {
    fn custom(
        &mut self,
        _: Option<&iced::widget::Id>,
        bounds: Rectangle,
        state: &mut dyn std::any::Any,
    ) {
        if let Some(boundary) = state.downcast_ref::<ActionBoundary>() {
            self.action_bounds = match boundary {
                ActionBoundary::Start => Some(bounds),
                ActionBoundary::End => None,
            };
        }
    }

    fn finish(&self) -> Outcome<()> {
        if self.offsets.is_empty() {
            Outcome::None
        } else {
            Outcome::Chain(Box::new(Reveal {
                next: 0,
                offsets: self.offsets.clone(),
            }))
        }
    }

    fn traverse(&mut self, visit: &mut dyn FnMut(&mut dyn Operation)) {
        if let Some(scroll) = self.entering.take() {
            self.ancestors.push(scroll);
            visit(self);
            self.ancestors.pop();
        } else {
            visit(self);
        }
    }

    fn scrollable(
        &mut self,
        _: Option<&iced::widget::Id>,
        bounds: Rectangle,
        content: Rectangle,
        offset: Vector,
        _: &mut dyn operation::Scrollable,
    ) {
        self.entering = Some(ScrollArea {
            index: self.next_scroll,
            bounds,
            offset,
            maximum: Vector::new(
                (content.width - bounds.width).max(0.),
                (content.height - bounds.height).max(0.),
            ),
        });
        self.next_scroll += 1;
    }

    fn focusable(
        &mut self,
        id: Option<&iced::widget::Id>,
        mut bounds: Rectangle,
        field: &mut dyn focusable::Focusable,
    ) {
        if self
            .id
            .as_ref()
            .map_or(self.index == self.target, |target| Some(target) == id)
        {
            field.focus();
            // Keep the row label visible together with the focused action.
            if let Some(row) = self.action_bounds
                && self
                    .ancestors
                    .iter()
                    .all(|scroll| row.height <= scroll.bounds.height)
            {
                bounds.y = row.y;
                bounds.height = row.height;
            }
            for scroll in self.ancestors.iter().rev() {
                let left = bounds.x - scroll.bounds.x;
                let top = bounds.y - scroll.bounds.y;
                let right = left - (scroll.bounds.width - bounds.width).max(0.);
                let bottom = top - (scroll.bounds.height - bounds.height).max(0.);
                let offset = Vector::new(
                    scroll
                        .offset
                        .x
                        .clamp(right, left)
                        .clamp(0., scroll.maximum.x),
                    scroll
                        .offset
                        .y
                        .clamp(bottom, top)
                        .clamp(0., scroll.maximum.y),
                );
                if offset != scroll.offset {
                    self.offsets.push((scroll.index, offset));
                }
                bounds.x -= offset.x;
                bounds.y -= offset.y;
            }
        } else {
            field.unfocus();
        }
        self.index += 1;
    }
}

struct Reveal {
    next: usize,
    offsets: Vec<(usize, Vector)>,
}

impl Operation for Reveal {
    fn traverse(&mut self, visit: &mut dyn FnMut(&mut dyn Operation)) {
        visit(self);
    }

    fn scrollable(
        &mut self,
        _: Option<&iced::widget::Id>,
        _: Rectangle,
        _: Rectangle,
        _: Vector,
        state: &mut dyn operation::Scrollable,
    ) {
        if let Some((_, offset)) = self.offsets.iter().find(|(index, _)| *index == self.next) {
            state.scroll_to(operation::scrollable::AbsoluteOffset {
                x: Some(offset.x),
                y: Some(offset.y),
            });
        }
        self.next += 1;
    }
}

#[cfg(test)]
mod tests;

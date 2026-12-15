//! Anchor quick documentation to the visible symbol and preserve the editor's keyboard focus.

use super::TEXT_PADDING;
use crate::{
    app::{
        App, Message,
        editor::documentation::{Body, CardAction, Event, web_link},
    },
    domain::{editor::colors::Rgba, language::Position},
    ui::{
        code::snippets::Snippets,
        context_menu, ellipsis,
        theme::{self, iced},
    },
};
use iced::{
    Color, Element, Length, Padding, Point, Theme,
    widget::{
        column, container, markdown, opaque, responsive, rich_text, row, rule, scrollable, stack,
        text,
    },
};
use markdown::Viewer as _;
use std::{cell::RefCell, rc::Rc};

struct Documentation<'a> {
    language: &'a str,
    snippets: &'a Snippets,
    theme: Theme,
    actions: Option<Rc<RefCell<Vec<CardAction>>>>,
}

impl Documentation<'_> {
    fn record_links(&self, value: &markdown::Text, settings: markdown::Settings) {
        let Some(actions) = &self.actions else { return };
        let mut actions = actions.borrow_mut();
        for span in value.spans(settings.style).iter() {
            if let Some(link) = &span.link
                && web_link(link)
                && !actions
                    .iter()
                    .any(|action| matches!(action, CardAction::Link(url) if url == link))
            {
                actions.push(CardAction::Link(link.clone()));
            }
        }
    }
}

impl<'a> markdown::Viewer<'a, Message, Theme> for Documentation<'a> {
    fn on_link_click(url: String) -> Message {
        Event::Link(url).message()
    }

    fn heading(
        &self,
        settings: markdown::Settings,
        level: &'a markdown::HeadingLevel,
        value: &'a markdown::Text,
        index: usize,
    ) -> Element<'a, Message> {
        self.record_links(value, settings);
        markdown::heading(settings, level, value, index, Self::on_link_click)
    }

    fn paragraph(
        &self,
        settings: markdown::Settings,
        value: &markdown::Text,
    ) -> Element<'a, Message> {
        self.record_links(value, settings);
        markdown::paragraph(settings, value, Self::on_link_click)
    }

    fn code_block(
        &self,
        settings: markdown::Settings,
        language: Option<&'a str>,
        source: &'a str,
        _: &'a [markdown::Text],
    ) -> Element<'a, Message> {
        let source = source
            .strip_suffix("\r\n")
            .or_else(|| source.strip_suffix('\n'))
            .unwrap_or(source);
        let language = language
            .and_then(|tag| tag.split_ascii_whitespace().next())
            .unwrap_or(self.language);
        let colored = self.snippets.spans(language, source, &self.theme);
        container(
            rich_text(colored)
                .font(settings.style.code_block_font)
                .size(settings.code_size)
                .line_height(1.45)
                .wrapping(text::Wrapping::WordOrGlyph),
        )
        .width(Length::Fill)
        .padding([8, 10])
        .style(|theme: &Theme| container::Style {
            border: iced::Border::default().rounded(theme.control_radius()),
            ..crate::ui::theme::code_surface(theme)
        })
        .into()
    }
}

pub(super) fn overlay<'a>(app: &'a App, base: Element<'a, Message>) -> Element<'a, Message> {
    let actions = app
        .editor
        .documentation
        .as_ref()
        .filter(|request| request.accepts_actions() && app.editor.suggestions.is_none())
        .map(|_| Rc::new(RefCell::new(Vec::new())));
    let diag = diagnostic(app);
    let fixes = diag.and_then(|d| app.problem_fixes_message(d));
    let layers = layers(app, base, actions.clone(), diag, fixes.clone());
    // Keep the wrapper in place when a card closes, preserving the editor's focus.
    context_menu::on_focused_key(layers, move |event| {
        use iced::keyboard::{Event as KeyEvent, Key, Modifiers, key::Named};
        let KeyEvent::KeyPressed {
            key: Key::Named(key),
            modifiers,
            repeat,
            ..
        } = event
        else {
            return None;
        };
        let choices = actions.as_ref()?.borrow();
        let current = app
            .editor
            .documentation
            .as_ref()?
            .selected
            .as_ref()
            .and_then(|selected| choices.iter().position(|item| item == selected));
        match key {
            Named::Tab
                if !choices.is_empty()
                    && (modifiers.is_empty() || *modifiers == Modifiers::SHIFT) =>
            {
                let n = choices.len();
                let next = if modifiers.shift() {
                    (current.unwrap_or(0) + n - 1) % n
                } else {
                    current.map_or(0, |i| (i + 1) % n)
                };
                Some(Event::Select(choices[next].clone()).message())
            }
            // Consume held Enter without opening more windows or inserting a newline.
            Named::Enter if modifiers.is_empty() && *repeat => {
                Some(Event::Select(choices[current?].clone()).message())
            }
            Named::Enter if modifiers.is_empty() => match &choices[current?] {
                CardAction::Link(link) => Some(Event::Link(link.clone()).message()),
                CardAction::Fixes => fixes.clone(),
            },
            _ => None,
        }
    })
}

fn diagnostic(app: &App) -> Option<&crate::domain::language::Diagnostic> {
    let request = app.editor.documentation.as_ref()?;
    request.card.as_ref()?;
    let editor = app.editor_buffer();
    app.editor
        .diagnostics
        .as_ref()
        .filter(|report| {
            report.tab == app.preview().id
                && editor.is_some_and(|buffer| {
                    std::sync::Arc::ptr_eq(&report.text, &buffer.document.text)
                })
        })
        .and_then(|report| {
            let line = editor?.content.line(request.symbol.line)?;
            let pos = Position {
                line: request.symbol.line as u32,
                character: line
                    .text
                    .get(..request.symbol.bytes.start)?
                    .encode_utf16()
                    .count() as u32,
            };
            let point = (pos.line, pos.character);
            report.diagnostics.iter().find(|d| {
                (d.range.start.line, d.range.start.character) <= point
                    && point < (d.range.end.line, d.range.end.character)
            })
        })
}

fn layers<'a>(
    app: &'a App,
    base: Element<'a, Message>,
    actions: Option<Rc<RefCell<Vec<CardAction>>>>,
    diag: Option<&'a crate::domain::language::Diagnostic>,
    fixes: Option<Message>,
) -> Element<'a, Message> {
    if app.editor.suggestions.is_some() {
        return stack![base].into();
    }
    let Some(request) = &app.editor.documentation else {
        return stack![base].into();
    };
    let Some(card) = &request.card else {
        return stack![base].into();
    };
    let editor = app.editor_buffer();
    let anchor = if let Some(buffer) = editor {
        buffer.content.with_editor(|editor| {
            let b = editor.buffer();
            for run in b.layout_runs().filter(|r| r.line_i == request.symbol.line) {
                if run.glyphs.is_empty() && request.symbol.bytes.is_empty() {
                    return Some((
                        Point::new(TEXT_PADDING, TEXT_PADDING + run.line_top + run.line_height),
                        run.line_height,
                    ));
                }
                if let Some(glyph) = run.glyphs.iter().find(|g| {
                    g.start < request.symbol.bytes.end && g.end > request.symbol.bytes.start
                }) {
                    return Some((
                        Point::new(
                            TEXT_PADDING + glyph.x - b.scroll().horizontal,
                            TEXT_PADDING + run.line_top + run.line_height,
                        ),
                        run.line_height,
                    ));
                }
            }
            None
        })
    } else {
        super::definition::source_anchor(
            app,
            iced::widget::text_editor::Position {
                line: request.symbol.line,
                column: request.symbol.bytes.start,
            },
        )
        .map(|(point, height)| (point + iced::Vector::new(0., height), height))
    };
    let Some((mut origin, line_height)) = anchor else {
        return stack![base].into();
    };
    origin.x = super::inlays::anchor_x(app, request.symbol.line, origin.x);
    let popup = responsive(move |available| {
        let width = available.width.min(540.);
        let left = origin.x.clamp(0., (available.width - width).max(0.));
        let above = (origin.y - line_height).clamp(0., available.height);
        let below = (available.height - origin.y).clamp(0., available.height);
        let opens_above = below < 300. && above > below;
        let height = (if opens_above { above } else { below }).min(300.);
        let top = if opens_above {
            above - height
        } else {
            origin.y.max(0.)
        };
        // Responsive layout may run repeatedly. Use the current render order each time.
        if let Some(actions) = &actions {
            actions.borrow_mut().clear();
            if fixes.is_some() {
                actions.borrow_mut().push(CardAction::Fixes);
            }
        }
        let viewer = Documentation {
            actions: actions.clone(),
            language: &request.language,
            snippets: &card.snippets,
            theme: app.theme(),
        };
        let code_font = theme::selected_code_font(app.workspace.preferences.code_font);
        let mut heading = row![].spacing(8).align_y(iced::Alignment::Center);
        if let Some(color) = card.color.as_deref().and_then(Rgba::hex) {
            let [r, g, b, a] = color.0;
            heading = heading.push(container(iced::widget::space()).width(14).height(14).style(
                move |theme| {
                    container::Style::default()
                        .border(
                            iced::Border::default()
                                .rounded(3)
                                .width(1)
                                .color(crate::ui::theme::LINE.resolve(theme)),
                        )
                        .background(Color::from_rgba8(r, g, b, f32::from(a) / 255.))
                },
            ));
        }
        heading = heading.push(
            rich_text(
                card.snippets
                    .spans(&request.language, &card.title, &viewer.theme),
            )
            .font(iced::Font {
                weight: iced::font::Weight::Semibold,
                ..code_font
            })
            .wrapping(text::Wrapping::WordOrGlyph)
            .size(15),
        );
        let mut body = column![].spacing(9);
        if let Some(d) = diag {
            if let Some(origin) = d.origin() {
                body = body.push(
                    text(origin)
                        .font(code_font)
                        .size(12)
                        .style(theme::MUTED.text()),
                );
            }
            body = body.push(text(&d.message).size(13).style(theme::MUTED.text()));
            if let Some(fixes) = fixes.clone() {
                body = body.push(
                    theme::text_button(app.i18n.text(crate::i18n::Key::ProblemFixes))
                        .on_press(fixes),
                );
            }
        }
        if let Some(key) = card.note {
            body = body.push(text(app.i18n.text(key)).size(14));
        }
        let mut style = markdown::Style::from(viewer.theme.native());
        style.font = viewer.theme.interface_font();
        style.link_color = theme::BLUE.resolve(&viewer.theme);
        style.inline_code_font = code_font;
        style.code_block_font = code_font;
        style.inline_code_highlight.background =
            theme::MARKDOWN_INLINE_CODE.resolve(&viewer.theme).into();
        style.inline_code_color = theme::TEXT.resolve(&viewer.theme);
        style.inline_code_padding = [0, 3].into();
        let mut settings = markdown::Settings::with_text_size(14, style);
        settings.code_size = f32::from(app.workspace.preferences.code_size).into();
        settings.spacing = 8.into();
        settings.h1_size = 19.into();
        settings.h2_size = 17.into();
        settings.h3_size = 15.into();
        for block in &card.blocks {
            body = match block {
                Body::Plain(s) => body.push(text(s).size(14)),
                Body::Code { language, source } => {
                    body.push(viewer.code_block(settings, Some(language), source, &[]))
                }
                Body::Markdown(items) => {
                    // The CSS server includes a decorative SVG beside its textual Baseline status.
                    let visible = items.iter().filter(|item| !matches!(item,
                        markdown::Item::Image { url, alt, .. }
                            if url.starts_with("data:image/svg+xml")
                            && alt.spans(style).iter().any(|span| span.text.as_ref() == "Baseline icon")
                    ));
                    body.push(markdown::view_with(visible, settings, &viewer))
                }
            };
        }
        let mut sections = column![container(heading).padding([10, 14])];
        if !card.blocks.is_empty() || diag.is_some() || card.note.is_some() {
            sections = sections
                .push(rule::horizontal(1).style(|theme| rule::Style {
                    color: theme::LINE.resolve(theme),
                    ..rule::default(theme.native())
                }))
                .push(container(body).padding([10, 14]).width(Length::Fill));
        }
        // Keep the scrollable in the same child slot when the selection first appears.
        let mut selection = column![].width(Length::Fill);
        if let Some(selected) = &request.selected
            && actions
                .as_ref()
                .is_some_and(|items| items.borrow().contains(selected))
        {
            let label = match selected {
                CardAction::Link(url) => url.clone(),
                CardAction::Fixes => app.i18n.text(crate::i18n::Key::ProblemFixes),
            };
            selection = selection.push(
                container(ellipsis::text(label, 13.))
                    .id("documentation-selection")
                    .style(theme::branch_attention(true))
                    .padding([6, 12])
                    .width(Length::Fill),
            );
        }
        let surface = opaque(
            container(
                column![selection].push(
                    scrollable(sections)
                        .style(theme::scroll)
                        .id("documentation-scroll")
                        .width(Length::Fill)
                        .height(Length::Shrink),
                ),
            )
            .id("editor-documentation")
            .max_height(height)
            .width(width)
            .style(theme::context_submenu),
        );
        let surface = if opens_above {
            // A short card must also touch its anchor when it opens above the current line.
            container(surface)
                .height(height)
                .align_y(iced::alignment::Vertical::Bottom)
        } else {
            container(surface)
        };
        let content = container(surface).padding(Padding {
            top,
            right: 0.,
            bottom: 0.,
            left,
        });
        content.into()
    });
    stack![base, popup].into()
}

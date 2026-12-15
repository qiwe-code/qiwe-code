//! Present locations and search feedback beside the source position.

use super::TEXT_PADDING;
use crate::{
    app::{App, Message, editor::Event},
    i18n::{FluentArgs, Key},
    ui::{
        context_menu, ellipsis, icons,
        theme::{self, iced},
    },
};
use iced::{
    Element, Length, Padding, Point,
    widget::{
        button, column, container, responsive, rich_text, row, rule, scrollable, space, stack,
        text, text_editor,
    },
};

const ROW_HEIGHT: f32 = 44.;
const STATUS_HEIGHT: f32 = 26.;
const STATUS_GAP: f32 = 5.;

pub(super) fn overlay<'a>(app: &'a App, base: Element<'a, Message>) -> Element<'a, Message> {
    let dismiss = Message::Editor(Event::DismissDefinitions);
    if app.editor.definitions.is_empty() {
        let pending = app.editor.location_search.as_ref();
        let notice = app.editor.location_notice.as_ref();
        // Keep the editor state and focus when transient feedback appears.
        let mut layers = stack![base];
        let status = pending
            .map(|search| (search.anchor, Key::EditorSearchingLocations))
            .or_else(|| notice.map(|notice| (notice.anchor, notice.key)));
        if let Some((position, key)) = status
            && let Some((anchor, line_height)) = source_anchor(app, position)
        {
            layers = layers.push(inline_status(
                app,
                anchor,
                line_height,
                key,
                pending.is_some(),
            ));
        }
        return context_menu::on_key(layers, move |event| {
            ((pending.is_some() || notice.is_some())
                && matches!(
                    event,
                    iced::keyboard::Event::KeyPressed {
                        key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
                        ..
                    }
                ))
            .then(|| dismiss.clone())
        });
    }

    let anchor = app
        .editor
        .definition_anchor
        .and_then(|position| source_anchor(app, position))
        .map_or(Point::new(24., 48.), |(point, line_height)| {
            point + iced::Vector::new(0., line_height + STATUS_GAP)
        });
    let overlay = context_menu::slot(
        base,
        Some(|empty| {
            context_menu::overlay(
                empty,
                anchor,
                iced::Size::new(560., 320.),
                move || locations(app),
                dismiss,
            )
        }),
    );
    context_menu::on_key(overlay, move |event| {
        use iced::keyboard::{Event as KeyEvent, Key, key::Named};
        let KeyEvent::KeyPressed {
            key: Key::Named(key),
            modifiers,
            ..
        } = event
        else {
            return None;
        };
        if !modifiers.is_empty() {
            return None;
        }
        Some(Message::Editor(match key {
            Named::ArrowDown => Event::StepDefinition(true),
            Named::ArrowUp => Event::StepDefinition(false),
            Named::Enter => Event::OpenDefinition(app.editor.definition_selected),
            Named::Escape => Event::DismissDefinitions,
            _ => Event::SelectDefinition(super::popup_index(
                *key,
                app.editor.definition_selected,
                app.editor.definitions.len(),
                6,
                true,
            )?),
        }))
    })
}

pub(super) fn source_anchor(app: &App, position: text_editor::Position) -> Option<(Point, f32)> {
    if let Some(editor) = app.editor_buffer() {
        let (mut point, height) = editor.content.with_editor(|editor| {
            let buffer = editor.buffer();
            let run = buffer
                .layout_runs()
                .find(|run| run.line_i == position.line)?;
            let x = run
                .glyphs
                .iter()
                .find(|glyph| (glyph.start..glyph.end).contains(&position.column))
                .map(|glyph| {
                    if glyph.level.is_rtl() {
                        glyph.x + glyph.w
                    } else {
                        glyph.x
                    }
                })
                .or_else(|| {
                    run.glyphs.last().map(|glyph| {
                        if glyph.level.is_rtl() {
                            glyph.x
                        } else {
                            glyph.x + glyph.w
                        }
                    })
                })
                .unwrap_or(0.);
            Some((
                Point::new(
                    TEXT_PADDING + x - buffer.scroll().horizontal,
                    TEXT_PADDING + run.line_top,
                ),
                run.line_height,
            ))
        })?;
        point.x = super::inlays::anchor_x(app, position.line, point.x);
        Some((point, height))
    } else {
        let preview = app.preview();
        let document = preview.document.as_ref()?;
        let line = position.line.checked_add(1)?;
        let height = f32::from(app.workspace.preferences.code_size)
            * f32::from(app.workspace.preferences.code_line_height)
            / 100.;
        let (row, scroll, heading) = if preview.commit_comparison()
            && let Some(comparison) = &document.comparison
        {
            use crate::ui::code::folding::{Row, SideRow};
            let (side, _) = preview.selection.comparison_caret(document)?;
            if app.workspace.preferences.diff_view == crate::domain::workspace::DiffView::SideBySide
            {
                let pair = comparison.rows.iter().position(|pair| {
                    pair.cells[side.index()]
                        .as_ref()
                        .is_some_and(|cell| cell.number == line)
                })?;
                let row = (0..preview.folding.side_len(comparison))
                    .find(|row| matches!(preview.folding.side_row(*row), SideRow::Line(index) if index == pair))?;
                (row, preview.side_offset(side).1, 26.)
            } else {
                let index = comparison.cell(side, line)?.index;
                let row = (0..preview.folding.len(document))
                    .find(|row| preview.folding.row(*row) == Row::Line(index))?;
                (row, preview.scroll_y, 0.)
            }
        } else {
            let row = if document.page.is_some() {
                document.paged_line_index(line)?
            } else {
                document
                    .line_info
                    .iter()
                    .position(|info| info.number == line)?
            };
            (row, preview.scroll_y, 0.)
        };
        Some((
            Point::new(
                TEXT_PADDING,
                (row as f32 * height - scroll + heading).max(0.),
            ),
            height,
        ))
    }
}

fn inline_status(
    app: &App,
    anchor: Point,
    line_height: f32,
    key: Key,
    pending: bool,
) -> Element<'_, Message> {
    responsive(move |available| {
        let width = available.width.min(if pending { 280. } else { 200. });
        let top = if anchor.y >= STATUS_HEIGHT + STATUS_GAP {
            anchor.y - STATUS_HEIGHT - STATUS_GAP
        } else {
            anchor.y + line_height + STATUS_GAP
        };
        if top < 0. || top + STATUS_HEIGHT > available.height {
            return space().into();
        }

        let mut status = row![
            icons::sized_icon(icons::Icon::Search, theme::MUTED, 13.),
            text(app.i18n.text(key)).size(12).style(theme::TEXT.text()),
        ]
        .align_y(iced::Alignment::Center)
        .spacing(6);
        if pending {
            status = status.push(crate::ui::tooltip::view(
                button(icons::sized_icon(icons::Icon::Close, theme::MUTED, 12.))
                    .padding(2)
                    .style(theme::action(false))
                    .on_press(Message::Editor(Event::DismissDefinitions)),
                text(app.i18n.text(Key::Cancel)).size(12),
                crate::ui::tooltip::Position::Bottom,
            ));
        }
        container(
            container(status)
                .id("editor-location-status")
                .height(STATUS_HEIGHT)
                .align_y(iced::alignment::Vertical::Center)
                .max_width(width)
                .padding([0, 8])
                .style(theme::tooltip),
        )
        .padding(Padding {
            top,
            left: anchor.x.clamp(0., (available.width - width).max(0.)),
            ..Padding::ZERO
        })
        .into()
    })
    .into()
}

fn locations(app: &App) -> Element<'_, Message> {
    let font = theme::selected_code_font(app.workspace.preferences.code_font);
    let palette = app.theme();
    let match_background = theme::CODE_SELECTION.resolve(&palette);
    let count = app.editor.definitions.len();
    let (title, total) = if let Some(symbol) = &app.editor.usage_symbol {
        let mut args = FluentArgs::new();
        args.set("count", count);
        (
            symbol.clone(),
            app.i18n.format(Key::EditorUsageLocations, &args),
        )
    } else {
        (app.i18n.text(Key::EditorLocations), count.to_string())
    };
    let header = container(
        row![
            icons::sized_icon(icons::Icon::Locate, theme::BLUE, 16.),
            ellipsis::text_with_font(title, 14., theme::semibold()),
            text(total).size(12).style(theme::MUTED.text()),
        ]
        .spacing(8)
        .align_y(iced::Alignment::Center),
    )
    .padding([8, 10])
    .width(Length::Fill);

    let rows = app
        .editor
        .definitions
        .iter()
        .enumerate()
        .map(|(index, definition)| {
            let path = app
                .workspace
                .directory()
                .and_then(|root| definition.path.strip_prefix(root).ok())
                .unwrap_or(&definition.path);
            let position = definition.range.start;
            let place = row![
                icons::sized_icon(icons::Icon::Code, theme::MUTED, 13.),
                ellipsis::text(path.display().to_string(), 12.),
                text(format!("{}:{}", position.line + 1, position.character + 1))
                    .font(font)
                    .size(11)
                    .style(theme::MUTED.text()),
            ]
            .align_y(iced::Alignment::Center)
            .spacing(8);
            let preview: Element<'_, Message> = if let Some(excerpt) = &definition.excerpt {
                let mut spans = crate::ui::code::emphasized_spans(
                    &excerpt.colors,
                    std::slice::from_ref(&excerpt.highlight),
                    match_background,
                    &palette,
                );
                for span in spans.iter_mut().filter(|span| span.highlight.is_some()) {
                    span.font = Some(iced::Font {
                        weight: iced::font::Weight::Bold,
                        ..font
                    });
                }
                container(
                    rich_text(spans)
                        .font(font)
                        .size(13)
                        .wrapping(text::Wrapping::None),
                )
                .padding(iced::padding::left(21))
                .clip(true)
                .into()
            } else if let Some(context) = &definition.context {
                container(ellipsis::text_with_font(context.as_str(), 12., font))
                    .padding(iced::padding::left(21))
                    .style(|theme| container::Style::default().color(theme::MUTED.resolve(theme)))
                    .into()
            } else {
                space().height(14).into()
            };
            container(
                button(column![place, preview].spacing(3))
                    .padding([5, 9])
                    .width(Length::Fill)
                    .height(ROW_HEIGHT)
                    .clip(true)
                    .style(theme::search_result(
                        index == app.editor.definition_selected,
                    ))
                    .on_press(Message::Editor(Event::OpenDefinition(index))),
            )
            .id(format!("definition-location-{index}"))
            .into()
        });
    column![
        header,
        rule::horizontal(1).style(|theme| rule::Style {
            color: theme::LINE.resolve(theme),
            ..rule::default(theme.native())
        }),
        container(
            scrollable(column(rows).spacing(2))
                .id("definition-locations")
                .style(theme::scroll)
                .height(Length::Shrink),
        )
        .max_height(275)
        .padding([3, 4]),
    ]
    .into()
}

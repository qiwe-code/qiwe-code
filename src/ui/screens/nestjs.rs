//! Offer Nest CLI generation from the project's New menu.

use crate::ui::theme::iced;
use crate::{
    app::{
        App, Message,
        files::nestjs::{Draft, Event, message},
    },
    domain::nestjs::Schematic,
    i18n::{FluentArgs, Key},
    ui::{modal, theme},
};
use iced::{
    Element, Length,
    widget::{column, row, text},
};
use std::fmt;

#[derive(Clone, PartialEq, Eq)]
struct Choice<T> {
    value: T,
    text: String,
}

impl<T> fmt::Display for Choice<T> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.text)
    }
}

pub(super) fn dialog<'a>(
    app: &App,
    draft: &Draft,
    base: Element<'a, Message>,
) -> Element<'a, Message> {
    let label = |key| app.i18n.text(key);
    let options = |value| {
        let key = match value {
            None => Key::NestDefault,
            Some(true) => Key::NestYes,
            Some(false) => Key::NestNo,
        };
        Choice {
            value,
            text: label(key),
        }
    };
    let schematic = |value: Schematic| {
        let mut args = FluentArgs::new();
        args.set(
            "kind",
            if value == Schematic::SubApp {
                "sub-app"
            } else {
                value.argument()
            },
        );
        Choice {
            value,
            text: app.i18n.format(Key::NestSchematic, &args),
        }
    };
    let project = |value: Option<String>| Choice {
        text: value.clone().unwrap_or_else(|| label(Key::NestDefault)),
        value,
    };
    let destination = draft
        .workspace
        .destination(draft.schematic, draft.project.as_deref());
    let folder = destination
        .strip_prefix(&draft.workspace.root)
        .unwrap_or(&destination);
    let folder = if folder.as_os_str().is_empty() {
        ".".to_string()
    } else {
        folder.to_string_lossy().into_owned()
    };
    let mut content = modal::content(label(Key::NestGenerate))
        .push(text(label(Key::NestKind)).size(13))
        .push(
            theme::Select::Compact
                .view(
                    Schematic::ALL.map(schematic).to_vec(),
                    Some(schematic(draft.schematic)),
                    |choice| message(Event::Schematic(choice.value)),
                )
                .width(Length::Fill),
        );
    let projects: Vec<_> = std::iter::once(None)
        .chain(draft.workspace.projects().map(|name| Some(name.to_owned())))
        .map(project)
        .collect();
    if projects.len() > 1 && !draft.schematic.starts_at_root() {
        content = content
            .push(text(label(Key::LanguageServerProject)).size(13))
            .push(
                theme::Select::Compact
                    .view(projects, Some(project(draft.project.clone())), |choice| {
                        message(Event::Project(choice.value))
                    })
                    .width(Length::Fill),
            );
    }
    content = content
        .push(text(folder).size(13))
        .push(
            theme::text_field(&label(Key::FileName), &draft.name)
                .id("nestjs-generator-name")
                .on_input_maybe((!draft.pending).then_some(|name| message(Event::Name(name))))
                .on_submit_maybe((!draft.pending).then_some(message(Event::Run))),
        )
        .push(
            row![
                column![
                    text(label(Key::NestFlat)).size(13),
                    theme::Select::Compact.view(
                        [None, Some(true), Some(false)].map(options).to_vec(),
                        Some(options(draft.options.flat)),
                        |choice| message(Event::Flat(choice.value)),
                    ),
                ]
                .spacing(5)
                .width(Length::Fill),
                column![
                    text(label(Key::NestSpec)).size(13),
                    theme::Select::Compact.view(
                        [None, Some(true), Some(false)].map(options).to_vec(),
                        Some(options(draft.options.spec)),
                        |choice| message(Event::Spec(choice.value)),
                    ),
                ]
                .spacing(5)
                .width(Length::Fill),
            ]
            .spacing(12),
        )
        .push(
            theme::checkbox(draft.options.skip_import)
                .label(label(Key::NestSkipImport))
                .on_toggle(|enabled| message(Event::SkipImport(enabled))),
        )
        .push(
            theme::checkbox(draft.options.dry_run)
                .label(label(Key::NestDryRun))
                .on_toggle(|enabled| message(Event::DryRun(enabled))),
        );
    if let Some(error) = draft.error {
        content = content.push(text(label(error)).size(13).style(theme::RED.text()));
    }
    let actions = modal::actions()
        .push(theme::text_button(label(Key::Cancel)).on_press(message(Event::Close)))
        .push(
            theme::text_button(label(if draft.options.dry_run {
                Key::NestPreview
            } else {
                Key::NestRun
            }))
            .style(theme::primary)
            .on_press_maybe(
                (!draft.pending && !draft.name.trim().is_empty()).then_some(message(Event::Run)),
            ),
        );
    super::modal::overlay(
        base,
        content.push(actions).into(),
        475.,
        message(Event::Close),
    )
}

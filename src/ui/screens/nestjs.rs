//! Offer Nest CLI generation from the project's New menu.

use crate::ui::theme::iced;
use crate::{
    app::{
        App, Message,
        files::nestjs::{Draft, Event, FLAGS_INPUT, NAME_INPUT, message},
    },
    domain::nestjs::{Flag, ModuleTarget, Options, Schematic},
    i18n::{FluentArgs, Key},
    ui::{
        focus::{self, KeyboardButton},
        modal, theme,
    },
};
use iced::{
    Element, Length,
    widget::{column, container, row, scrollable, text},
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
    app: &'a App,
    draft: &'a Draft,
    base: Element<'a, Message>,
) -> Element<'a, Message> {
    modal::bounded_overlay(
        base,
        move |height| form(app, draft, height),
        475.,
        message(Event::Close),
    )
}

fn form<'a>(app: &'a App, draft: &'a Draft, height: f32) -> Element<'a, Message> {
    let label = |key| app.i18n.text(key);
    let schematic = |value: Schematic| {
        let mut args = FluentArgs::new();
        args.set("kind", value.label_id());
        Choice {
            value,
            text: app.i18n.format(Key::NestSchematic, &args),
        }
    };
    let project = |value: Option<String>| Choice {
        text: value.clone().unwrap_or_else(|| label(Key::NestDefault)),
        value,
    };
    let resolved = draft.resolve_options().ok();
    let selected_project = resolved
        .as_ref()
        .and_then(|(_, project)| project.as_ref())
        .or(draft.project.as_ref());
    let destination = draft
        .workspace
        .destination(draft.schematic, selected_project.map(String::as_str));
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
        .push(focus::select(
            "nestjs-schematic",
            Schematic::ALL.map(schematic).to_vec(),
            Some(schematic(draft.schematic)),
            Length::Fill,
            |choice| message(Event::Schematic(choice.value)),
        ));
    let mut template = FluentArgs::new();
    template.set("kind", draft.schematic.label_id());
    content = content.push(
        text(app.i18n.format(Key::NestSchematicDescription, &template))
            .size(13)
            .style(theme::MUTED.text()),
    );
    let projects: Vec<_> = draft
        .workspace
        .configured_default_project()
        .is_none()
        .then_some(None)
        .into_iter()
        .chain(draft.workspace.projects().map(|name| Some(name.to_owned())))
        .map(project)
        .collect();
    if draft.allows_project() {
        content = content
            .push(text(label(Key::LanguageServerProject)).size(13))
            .push(focus::select(
                "nestjs-project",
                projects,
                Some(project(selected_project.cloned())),
                Length::Fill,
                |choice| message(Event::Project(choice.value)),
            ));
    }
    content = content.push(text(folder).size(13)).push(
        theme::text_field(&label(Key::FileName), &draft.name)
            .id(NAME_INPUT)
            .on_input_maybe((!draft.pending).then_some(|name| message(Event::Name(name))))
            .on_submit_maybe((!draft.pending).then_some(message(Event::Run))),
    );
    content = content.push(flag_options(app, draft));
    if draft.checkboxes {
        let default = Options::default();
        let options = resolved.as_ref().map_or(&default, |(options, _)| options);
        content = content.push(checkbox_options(app, options));
    }
    if let Some(target) = &draft.module_target {
        let module = match target {
            ModuleTarget::Found(path) => {
                let relative = path.strip_prefix(&draft.workspace.root).unwrap_or(path);
                let mut args = FluentArgs::new();
                args.set("path", relative.to_string_lossy().into_owned());
                app.i18n.format(Key::NestNearestModule, &args)
            }
            ModuleTarget::Missing => label(Key::NestNoModule),
            ModuleTarget::Ambiguous => label(Key::NestAmbiguousModule),
        };
        content = content.push(text(module).size(13).style(theme::MUTED.text()));
    }
    let actions = modal::actions()
        .push(
            theme::text_button(label(Key::Cancel))
                .keyboard_action("nestjs-cancel", message(Event::Close)),
        )
        .push(
            theme::text_button(label(
                if resolved.is_some_and(|(options, _)| options.dry_run) {
                    Key::NestPreview
                } else {
                    Key::NestRun
                },
            ))
            .style(theme::primary)
            .keyboard_action(
                "nestjs-run",
                (!draft.pending && !draft.name.trim().is_empty()).then_some(message(Event::Run)),
            ),
        );
    let footer = if draft.error.is_some() { 112. } else { 54. };
    let body = container(focus::rows(scrollable(content).style(theme::scroll)))
        .max_height((height - footer).max(64.));
    let mut form = column![body].spacing(modal::CONTENT_GAP);
    if let Some(error) = draft.error {
        form = form.push(text(label(error)).size(13).style(theme::RED.text()));
    }
    form.push(actions).into()
}

fn checkbox_options<'a>(app: &App, options: &Options) -> Element<'a, Message> {
    let option = |id: &'static str, key, selected: bool, change: fn(bool) -> Event| {
        focus::setting(
            id,
            theme::checkbox(selected)
                .label(app.i18n.text(key))
                .on_toggle(move |checked| message(change(checked))),
            message(change(!selected)),
        )
    };
    let flat = options.flat;
    let spec = options.spec;
    row![
        column![
            option("nestjs-flat", Key::NestFlat, flat == Some(true), |on| {
                Event::Flat(on.then_some(true))
            }),
            option(
                "nestjs-no-flat",
                Key::NestNoFlat,
                flat == Some(false),
                |on| Event::Flat(on.then_some(false))
            ),
            option(
                "nestjs-preview",
                Key::NestDryRun,
                options.dry_run,
                Event::DryRun
            ),
        ]
        .spacing(8)
        .width(Length::Fill),
        column![
            option("nestjs-spec", Key::NestSpec, spec == Some(true), |on| {
                Event::Spec(on.then_some(true))
            }),
            option(
                "nestjs-no-spec",
                Key::NestNoSpec,
                spec == Some(false),
                |on| Event::Spec(on.then_some(false))
            ),
            option(
                "nestjs-skip-import",
                Key::NestSkipImport,
                options.skip_import,
                Event::SkipImport
            ),
        ]
        .spacing(8)
        .width(Length::Fill),
    ]
    .spacing(12)
    .into()
}

fn flag_options<'a>(app: &App, draft: &Draft) -> Element<'a, Message> {
    let suggestions = Flag::suggestions(&draft.flags, draft.allows_project()).collect::<Vec<_>>();
    let accept = suggestions
        .first()
        .copied()
        .map_or(Event::Run, Event::CompleteFlag);
    let mut options = column![
        text(app.i18n.text(Key::NestFlags)).size(13),
        theme::text_field(&app.i18n.text(Key::NestFlagsPlaceholder), &draft.flags)
            .id(FLAGS_INPUT)
            .on_input_maybe((!draft.pending).then_some(|flags| message(Event::Flags(flags))))
            .on_submit_maybe((!draft.pending).then_some(message(accept))),
    ]
    .spacing(5);
    if !suggestions.is_empty() {
        let mut rows = column![].spacing(2);
        for flag in suggestions {
            let description = match flag {
                Flag::DryRun => Key::NestDryRun,
                Flag::Project => Key::LanguageServerProject,
                Flag::Flat => Key::NestFlat,
                Flag::NoFlat => Key::NestNoFlat,
                Flag::Spec => Key::NestSpec,
                Flag::NoSpec => Key::NestNoSpec,
                Flag::SkipImport => Key::NestSkipImport,
                Flag::Collection => Key::NestCollection,
                Flag::SpecFileSuffix => Key::NestSpecFileSuffix,
            };
            let complete = message(Event::CompleteFlag(flag));
            let button = iced::widget::button(
                row![
                    text(flag.argument()).size(12),
                    text(app.i18n.text(description))
                        .size(12)
                        .style(theme::MUTED.text()),
                ]
                .spacing(8),
            )
            .style(theme::action(false))
            .width(Length::Fill)
            .on_press_maybe((!draft.pending).then_some(complete.clone()));
            if draft.pending {
                rows = rows.push(button);
            } else {
                rows = rows.push(focus::tree_row(
                    format!("nestjs-flag-{}", flag.argument()),
                    button,
                    complete,
                    0,
                    None,
                    None,
                ));
            }
        }
        options = options.push(scrollable(rows).style(theme::scroll).height(112));
    }
    options.into()
}

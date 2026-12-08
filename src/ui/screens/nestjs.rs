//! Offer Nest CLI generation from the project's New menu.

use crate::ui::theme::iced;
use crate::{
    app::{
        App, Message,
        files::nestjs::{Draft, Event, FLAGS_INPUT, NAME_INPUT, message},
    },
    domain::nestjs::{Flag, ModuleTarget, Options, Schematic},
    i18n::{FluentArgs, Key},
    ui::{modal, theme},
};
use iced::{
    Element, Length,
    widget::{column, row, scrollable, text},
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
        .push(
            theme::Select::Compact
                .view(
                    Schematic::ALL.map(schematic).to_vec(),
                    Some(schematic(draft.schematic)),
                    |choice| message(Event::Schematic(choice.value)),
                )
                .width(Length::Fill),
        );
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
            .push(
                theme::Select::Compact
                    .view(
                        projects,
                        Some(project(selected_project.cloned())),
                        |choice| message(Event::Project(choice.value)),
                    )
                    .width(Length::Fill),
            );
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
    if let Some(error) = draft.error {
        content = content.push(text(label(error)).size(13).style(theme::RED.text()));
    }
    let actions = modal::actions()
        .push(theme::text_button(label(Key::Cancel)).on_press(message(Event::Close)))
        .push(
            theme::text_button(label(
                if resolved.is_some_and(|(options, _)| options.dry_run) {
                    Key::NestPreview
                } else {
                    Key::NestRun
                },
            ))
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

fn checkbox_options<'a>(app: &App, options: &Options) -> Element<'a, Message> {
    let label = |key| app.i18n.text(key);
    let flat = options.flat;
    let spec = options.spec;
    row![
        column![
            theme::checkbox(flat == Some(true))
                .label(label(Key::NestFlat))
                .on_toggle(|on| message(Event::Flat(on.then_some(true)))),
            theme::checkbox(flat == Some(false))
                .label(label(Key::NestNoFlat))
                .on_toggle(|on| message(Event::Flat(on.then_some(false)))),
            theme::checkbox(options.dry_run)
                .label(label(Key::NestDryRun))
                .on_toggle(|on| message(Event::DryRun(on))),
        ]
        .spacing(8)
        .width(Length::Fill),
        column![
            theme::checkbox(spec == Some(true))
                .label(label(Key::NestSpec))
                .on_toggle(|on| message(Event::Spec(on.then_some(true)))),
            theme::checkbox(spec == Some(false))
                .label(label(Key::NestNoSpec))
                .on_toggle(|on| message(Event::Spec(on.then_some(false)))),
            theme::checkbox(options.skip_import)
                .label(label(Key::NestSkipImport))
                .on_toggle(|on| message(Event::SkipImport(on))),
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
            rows = rows.push(
                iced::widget::button(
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
                .on_press_maybe((!draft.pending).then_some(message(Event::CompleteFlag(flag)))),
            );
        }
        options = options.push(scrollable(rows).style(theme::scroll).height(112));
    }
    options.into()
}

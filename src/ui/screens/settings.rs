mod archive;
mod language_servers;
mod syntax_preview;

use crate::ui::focus::KeyboardButton;
use crate::ui::modal;
use crate::ui::presentation::{divider, vertical_divider};
use crate::ui::theme::iced;
use crate::{
    app::{App, Message, SettingsTab, themes::Event as ThemeEvent},
    domain::{
        shortcuts::Command,
        theme::{BUILTIN_ID, DARCULA_ID, ISLANDS_ID},
        workspace::{Appearance, TerminalProfile},
    },
    i18n::{Key, Language},
    ui::{focus, theme},
};
use iced::{
    Alignment, Element, Length,
    widget::{column, container, row, scrollable, slider, text},
};

#[derive(Clone, PartialEq, Eq)]
struct SelectOption<T> {
    value: T,
    label: String,
}

impl<T> std::fmt::Display for SelectOption<T> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.label)
    }
}

fn setting_switch<'a>(value: bool, change: impl Fn(bool) -> Message + 'a) -> Element<'a, Message> {
    let action = change(!value);
    focus::setting(
        "setting-switch",
        theme::switch(value).on_toggle(change),
        action,
    )
}

fn choice<'a, T: Clone + Eq + 'a>(
    id: &'static str,
    choices: impl Into<Vec<SelectOption<T>>>,
    selected: Option<SelectOption<T>>,
    width: u32,
    change: impl Fn(T) -> Message + Copy + 'a,
) -> Element<'a, Message> {
    let choices = choices.into();
    let Some(current) = selected
        .as_ref()
        .and_then(|value| choices.iter().position(|item| item == value))
    else {
        return theme::Select::Standard
            .view(choices, selected, move |option| change(option.value))
            .width(width)
            .into();
    };
    let prev = choices[current.saturating_sub(1)].value.clone();
    let next = choices[(current + 1).min(choices.len() - 1)].value.clone();
    focus::adjustable(
        id,
        theme::Select::Standard
            .view(choices, selected, move |option| change(option.value))
            .width(width),
        move |forward| change(if forward { next.clone() } else { prev.clone() }),
    )
}

fn size_slider<'a>(
    id: &'static str,
    value: u16,
    change: fn(u16) -> Message,
) -> Element<'a, Message> {
    focus::adjustable(
        id,
        slider(10..=32, value, change)
            .width(180)
            .style(theme::font_slider),
        move |increase| {
            change(if increase {
                (value + 1).min(32)
            } else {
                value.saturating_sub(1).max(10)
            })
        },
    )
}

fn editor_tabs(app: &App) -> Element<'_, Message> {
    use crate::domain::workspace::EditorTabs;
    let options = app.workspace.preferences.editor_tabs;
    let t = |key| app.i18n.text(key);
    let toggle = |title, hint: Option<Key>, value, change: fn(EditorTabs, bool) -> EditorTabs| {
        setting(
            t(title),
            hint.map(t).unwrap_or_default(),
            setting_switch(value, move |v| Message::SetEditorTabs(change(options, v))),
        )
    };
    column![
        group_heading(t(Key::Appearance)),
        toggle(Key::TabsBottom, None, options.bottom, |o, bottom| {
            EditorTabs { bottom, ..o }
        }),
        toggle(Key::TabIcons, None, !options.hide_icons, |o, v| {
            EditorTabs {
                hide_icons: !v,
                ..o
            }
        }),
        toggle(
            Key::TabExtensions,
            None,
            !options.hide_extensions,
            |o, v| EditorTabs {
                hide_extensions: !v,
                ..o
            }
        ),
        toggle(
            Key::TabDirectory,
            None,
            options.show_directory,
            |o, show_directory| EditorTabs {
                show_directory,
                ..o
            }
        ),
        toggle(
            Key::TabCloseLeft,
            None,
            options.close_left,
            |o, close_left| EditorTabs { close_left, ..o }
        ),
        group_heading(t(Key::TabActions)),
        toggle(
            Key::TabActivateLeft,
            Some(Key::TabActivateHint),
            options.activate_left,
            |o, activate_left| EditorTabs { activate_left, ..o }
        ),
        setting(
            t(Key::PreviewTab),
            t(Key::TabPreviewHint),
            setting_switch(app.workspace.preferences.preview_tab, |_| Message::Files(
                crate::app::files::Event::TogglePreview
            ))
        ),
        setting(
            t(Key::RestoreProjectTabs),
            t(Key::RestoreProjectTabsDescription),
            setting_switch(
                app.workspace.preferences.restore_project_tabs,
                Message::SetRestoreProjectTabs
            )
        )
    ]
    .into()
}

pub(crate) fn view(app: &App) -> Element<'_, Message> {
    view_for(app, None)
}

pub(crate) fn deployment_view(app: &App, connections: bool) -> Element<'_, Message> {
    view_for(app, Some(connections))
}

fn view_for(app: &App, deployment: Option<bool>) -> Element<'_, Message> {
    let selected = match deployment {
        Some(true) => SettingsTab::Connections,
        Some(false) => SettingsTab::Deployment,
        None => app.settings_tab,
    };
    let t = |key| app.i18n.text(key);
    let preferences = &app.workspace.preferences;
    let mut tabs = column![].spacing(4);
    let sections = [
        (SettingsTab::General, Key::General, "general"),
        (SettingsTab::Code, Key::Code, "code"),
        (SettingsTab::EditorTabs, Key::EditorTabs, "editor-tabs"),
        (SettingsTab::Terminal, Key::Terminal, "terminal"),
        (
            SettingsTab::LanguageServers,
            Key::LanguageServers,
            "languages",
        ),
        (SettingsTab::Modules, Key::Modules, "modules"),
        (SettingsTab::Store, Key::StoreTitle, "store"),
        (
            SettingsTab::Connections,
            Key::DeploymentConnections,
            "connections",
        ),
        (
            SettingsTab::Deployment,
            Key::DeploymentProfiles,
            "deployment",
        ),
        (SettingsTab::Archive, Key::SpaceArchive, "archive"),
        (SettingsTab::Shortcuts, Key::KeyboardShortcuts, "shortcuts"),
        (SettingsTab::About, Key::About, "about"),
    ];
    for &(tab, key, id) in &sections {
        if matches!(tab, SettingsTab::Connections | SettingsTab::Deployment) {
            continue;
        }
        let group = match tab {
            SettingsTab::General => Some(Key::SettingsAppearanceGroup),
            SettingsTab::Code => Some(Key::SettingsEditingGroup),
            SettingsTab::Modules => Some(Key::SettingsToolsGroup),
            SettingsTab::Archive => Some(Key::SettingsApplicationGroup),
            _ => None,
        };
        if let Some(group) = group {
            tabs = tabs.push(
                container(text(t(group)).size(11).style(theme::MUTED.text())).padding(
                    iced::Padding {
                        top: 14.,
                        right: 12.,
                        bottom: 4.,
                        left: 12.,
                    },
                ),
            );
        }
        tabs = tabs.push(crate::ui::focus::tree_row(
            format!("settings:{id}"),
            container(
                theme::text_button(t(key))
                    .width(Length::Fill)
                    .on_press(Message::SelectSettingsTab(tab))
                    .style(theme::action(selected == tab)),
            )
            .id(format!("settings-tab-{id}")),
            Message::SelectSettingsTab(tab),
            0,
            None,
            None,
        ));
    }
    let section: Element<'_, Message> = match selected {
        SettingsTab::General => {
            let zoom = app.window_zoom_preview();
            let languages = [
                (Language::English, Key::LanguageEnglish),
                (Language::Russian, Key::LanguageRussian),
                (Language::Spanish, Key::LanguageSpanish),
            ]
            .map(|(value, key)| SelectOption {
                value,
                label: t(key),
            });
            let selected = languages
                .iter()
                .find(|option| option.value == app.i18n.language())
                .cloned();
            column![
                group_heading(t(Key::SettingsAppearanceGroup)),
                setting(
                    t(Key::Language),
                    t(Key::LanguageDescription),
                    container(choice(
                        "language",
                        languages,
                        selected,
                        180,
                        Message::SetLanguage
                    ))
                    .id("settings-language-select")
                    .into()
                ),
                setting(
                    t(Key::WindowZoom),
                    t(Key::WindowZoomDescription),
                    row![
                        container(focus::adjustable(
                            "window-zoom",
                            slider(
                                75..=200,
                                app.window_zoom_preview(),
                                Message::PreviewWindowZoom
                            )
                            .on_release(Message::ApplyWindowZoom)
                            .scroll_with_wheel(false)
                            .step(5_u16)
                            .width(180)
                            .style(theme::font_slider),
                            move |increase| Message::SetWindowZoom(if increase {
                                (zoom + 5).min(200)
                            } else {
                                zoom.saturating_sub(5).max(75)
                            })
                        ))
                        .id("settings-window-zoom"),
                        text(app.window_zoom_text(app.window_zoom_preview()))
                            .size(13)
                            .width(48),
                    ]
                    .spacing(16)
                    .align_y(Alignment::Center)
                    .into()
                ),
                theme_setting(app),
                setting(
                    t(Key::SpacesSidebarRight),
                    t(Key::SpacesSidebarRightDescription),
                    container(setting_switch(
                        preferences.spaces_sidebar_right,
                        Message::SetSpacesSidebarRight
                    ))
                    .id("settings-spaces-sidebar-right")
                    .into(),
                ),
                setting(
                    t(Key::InterfaceAnimations),
                    t(Key::InterfaceAnimationsDescription),
                    container(setting_switch(
                        preferences.interface_animations,
                        Message::SetInterfaceAnimations
                    ))
                    .id("settings-interface-animations")
                    .into(),
                ),
                setting(
                    t(Key::Appearance),
                    t(Key::AppearanceDescription),
                    row([Appearance::Dark, Appearance::Light].map(|appearance| {
                        focus::setting(
                            format!("appearance-{appearance:?}"),
                            theme::text_button(t(match appearance {
                                Appearance::Dark => Key::Dark,
                                Appearance::Light => Key::Light,
                            }))
                            .on_press(Message::SetAppearance(appearance))
                            .style(theme::action(preferences.appearance == appearance)),
                            Message::SetAppearance(appearance),
                        )
                    }))
                    .spacing(6)
                    .into()
                ),
                setting(
                    t(Key::ResetConfirmations),
                    t(Key::ResetConfirmationsDescription),
                    container(
                        theme::text_button(t(Key::ResetConfirmationsAction)).keyboard_action(
                            "reset-confirmations",
                            (!preferences.confirmations.is_empty()).then_some(
                                Message::Confirmation(crate::domain::confirmation::Choice::Reset)
                            )
                        )
                    )
                    .id("settings-restore-confirmations")
                    .into()
                ),
                syntax_preview::view(app),
            ]
            .spacing(0)
            .into()
        }
        SettingsTab::EditorTabs => editor_tabs(app),
        SettingsTab::Code => column![
            group_heading(t(Key::SettingsTypographyGroup)),
            typography(app, false),
            setting(
                t(Key::FontSize),
                t(Key::FontSizeDescription),
                row![
                    size_slider("code-size", preferences.code_size, Message::SetCodeSize),
                    text(format!("{} px", preferences.code_size))
                        .size(13)
                        .width(48),
                ]
                .spacing(16)
                .align_y(Alignment::Center)
                .into()
            ),
            group_heading(t(Key::SettingsEditingGroup)),
            setting(
                t(Key::TypeHints),
                t(Key::TypeHintsDescription),
                container(setting_switch(
                    preferences.type_hints,
                    Message::SetTypeHints
                ))
                .id("settings-type-hints")
                .into()
            ),
            setting(
                t(Key::ParameterHints),
                t(Key::ParameterHintsDescription),
                container(setting_switch(
                    preferences.parameter_hints,
                    Message::SetParameterHints
                ))
                .id("settings-parameter-hints")
                .into()
            ),
            setting(
                t(Key::LineNumbers),
                t(Key::LineNumbersDescription),
                setting_switch(preferences.line_numbers, Message::SetLineNumbers)
            ),
            setting(
                t(Key::RestoreProjectTabs),
                t(Key::RestoreProjectTabsDescription),
                setting_switch(
                    preferences.restore_project_tabs,
                    Message::SetRestoreProjectTabs
                )
            ),
            syntax_preview::view(app),
            group_heading(t(Key::NestSettings)),
            setting(
                t(Key::NestCheckboxSettings),
                t(Key::NestCheckboxDescription),
                setting_switch(
                    preferences.nestjs_generator_checkboxes,
                    Message::SetNestjsGeneratorCheckboxes
                )
            ),
            setting(
                t(Key::NestIconSettings),
                t(Key::NestIconDescription),
                setting_switch(preferences.nestjs_file_icons, Message::SetNestjsFileIcons)
            ),
        ]
        .spacing(0)
        .into(),
        SettingsTab::Terminal => column![
            terminal_profiles(app),
            group_heading(t(Key::SettingsTypographyGroup)),
            typography(app, true),
            setting(
                t(Key::FontSize),
                t(Key::FontSizeDescription),
                row![
                    size_slider(
                        "terminal-size",
                        preferences.terminal_size,
                        Message::SetTerminalSize
                    ),
                    text(format!("{} px", preferences.terminal_size))
                        .size(13)
                        .width(48),
                ]
                .spacing(16)
                .align_y(Alignment::Center)
                .into()
            ),
        ]
        .into(),
        SettingsTab::LanguageServers => language_servers::view(app),
        SettingsTab::Store => crate::ui::store::view(app),
        SettingsTab::Modules => iced::widget::column![
            crate::ui::modules::settings(app),
            crate::ui::modules::external_settings(app),
        ]
        .spacing(16)
        .into(),
        SettingsTab::Connections => crate::modules::deployment::connections_view(
            &app.modules.deployment,
            &app.workspace.deployment,
            &app.i18n,
        )
        .map(crate::app::modules::deployment_message),
        SettingsTab::Deployment => crate::modules::deployment::profiles_view(
            &app.modules.deployment,
            &app.workspace.deployment,
            &app.workspace.spaces,
            app.workspace.selected_space,
            &app.i18n,
        )
        .map(crate::app::modules::deployment_message),
        SettingsTab::Archive => archive::view(app),
        SettingsTab::Shortcuts => column![
            shortcut_group(
                t(Key::Code),
                "settings-shortcuts-code",
                vec![
                    setting(
                        t(Key::GoToLine),
                        t(Key::GoToLineDescription),
                        shortcut_control(app, Command::GoToLine),
                    ),
                    setting(
                        t(Key::GoToDefinition),
                        t(Key::GoToDefinitionDescription),
                        shortcut_control(app, Command::GoToDefinition),
                    ),
                    setting(
                        t(Key::FormatCode),
                        t(Key::FormatCodeDescription),
                        shortcut_control(app, Command::FormatCode),
                    ),
                    setting(
                        t(Key::DuplicateLine),
                        t(Key::DuplicateLineDescription),
                        shortcut_control(app, Command::DuplicateLine),
                    ),
                    setting(
                        t(Key::GoToFile),
                        t(Key::GoToFileDescription),
                        shortcut_control(app, Command::GoToFile),
                    ),
                    setting(
                        t(Key::FindFile),
                        t(Key::FindFile),
                        shortcut_control(app, Command::Search),
                    ),
                    setting(
                        t(Key::FindFiles),
                        t(Key::FindFiles),
                        shortcut_control(app, Command::FindInFiles),
                    ),
                    setting(
                        t(Key::EditorSave),
                        t(Key::EditorSaveDescription),
                        shortcut_control(app, Command::SaveFile),
                    ),
                    setting(
                        t(Key::CopyCodeSelection),
                        t(Key::CopyCodeSelectionDescription),
                        shortcut_control(app, Command::Copy),
                    ),
                    setting(
                        t(Key::SelectAllCode),
                        t(Key::SelectAllCodeDescription),
                        shortcut_control(app, Command::SelectAll),
                    ),
                ],
            ),
            shortcut_group(
                t(Key::ShortcutTabs),
                "settings-shortcuts-tabs",
                vec![
                    setting(
                        t(Key::CloseTab),
                        t(Key::CloseActiveTabDescription),
                        shortcut_control(app, Command::CloseTab),
                    ),
                    setting(
                        t(Key::ReopenClosedTab),
                        t(Key::ReopenClosedTabDescription),
                        shortcut_control(app, Command::ReopenTab),
                    ),
                ],
            ),
            shortcut_group(
                t(Key::NavigationAndDocumentation),
                "settings-shortcuts-navigation",
                vec![
                    setting(
                        t(Key::Bookmarks),
                        t(Key::BookmarksDescription),
                        shortcut_control(app, Command::Bookmarks)
                    ),
                    setting(
                        t(Key::Structure),
                        t(Key::StructureDescription),
                        shortcut_control(app, Command::Structure)
                    ),
                    setting(
                        t(Key::ToggleBookmark),
                        t(Key::ToggleBookmarkDescription),
                        shortcut_control(app, Command::ToggleBookmark)
                    ),
                    setting(
                        t(Key::RecentFiles),
                        t(Key::RecentFilesDescription),
                        shortcut_control(app, Command::RecentFiles)
                    ),
                    setting(
                        t(Key::RecentLocations),
                        t(Key::RecentLocationsDescription),
                        shortcut_control(app, Command::RecentLocations)
                    ),
                    setting(
                        t(Key::NavigationBar),
                        t(Key::NavigationBarDescription),
                        shortcut_control(app, Command::NavigationBar)
                    ),
                    setting(
                        t(Key::NavigateBack),
                        t(Key::NavigateBackDescription),
                        shortcut_control(app, Command::NavigateBack),
                    ),
                    setting(
                        t(Key::NavigateForward),
                        t(Key::NavigateForwardDescription),
                        shortcut_control(app, Command::NavigateForward),
                    ),
                    setting(
                        t(Key::QuickDocumentation),
                        t(Key::QuickDocumentationDescription),
                        shortcut_control(app, Command::QuickDocumentation),
                    ),
                    setting(
                        t(Key::GoToTypeDefinition),
                        t(Key::GoToTypeDefinitionDescription),
                        shortcut_control(app, Command::GoToTypeDefinition),
                    ),
                    setting(
                        t(Key::GoToImplementation),
                        t(Key::GoToImplementationDescription),
                        shortcut_control(app, Command::GoToImplementation),
                    ),
                    setting(
                        t(Key::CodeActions),
                        t(Key::CodeActionsShortcut),
                        shortcut_control(app, Command::CodeActions),
                    ),
                    setting(
                        t(Key::Problems),
                        t(Key::ProblemsShortcut),
                        shortcut_control(app, Command::Problems),
                    ),
                    setting(
                        t(Key::CallHierarchy),
                        t(Key::CallHierarchyDescription),
                        shortcut_control(app, Command::CallHierarchy),
                    ),
                    setting(
                        t(Key::ParameterInfo),
                        t(Key::ParameterInfoDescription),
                        shortcut_control(app, Command::ParameterInfo),
                    ),
                    setting(
                        t(Key::FileStructure),
                        t(Key::FileStructureDescription),
                        shortcut_control(app, Command::FileStructure),
                    ),
                    setting(
                        t(Key::ProjectSymbols),
                        t(Key::ProjectSymbolsDescription),
                        shortcut_control(app, Command::ProjectSymbols),
                    ),
                    setting(
                        t(Key::Dependencies),
                        t(Key::DependencyShortcut),
                        shortcut_control(app, Command::Dependencies),
                    ),
                    setting(
                        t(Key::SymbolPackage),
                        t(Key::SymbolPackageDescription),
                        shortcut_control(app, Command::SymbolPackage),
                    ),
                    setting(
                        t(Key::DebugAtCaret),
                        t(Key::DebugShortcut),
                        shortcut_control(app, Command::DebugAtCaret)
                    ),
                    setting(
                        t(Key::RunTest),
                        t(Key::RunTestDescription),
                        shortcut_control(app, Command::RunTest),
                    ),
                ],
            ),
            shortcut_group(
                t(Key::Git),
                "settings-shortcuts-git",
                vec![
                    setting(
                        t(Key::OpenWorkingSource),
                        t(Key::OpenWorkingSourceDescription),
                        shortcut_control(app, Command::OpenWorkingSource),
                    ),
                    setting(
                        t(Key::DiffPreviousChange),
                        String::new(),
                        shortcut_control(app, Command::PreviousChange),
                    ),
                    setting(
                        t(Key::DiffNextChange),
                        String::new(),
                        shortcut_control(app, Command::NextChange),
                    ),
                ],
            ),
            shortcut_group(
                t(Key::Deployment),
                "settings-shortcuts-deployment",
                vec![
                    setting(
                        t(Key::DeploymentCompare),
                        String::new(),
                        shortcut_control(app, Command::DeploymentCompare)
                    ),
                    setting(
                        t(Key::DeploymentUpload),
                        String::new(),
                        shortcut_control(app, Command::DeploymentUpload)
                    ),
                ]
            ),
        ]
        .spacing(24)
        .into(),
        SettingsTab::About => column![
            setting(
                t(Key::AppTitle),
                t(Key::AboutDescription),
                text(env!("CARGO_PKG_VERSION"))
                    .size(13)
                    .style(theme::MUTED.text())
                    .into(),
            ),
            crate::ui::updates::settings(app)
        ]
        .spacing(24)
        .into(),
    };
    let heading = sections
        .iter()
        .find(|(tab, _, _)| *tab == selected)
        .map_or(Key::General, |(_, key, _)| *key);
    let navigation = container(crate::ui::focus::file_list(
        scrollable(tabs.padding(12))
            .style(theme::scroll)
            .height(Length::Fill)
            .into(),
        false,
    ))
    .id("settings-navigation")
    .width(theme::SETTINGS_SIDEBAR_WIDTH)
    .height(Length::Fill)
    .style(theme::sidebar);
    let body: Element<'_, Message> = if deployment.is_some()
        || matches!(selected, SettingsTab::Store | SettingsTab::LanguageServers)
    {
        container(section)
            .id("settings-content")
            .height(Length::Fill)
            .width(Length::Fill)
            .into()
    } else {
        scrollable(
            container(
                column![
                    section,
                    text(t(Key::SettingsSaved))
                        .size(12)
                        .style(theme::MUTED.text())
                ]
                .spacing(20)
                .width(Length::Fill)
                .max_width(theme::SETTINGS_CONTENT_WIDTH),
            )
            .padding(theme::SETTINGS_CONTENT_INSET)
            .width(Length::Fill),
        )
        .id("settings-content")
        .style(theme::scroll)
        .height(Length::Fill)
        .into()
    };
    let content: Element<'_, Message> = if deployment.is_some() {
        body
    } else {
        column![
            container(text(t(heading)).size(20).font(theme::semibold()))
                .id("settings-section-heading")
                .padding([16., theme::SETTINGS_CONTENT_INSET]),
            divider(),
            body,
        ]
        .height(Length::Fill)
        .width(Length::Fill)
        .into()
    };
    let (base, window) = match deployment {
        Some(true) => (content, app.windows.connections),
        Some(false) => (content, app.windows.deployment),
        None => (
            row![navigation, vertical_divider(), content]
                .height(Length::Fill)
                .width(Length::Fill)
                .into(),
            app.windows.settings,
        ),
    };
    let base = if deployment.is_none() && app.shortcuts.recording.is_none() {
        crate::ui::focus::settings(base)
    } else {
        base
    };
    let base = if deployment.is_some() || app.shortcuts.recording.is_none() {
        let dismiss = window.map_or(Message::Navigate(crate::app::Navigation::Projects), |id| {
            Message::WindowShortcut(id, Box::new(Message::DismissDialog))
        });
        let dismiss = if selected == SettingsTab::Store
            && let Some(id) = &app.store.expanded
        {
            Message::Store(crate::app::store::Event::Details(id.clone()))
        } else {
            dismiss
        };
        crate::ui::context_menu::dismiss_on_escape(base, dismiss)
    } else {
        crate::ui::context_menu::on_key(base, |_| None)
    };
    if selected == SettingsTab::Archive {
        return archive::overlay(app, base);
    }
    if selected == SettingsTab::Store {
        return if app.store.pending.is_empty() {
            crate::ui::context_menu::idle(base)
        } else {
            crate::ui::store::review(app, base)
        };
    }
    if deployment.is_some_and(|connections| app.modules.deployment.has_settings_dialog(connections))
        && let Some(dialog) = crate::modules::deployment::settings_dialog(
            &app.modules.deployment,
            &app.workspace.deployment,
            &app.i18n,
            Some(app.confirmation_for(
                crate::domain::confirmation::Kind::DeploymentDiscard,
                crate::modules::deployment::Event::Confirmation,
            )),
        )
    {
        super::modal::overlay(
            base,
            dialog.map(crate::app::modules::deployment_message),
            640.,
            crate::app::modules::deployment_message(crate::modules::deployment::Event::CloseDialog),
        )
    } else {
        crate::ui::context_menu::idle(base)
    }
}

fn group_heading<'a>(title: String) -> Element<'a, Message> {
    container(text(title).size(12).style(theme::MUTED.text()))
        .padding(iced::Padding {
            top: 4.,
            right: 0.,
            bottom: 4.,
            left: 0.,
        })
        .into()
}

fn terminal_profiles(app: &App) -> Element<'_, Message> {
    let t = |key| app.i18n.text(key);
    let shell = &app.workspace.preferences.terminal_shell;
    let choices = [
        (TerminalProfile::System, Key::TerminalProfileSystem),
        (TerminalProfile::Fast, Key::TerminalProfileFast),
        (TerminalProfile::Custom, Key::TerminalProfileCustom),
    ]
    .map(|(value, key)| SelectOption {
        value,
        label: t(key),
    });
    let selected = choices
        .iter()
        .find(|choice| choice.value == shell.profile)
        .cloned();
    let description = match shell.profile {
        TerminalProfile::System => Key::TerminalProfileSystemDescription,
        TerminalProfile::Fast => Key::TerminalProfileFastDescription,
        TerminalProfile::Custom => Key::TerminalProfileCustomDescription,
    };
    let fields = (shell.profile == TerminalProfile::Custom).then(|| {
        let executable = theme::text_field("", &shell.executable)
            .on_input(Message::SetTerminalExecutable)
            .style(theme::validated_input(shell.custom_executable().is_none()))
            .id("settings-terminal-executable");
        let choose = theme::compact_button(t(Key::TerminalChooseExecutable))
            .style(theme::action(false))
            .keyboard_action("terminal-picker", Message::ChooseTerminalExecutable);
        let arguments = theme::text_field("", &shell.arguments)
            .on_input(Message::SetTerminalArguments)
            .style(theme::validated_input(shell.custom_arguments().is_none()))
            .id("settings-terminal-arguments");
        column![
            theme::labeled_field(
                t(Key::TerminalExecutable),
                row![executable, choose]
                    .spacing(8)
                    .align_y(Alignment::Center)
            ),
            theme::labeled_field(t(Key::TerminalArguments), arguments),
            text(t(Key::TerminalArgumentsDescription))
                .size(12)
                .style(theme::MUTED.text()),
        ]
        .spacing(8)
        .padding([8, 0])
    });
    column![
        group_heading(t(Key::TerminalLaunchGroup)),
        setting(
            t(Key::TerminalProfile),
            t(description),
            container(choice(
                "terminal-profile",
                choices,
                selected,
                180,
                Message::SetTerminalProfile
            ))
            .id("settings-terminal-profile")
            .into()
        ),
        fields,
    ]
    .into()
}

fn typography(app: &App, terminal: bool) -> Element<'_, Message> {
    use crate::domain::workspace::CodeFont;
    let prefs = &app.workspace.preferences;
    let (font, height) = if terminal {
        (prefs.terminal_font, prefs.terminal_line_height)
    } else {
        (prefs.code_font, prefs.code_line_height)
    };
    let choices = [
        (CodeFont::System, app.i18n.text(Key::SystemFont)),
        (CodeFont::JetBrainsMono, "JetBrains Mono".to_owned()),
        (CodeFont::FiraCode, "Fira Code".to_owned()),
    ]
    .map(|(value, label)| SelectOption { value, label });
    let selected = choices.iter().find(|option| option.value == font).cloned();
    column![
        setting(
            app.i18n.text(Key::FontFamily),
            app.i18n.text(Key::FontFamilyDescription),
            container(choice(
                "font-family",
                choices,
                selected,
                180,
                move |value| Message::SetFont(terminal, value)
            ))
            .id("settings-font-family-select")
            .into()
        ),
        setting(
            app.i18n.text(Key::LineSpacing),
            app.i18n.text(Key::LineSpacingDescription),
            row![
                focus::adjustable(
                    "line-height",
                    slider(110..=220, height, move |height| Message::SetLineHeight(
                        terminal, height
                    ))
                    .step(5_u16)
                    .width(180)
                    .style(theme::font_slider),
                    move |increase| Message::SetLineHeight(
                        terminal,
                        if increase {
                            (height + 5).min(220)
                        } else {
                            height.saturating_sub(5).max(110)
                        }
                    )
                ),
                text(format!("{:.2}", f32::from(height) / 100.))
                    .size(13)
                    .width(48),
            ]
            .spacing(16)
            .align_y(Alignment::Center)
            .into()
        ),
    ]
    .into()
}

fn shortcut_group<'a>(
    title: String,
    id: &'static str,
    shortcuts: Vec<Element<'a, Message>>,
) -> Element<'a, Message> {
    container(
        column![
            text(title).size(14).font(theme::semibold()),
            column(shortcuts).spacing(0),
        ]
        .spacing(8),
    )
    .id(id)
    .width(Length::Fill)
    .into()
}

fn shortcut_control(app: &App, command: Command) -> Element<'_, Message> {
    use crate::app::shortcuts::Event;
    let label = app.workspace.preferences.shortcuts.binding(command).label();
    let mut content = column![focus::setting(
        format!("record-{command:?}"),
        theme::text_button(label)
            .on_press(Message::Shortcut(Event::Record(command)))
            .style(theme::action(false)),
        Message::Shortcut(Event::Record(command))
    ),]
    .spacing(8);
    if app.workspace.preferences.shortcuts.conflict(command) {
        content = content.push(text(app.i18n.text(Key::ShortcutConflict)).size(13));
    }
    container(content)
        .id(format!("shortcut-{command:?}"))
        .into()
}

pub(crate) fn shortcut_recording_overlay<'a>(
    app: &'a App,
    base: Element<'a, Message>,
) -> Element<'a, Message> {
    if app.shortcuts.recording.is_none() {
        return crate::ui::context_menu::idle(base);
    }
    let cancel = Message::Shortcut(crate::app::shortcuts::Event::Cancel);
    let mut content = modal::content(app.i18n.text(Key::ShortcutRecording)).push(
        text(app.i18n.text(Key::ShortcutInstructions))
            .size(13)
            .style(theme::MUTED.text()),
    );
    if let Some(error) = app.shortcuts.error {
        content = content.push(text(app.i18n.text(error)).size(13).style(theme::RED.text()));
    }
    content = content.push(
        modal::actions().push(
            container(theme::text_button(app.i18n.text(Key::Cancel)).on_press(cancel.clone()))
                .id("shortcut-recording-cancel"),
        ),
    );
    super::modal::overlay(
        base,
        container(content).id("shortcut-recording-dialog").into(),
        440.,
        cancel,
    )
}

fn theme_setting(app: &App) -> Element<'_, Message> {
    let t = |key| app.i18n.text(key);
    let mut options = Vec::from(
        [
            (BUILTIN_ID, Key::ThemeBuiltin),
            (ISLANDS_ID, Key::ThemeIslands),
            (DARCULA_ID, Key::ThemeDarcula),
        ]
        .map(|(id, key)| SelectOption {
            value: id.to_owned(),
            label: t(key),
        }),
    );
    options.extend(app.themes.choices().map(|(id, label)| SelectOption {
        value: id.to_owned(),
        label: label.to_owned(),
    }));
    let selected = options
        .iter()
        .find(|option| Some(option.value.as_str()) == app.workspace.preferences.theme.as_deref())
        .unwrap_or(&options[0])
        .clone();
    let ready = app.loaded && app.themes.ready && !app.themes.importing;
    let controls = row![
        container(choice("theme", options, Some(selected), 168, |value| {
            Message::Themes(ThemeEvent::Select(value))
        }))
        .id("settings-theme-select"),
        container(theme::text_button(t(Key::ThemeImport)).keyboard_action(
            "theme-import",
            ready.then_some(Message::Themes(ThemeEvent::Import))
        ))
        .id("settings-theme-import"),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    let description = app.themes.error.map_or_else(|| t(Key::ThemeDescription), t);
    setting(t(Key::Theme), description, controls.into())
}

pub(crate) fn setting<'a>(
    title: String,
    description: String,
    control: Element<'a, Message>,
) -> Element<'a, Message> {
    let mut label = column![text(title).size(14)].spacing(4);
    if !description.is_empty() {
        label = label.push(
            text(description)
                .size(13)
                .line_height(1.3)
                .style(theme::MUTED.text()),
        );
    }
    column![
        row![
            label.width(Length::Fill),
            container(control)
                .width(theme::SETTINGS_CONTROL_WIDTH)
                .align_x(iced::alignment::Horizontal::Right),
        ]
        .spacing(24)
        .align_y(Alignment::Start)
        .padding([14, 0]),
        divider(),
    ]
    .width(Length::Fill)
    .into()
}

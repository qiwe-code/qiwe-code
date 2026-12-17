mod image_preview;
mod outline;
#[cfg(all(test, target_os = "macos"))]
mod tests;
mod toolbar;

use super::{auth, diff, git, git_actions, pipelines, settings, unified};
use crate::ui::theme::iced;
use crate::ui::{ellipsis, tooltip};
use crate::{
    app::{App, Message, Navigation, Panel, error_key, panel_motion::Slot, spaces},
    domain::modules::Placement,
    domain::workspace::{DiffView, MarkdownViewMode, Preferences},
    i18n::{FluentArgs, Key},
    modules::ModuleId,
    ui::{
        changed_tree, code, context_menu, external_module_panel, file_icons, hover_action,
        icons::{Icon, icon, sized_icon},
        panel_slide::{self, Edge},
        presentation::{IconButton, center_message, divider, icon_button, short, vertical_divider},
        reorder, resize, tab_label, theme,
    },
};
use iced::{
    Alignment, Element, Length, Point, Rectangle, Renderer, Size, Theme, mouse,
    widget::{
        self, Column, Row, button, canvas, column, container, mouse_area, pane_grid, responsive,
        row, scrollable, space, text,
    },
};
use std::{path::Path, time::Instant};

/// Height of the top and bottom external module zones.
const EXTERNAL_ZONE_HEIGHT: f32 = 220.;
/// Width of the left and right external module zones.
const EXTERNAL_ZONE_WIDTH: f32 = 320.;
const SPACE_PROJECT_ROW_GAP: f32 = 2.;

pub(crate) fn view(app: &App) -> Element<'_, Message> {
    let sidebar_full_width = app.workspace.preferences.spaces_sidebar_width;
    let sidebar_progress = app.panel_progress(Slot::Spaces);
    let sidebar_width = sidebar_full_width * sidebar_progress;
    let content: Element<'_, Message> = if app.navigation == Navigation::Settings {
        settings::view(app)
    } else {
        column![
            workspace_panes(app),
            external_zone(
                app,
                Placement::Bottom,
                Slot::Bottom,
                Edge::Bottom,
                EXTERNAL_ZONE_HEIGHT
            ),
        ]
        .height(Length::Fill)
        .into()
    };
    let workspace = column![
        external_zone(
            app,
            Placement::Top,
            Slot::Top,
            Edge::Top,
            EXTERNAL_ZONE_HEIGHT
        ),
        container(content).height(Length::Fill).width(Length::Fill),
    ]
    .height(Length::Fill)
    .width(Length::Fill);
    let center = row![
        external_zone(
            app,
            Placement::Left,
            Slot::Left,
            Edge::Left,
            EXTERNAL_ZONE_WIDTH
        ),
        workspace,
    ]
    .height(Length::Fill)
    .width(Length::Fill);
    let right = app.workspace.preferences.spaces_sidebar_right;
    let viewport = panel_slide::viewport(
        sidebar(app),
        if right { Edge::Right } else { Edge::Left },
        sidebar_full_width,
        sidebar_width,
    )
    .id("spaces-slide-viewport");
    let sidebar_divider = container(vertical_divider()).width(sidebar_progress);
    let empty: Element<'_, Message> = space().into();
    // Keep the toolbar and workspace in the same widget slots when the sidebar moves.
    let (left_spaces, right_spaces) = if right {
        (empty, row![sidebar_divider, viewport].into())
    } else {
        (row![viewport, sidebar_divider].into(), empty)
    };
    let mut body = Row::new().push(left_spaces);
    if app.navigation != Navigation::Settings && app.workspace.directory().is_some() {
        body = body.push(toolbar::view(app));
    }
    let body = body
        .push(center)
        .push(right_spaces)
        .width(Length::Fill)
        .height(Length::Fill);
    let resize = if right {
        resize::right
    } else {
        resize::horizontal
    };
    let body = resize(
        body.into(),
        app.can_resize_spaces_sidebar().then_some(sidebar_width),
        if right {
            sidebar_width + sidebar_progress
        } else {
            sidebar_width
        },
        Preferences::MIN_SPACES_SIDEBAR_WIDTH..=Preferences::MAX_SPACES_SIDEBAR_WIDTH,
        Message::ResizeSpacesSidebar,
    );
    let left_zone_span = (EXTERNAL_ZONE_WIDTH + 1.) * app.panel_progress(Slot::Left);
    let left_span = if right {
        0.
    } else {
        sidebar_width + sidebar_progress
    };
    #[cfg(target_os = "macos")]
    let camera = app.windows.full_height.map(|state| {
        state
            .top
            .map(|points| points * 100. / f32::from(app.workspace.preferences.window_zoom))
    });
    #[cfg(not(target_os = "macos"))]
    let camera: Option<[f32; 3]> = None;
    let header = workspace_header(app, left_span + left_zone_span, camera);
    let mut layout = column![header, divider(), body];
    if app.navigation != Navigation::Settings && app.workspace.directory().is_some() {
        layout = layout.push(divider()).push(footer(app));
    }
    let base = container(layout)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(theme::surface)
        .into();
    let base = crate::ui::activity::overlay(
        base,
        app.modules.deployment.activity_expanded.then(|| {
            crate::modules::deployment::activity_details(
                &app.modules.deployment,
                &app.i18n,
                Some(app.confirmation_for(
                    crate::domain::confirmation::Kind::DeploymentReplaceDownload,
                    crate::modules::deployment::Event::Confirmation,
                )),
            )
            .map(crate::app::modules::deployment_message)
        }),
    );
    let base = crate::ui::focus::panels(
        super::text_search::file_overlay(app, base),
        &app.workspace.preferences.shortcuts,
    );
    let base = crate::modules::deployment::overlay(
        &app.modules.deployment,
        &app.i18n,
        base,
        app.deployment_profiles(),
        app.workspace.directory().map(|path| path.as_path()),
        crate::app::modules::deployment_message,
    );
    let base = crate::modules::docker::overlay(
        &app.modules.docker,
        &app.i18n,
        app.module_enabled(ModuleId::Terminal),
        base,
        crate::app::modules::docker_message,
        app.modules
            .docker
            .confirmation()
            .map(|(kind, _)| app.confirmation(kind)),
    );
    let base = super::working_changes::overlay(app, base);
    let base = super::header_repositories::overlay(app, base);
    let base = super::header_repositories::options_overlay(app, base);
    let base = super::header_projects::overlay(app, base);
    let base = super::tab_menu::overlay(app, base);
    let base = diff::file_overlay(app, base);
    let base =
        crate::modules::terminal::tab_menu(&app.modules.terminal, &app.i18n, base, |event| {
            Message::Module(crate::app::modules::Event::Terminal(event))
        });
    let base = if let Some(point) = app.files.behavior_menu {
        use crate::app::files::Event;
        context_menu::overlay(
            base,
            point,
            iced::Size::new(230., 80.),
            || {
                column![
                    container(
                        text(app.i18n.text(Key::TreeBehavior))
                            .size(12)
                            .style(theme::MUTED.text())
                    )
                    .padding([4, 8]),
                    context_menu::row(
                        row![
                            text(app.i18n.text(Key::PreviewTab)).size(13),
                            space().width(Length::Fill)
                        ]
                        .extend(
                            app.workspace
                                .preferences
                                .preview_tab
                                .then(|| icon(Icon::Check, theme::BLUE))
                        )
                    )
                    .on_press(Message::Files(Event::TogglePreview)),
                ]
                .into()
            },
            Message::Files(Event::BehaviorMenu(None)),
        )
    } else {
        context_menu::idle(base)
    };
    let base = crate::ui::branch_selection::watch(
        base,
        !app.modules.git.branch_selection.selected.is_empty(),
        |message| {
            matches!(
                message,
                Message::Module(crate::app::modules::Event::Git(
                    crate::modules::git::Event::BranchSelection(_)
                        | crate::modules::git::Event::Git(
                            crate::modules::git::actions::Message::Menu(..)
                        )
                )) | Message::BranchSelection(
                    crate::modules::git::selection::Event::Toggle(_)
                        | crate::modules::git::selection::Event::Menu(..)
                ) | Message::Git(crate::modules::git::actions::Message::Menu(..))
            )
        },
        || Message::BranchSelection(crate::modules::git::selection::Event::Clear),
    );
    let base = super::space_form::overlay(
        app,
        auth::overlay(
            app,
            git_actions::overlay(
                app,
                project_menu(
                    app,
                    super::file_menu::overlay(
                        app,
                        pipelines::overlay(
                            app,
                            outline::overlay(
                                app,
                                toolbar::overlay(app, spaces_sidebar_menu(app, base)),
                            ),
                        ),
                    ),
                ),
            ),
        ),
    );
    let base = super::project_add::overlay(app, base);
    let base = crate::ui::explain::overlay(app, base);
    let base = super::search_everywhere::overlay(app, base);
    let base = super::text_search::overlay(app, base);
    let base = super::line_navigation::overlay(app, base);
    let base = super::header_repositories::operations::overlay(app, base);
    let base = crate::ui::notifications::overlay(
        &app.notifications,
        &app.i18n,
        base,
        Message::Notification,
    );
    #[cfg(target_os = "windows")]
    let base = {
        let base = super::menu_bar::overlay(app, base);
        crate::ui::window_chrome::overlay(app, base)
    };
    let base = if app.navigation == Navigation::Settings {
        settings::shortcut_recording_overlay(app, base)
    } else {
        base
    };
    let base = crate::ui::editor::overlay(app, super::file_menu::dialog(app, base));
    crate::ui::updates::overlay(app, base)
}

fn workspace_header(app: &App, panel_width: f32, camera: Option<[f32; 3]>) -> Element<'_, Message> {
    let span = camera.map_or(panel_width, |[left, _, _]| {
        panel_width.min(left * 0.32).max(64.)
    });
    let available = camera.map(|[left, right, _]| [(left - span - 24.).max(0.), right]);
    let height = camera.map_or(theme::WORKSPACE_HEADER_HEIGHT, |[_, _, height]| {
        theme::WORKSPACE_HEADER_HEIGHT.max(height + 1.)
    });
    container(
        row![
            header_controls(app, span, camera.is_some()),
            header(app, available),
        ]
        .align_y(Alignment::Center),
    )
    .center_y(height)
    .style(theme::surface)
    .into()
}

fn header(app: &App, camera: Option<[f32; 2]>) -> Element<'_, Message> {
    let is_settings = app.navigation == Navigation::Settings;
    let title = responsive(move |size| {
        let branches = !is_settings
            && app.module_enabled(ModuleId::Git)
            && (app.repository.is_some() || app.changes.status.has_activity());
        let mut group = Row::new().spacing(8).align_y(Alignment::Center);
        let width = if branches && app.changes.status.has_activity() {
            let activity = (size.width * 0.3).min(260.);
            group = group.push(
                container(super::header_repositories::operations::indicator(app))
                    .max_width(activity)
                    .clip(true),
            );
            (size.width - activity - 8.).max(0.)
        } else {
            size.width
        };
        let reserve = if branches {
            if app
                .repository
                .as_ref()
                .is_some_and(|set| set.repositories.len() > 1)
            {
                (width * 0.58).max(320.).min(width * 0.8)
            } else {
                (width * 0.42).min(theme::HEADER_REPOSITORY_WIDTH)
            }
        } else {
            0.
        };
        group = group.push(
            container(super::header_projects::title(app))
                .max_width((width - reserve).max(0.))
                .clip(true),
        );
        if branches {
            group = group.push(super::header_repositories::controls(app, reserve - 8.));
        }
        container(group)
            .clip(true)
            .center_y(theme::WORKSPACE_HEADER_HEIGHT)
            .width(Length::Fill)
            .into()
    })
    .height(theme::WORKSPACE_HEADER_HEIGHT);
    // Measure the Windows menus before dividing the remaining width between project and branches.
    let heading = Row::new().spacing(12).align_y(Alignment::Center);
    #[cfg(target_os = "windows")]
    let heading = heading.push(super::menu_bar::header_prefix(app));
    // Keep project and repository labels to the left of the camera.
    let mut heading = if let Some([width, _]) = camera {
        heading
            .push(
                container(title)
                    .width(width)
                    .clip(true)
                    .id("camera-header-title"),
            )
            .push(space().width(Length::Fill))
    } else {
        heading.push(title)
    };
    if !is_settings
        && !app
            .external_zone_modules(crate::domain::modules::Placement::Header)
            .is_empty()
    {
        let modules = external_module_panel::header_panel(app);
        heading = if let Some([_, right]) = camera {
            heading.push(
                container(modules)
                    .max_width((right - 220.).max(0.))
                    .clip(true),
            )
        } else {
            heading.push(modules)
        };
    }
    let action = if is_settings {
        icon_button(
            &app.i18n,
            Icon::Close,
            Key::BackToWorkspace,
            Message::Navigate(Navigation::Projects),
            false,
        )
    } else {
        icon_button(
            &app.i18n,
            Icon::Refresh,
            Key::RefreshGitRepositories,
            Message::RefreshGitRepositories,
            false,
        )
    };
    heading = heading.push(container(action).id("window-header-action"));
    if !is_settings {
        heading = heading.push(
            container(icon_button(
                &app.i18n,
                Icon::Settings,
                Key::Settings,
                Message::Navigate(Navigation::Settings),
                false,
            ))
            .id("nav-settings"),
        );
    }
    if app.workspace.preferences.spaces_sidebar_right {
        heading = heading.push(spaces_toggle(app));
    }
    if !is_settings && let Some(update) = crate::ui::updates::header_button(app) {
        heading = heading.push(update);
    }
    #[cfg(target_os = "windows")]
    let right_inset = theme::WINDOW_CAPTION_WIDTH + 12.;
    #[cfg(not(target_os = "windows"))]
    let right_inset = if !is_settings && app.module_enabled(ModuleId::Deployment) {
        theme::FILE_PANEL_TOOL_INSET
    } else {
        24.
    };
    mouse_area(
        container(heading)
            .center_y(theme::WORKSPACE_HEADER_HEIGHT)
            .width(Length::Fill)
            .padding(iced::Padding {
                left: 16.,
                right: right_inset,
                ..iced::Padding::ZERO
            })
            .style(theme::surface),
    )
    .on_press(Message::DragWindow)
    .on_double_click(Message::ToggleWindowMaximized)
    .into()
}

fn spaces_toggle(app: &App) -> Element<'_, Message> {
    let preferences = &app.workspace.preferences;
    container(icon_button(
        &app.i18n,
        if preferences.spaces_sidebar_right {
            Icon::SidebarRight
        } else {
            Icon::Sidebar
        },
        if preferences.show_spaces_sidebar {
            Key::HideSpacesSidebar
        } else {
            Key::ShowSpacesSidebar
        },
        Message::ToggleSpacesSidebar,
        preferences.show_spaces_sidebar,
    ))
    .id("toggle-spaces-sidebar")
    .into()
}

fn header_controls(app: &App, panel_span: f32, borderless: bool) -> Element<'_, Message> {
    let inset = if cfg!(target_os = "macos") && !borderless {
        theme::MACOS_WINDOW_CONTROLS_WIDTH * 100. / f32::from(app.workspace.preferences.window_zoom)
    } else {
        theme::FILE_PANEL_TOOL_INSET
    };
    #[cfg(target_os = "windows")]
    let panel_span = if app
        .repository
        .as_ref()
        .is_some_and(|set| set.repositories.len() > 1)
    {
        panel_span.min(120.)
    } else {
        panel_span
    };
    let mut controls = Row::new();
    let mut minimum = inset;
    if !app.workspace.preferences.spaces_sidebar_right {
        controls = controls.push(spaces_toggle(app));
        minimum += theme::WORKSPACE_HEADER_BUTTON_SIZE + 8.;
    }
    let controls = controls
        .push(space().width(Length::Fill))
        .push(
            vertical_divider()
                .id("workspace-header-separator")
                .height(22),
        )
        .align_y(Alignment::Center);
    mouse_area(
        container(controls)
            .id("window-header-drag-area")
            .width(panel_span.max(minimum))
            .center_y(theme::WORKSPACE_HEADER_HEIGHT)
            .padding(iced::Padding::ZERO.left(inset)),
    )
    .on_press(Message::DragWindow)
    .on_double_click(Message::ToggleWindowMaximized)
    .into()
}

fn footer(app: &App) -> Element<'_, Message> {
    use crate::ui::focus::{self, KeyboardButton};
    let path = app.footer_path().map(|path| path.to_string_lossy());
    let label = path
        .as_deref()
        .map(|value| short_path(value, 100))
        .unwrap_or_else(|| app.i18n.text(Key::LocalWorkspace));
    let control = container(
        button(
            text(label)
                .size(12)
                .style(theme::FAINT.text())
                .wrapping(text::Wrapping::None),
        )
        .padding([4, 8])
        .style(theme::action(false))
        .keyboard_action("footer-copy-path", path.as_ref().map(|_| Message::CopyPath)),
    )
    .id("footer-path")
    .clip(true);
    let path: Element<'_, Message> = match path {
        Some(value) => tooltip::copy(
            control,
            &app.i18n,
            Key::CopyPath,
            value,
            app.footer_path_was_copied(),
            tooltip::Position::Top,
        )
        .into(),
        None => control.into(),
    };
    let mut content = row![container(focus::panel(path)).width(Length::Fill)].spacing(16);
    if let Some(activity) = git::activity(app) {
        content = content.push(activity);
    }
    if app.modules.deployment.activity_visible {
        content = content.push(
            crate::modules::deployment::activity(&app.modules.deployment, &app.i18n)
                .map(crate::app::modules::deployment_message),
        );
    }
    container(content.align_y(Alignment::Center))
        .padding([6, 16])
        .into()
}

fn selection_count(app: &App, count: usize) -> String {
    let mut args = FluentArgs::new();
    args.set("count", count as i64);
    app.i18n.format(Key::ProjectsSelected, &args)
}

fn sidebar(app: &App) -> Element<'_, Message> {
    use crate::ui::focus::{self, KeyboardButton};
    const SIDE_INSET: f32 = 12.;

    let tooltip_side = if app.workspace.preferences.spaces_sidebar_right {
        tooltip::Position::Left
    } else {
        tooltip::Position::Right
    };
    let title = app
        .project_selection
        .as_ref()
        .map(|set| selection_count(app, set.len()))
        .unwrap_or_else(|| {
            app.i18n.text(if app.show_all_projects {
                Key::AllProjects
            } else {
                Key::Spaces
            })
        });
    let action = |id: &'static str, icon, key, message: Option<Message>, selected| {
        let size = if icon == Icon::Plus {
            IconButton::Inline(theme::SPACE_ACTION_SIZE)
        } else {
            IconButton::Compact
        };
        tooltip::view(
            container(
                size.button(icon, message.clone(), selected)
                    .keyboard_action(format!("spaces-action-{id}"), message),
            )
            .id(id),
            text(app.i18n.text(key)).size(12),
            tooltip::Position::Bottom,
        )
    };
    let can_edit = app.loaded && !app.picking;
    let has_spaces = !app.workspace.spaces.is_empty();
    let navigation = container(
        row![
            container(ellipsis::text_with_font(title, 14., theme::semibold()))
                .style(|theme| container::Style::default().color(theme::MUTED.resolve(theme)))
                .id("spaces-heading")
                .width(Length::Fill),
            action(
                "toggle-all-projects",
                Icon::List,
                if app.show_all_projects {
                    Key::Spaces
                } else {
                    Key::AllProjects
                },
                can_edit.then_some(Message::ToggleAllProjects),
                app.show_all_projects,
            ),
            action(
                "collapse-all-spaces",
                Icon::CollapseLines,
                Key::CollapseAllSpaces,
                (can_edit
                    && has_spaces
                    && (app.show_all_projects
                        || app.workspace.spaces.iter().any(|space| !space.collapsed)))
                .then_some(Message::SetAllSpacesCollapsed(true)),
                false,
            ),
            action(
                "expand-all-spaces",
                Icon::ExpandLines,
                Key::ExpandAllSpaces,
                (can_edit
                    && has_spaces
                    && (app.show_all_projects
                        || app.workspace.spaces.iter().any(|space| space.collapsed)))
                .then_some(Message::SetAllSpacesCollapsed(false)),
                false,
            ),
            action(
                "new-space",
                Icon::Plus,
                Key::NewSpace,
                can_edit.then_some(Message::Space(spaces::Message::New)),
                false,
            ),
        ]
        .align_y(Alignment::Center)
        .spacing(3)
        .height(28),
    )
    .padding(iced::padding::left(8).right(SIDE_INSET).vertical(4));
    let (browser, id) = if app.show_all_projects {
        (all_projects(app), "all-projects-browser")
    } else {
        (space_groups(app, tooltip_side), "project-browser")
    };
    let browser = context_menu::window_anchor(
        scrollable(container(browser).padding(iced::padding::right(SIDE_INSET)))
            .id(id)
            .width(Length::Fill)
            .spacing(theme::SIDEBAR_SCROLL_GAP)
            .style(theme::scroll)
            .height(Length::Fill)
            .into(),
        |message, point| match message {
            Message::SpaceMenu(space, _) => Message::SpaceMenu(space, point),
            Message::ProjectMenu(space, path, _) => Message::ProjectMenu(space, path, point),
            message => message,
        },
    );
    let browser = context_menu::fallback(browser, |point| {
        Message::Space(spaces::Message::SidebarMenu(Some(point)))
    });
    let empty = if app.show_all_projects {
        app.workspace
            .spaces
            .iter()
            .all(|space| space.projects.is_empty())
    } else {
        app.workspace.spaces.is_empty()
    };
    let navigation = if empty {
        focus::panel(navigation)
    } else {
        navigation.into()
    };
    let sidebar = focus::form(
        column![
            context_menu::trigger(focus::inline_strip(navigation), |point| Message::Space(
                spaces::Message::SidebarMenu(Some(point))
            )),
            space().height(8),
            focus::file_list(browser, false)
        ]
        .into(),
    );
    container(sidebar)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(iced::Padding {
            top: 8.,
            right: 0.,
            bottom: 12.,
            left: SIDE_INSET,
        })
        .style(theme::sidebar)
        .into()
}

fn can_reorder_projects(app: &App) -> bool {
    !app.picking
        && app.space_draft.is_none()
        && app.project_add.is_none()
        && app.auth_dialog.is_none()
        && !app.modules.git.git_actions.has_dialog()
}

fn all_projects(app: &App) -> Element<'_, Message> {
    let projects = app.workspace.all_projects();
    if projects.is_empty() {
        return container(
            text(app.i18n.text(Key::NoProjects))
                .size(13)
                .style(theme::MUTED.text()),
        )
        .padding([12, 8])
        .into();
    }
    let pinned = projects
        .iter()
        .take_while(|&&(space, project)| app.workspace.spaces[space].projects[project].pinned)
        .count();
    let section = |entries: &[(usize, usize)], start, action_width| -> Element<'_, Message> {
        let rows = Column::with_children(
            entries
                .iter()
                .map(|&(space, project)| project_entry(app, space, project)),
        )
        .spacing(2)
        .width(Length::Fill);
        if can_reorder_projects(app) && entries.len() > 1 {
            reorder::column(
                rows,
                action_width,
                move |from, to| {
                    Message::Space(spaces::Message::MoveInAllProjects(start + from, start + to))
                },
                |offset| Message::Space(spaces::Message::ScrollSpaces(offset)),
            )
        } else {
            rows.into()
        }
    };
    column![
        section(&projects[..pinned], 0, theme::SPACE_ACTION_SIZE),
        section(&projects[pinned..], pinned, 0.)
    ]
    .spacing(if pinned > 0 && pinned < projects.len() {
        6
    } else {
        0
    })
    .width(Length::Fill)
    .into()
}

fn space_groups(app: &App, tooltip_side: tooltip::Position) -> Element<'_, Message> {
    let pinned: Vec<_> = app
        .workspace
        .all_projects()
        .into_iter()
        .take_while(|&(space, project)| app.workspace.spaces[space].projects[project].pinned)
        .collect();
    let mut groups = Column::new().spacing(3).width(Length::Fill);
    let has_pinned = !pinned.is_empty();
    let mut visible_projects = Vec::new();
    if has_pinned {
        let projects = Column::with_children(
            pinned
                .iter()
                .map(|&(space, project)| project_entry(app, space, project)),
        )
        .spacing(2)
        .width(Length::Fill);
        groups = groups.push(projects.padding(iced::padding::bottom(5)));
        visible_projects.push(pinned);
    }
    let animate_actions = app.animations_enabled();
    let now = Instant::now();
    for (space_index, group) in app.workspace.spaces.iter().enumerate() {
        let collapsed = group.collapsed;
        let slide = app.space_projects_slide(space_index, now);
        let mut group_body = Column::new().spacing(2).width(Length::Fill);
        let count = group
            .projects
            .iter()
            .filter(|project| !project.pinned)
            .count();
        let heading = button(
            row![
                container(
                    text(short(&group.name, 22))
                        .size(13)
                        .font(theme::semibold())
                        .wrapping(text::Wrapping::None)
                )
                .id(format!("space-name-{space_index}"))
                .width(Length::Fill),
                container(text(count).size(12).style(theme::FAINT.text()))
                    .id(format!("space-project-count-{space_index}")),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
            .height(26),
        )
        .padding([0, 8])
        .width(Length::Fill)
        .on_press(Message::ToggleSpace(space_index))
        .style(theme::action(false));
        let settings = tooltip::view(
            container(IconButton::Inline(theme::SPACE_ACTION_SIZE).button(
                Icon::Settings,
                (!app.picking).then_some(Message::Space(spaces::Message::Edit(space_index))),
                false,
            ))
            .id(format!("edit-space-{space_index}")),
            text(app.i18n.text(Key::EditSpace)).size(12),
            tooltip_side,
        );
        let chevron = button(container(file_icons::chevron(!collapsed)).center_y(26))
            .padding([0, 6])
            .on_press(Message::ToggleSpace(space_index))
            .style(theme::action(false));
        let chevron = container(chevron).id(format!("space-chevron-{space_index}"));
        let heading = crate::ui::focus::tree_row(
            format!("space:{space_index}"),
            container(hover_action::sides(
                heading,
                chevron,
                settings,
                animate_actions,
            ))
            .id(format!("space-group-{space_index}"))
            .padding([1, 0])
            .width(Length::Fill)
            .style(theme::space_heading),
            Message::ToggleSpace(space_index),
            0,
            Some(!collapsed),
            Some(Message::ToggleSpace(space_index)),
        );
        group_body = group_body.push(context_menu::trigger(
            reorderable_row(app, heading, space_index, None),
            move |point| Message::SpaceMenu(space_index, point),
        ));
        if slide.is_none() && collapsed {
            visible_projects.push(Vec::new());
            groups = groups.push(group_body);
            continue;
        }
        let visible: Vec<_> = group
            .projects
            .iter()
            .enumerate()
            .filter_map(|(index, project)| (!project.pinned).then_some((space_index, index)))
            .collect();
        let mut content: Vec<Element<'_, Message>> = Vec::new();
        if !visible.is_empty() {
            content.push(
                Column::with_children(visible.iter().enumerate().map(
                    |(index, &(space, project))| {
                        space_project_entry(app, space, project, index + 1 == visible.len())
                    },
                ))
                .width(Length::Fill)
                .into(),
            );
        }
        let selected = matches!(app.space_menu, Some((index, spaces::Menu::AddProject { parent: None, .. })) if index == space_index);
        let open = Message::ProjectAdd(crate::app::project_add::Message::Open(Some(space_index)));
        let control = button(
            row![
                icon(Icon::Plus, theme::MUTED),
                text(app.i18n.text(Key::AddProject))
                    .size(12)
                    .width(Length::Fill),
                sized_icon(Icon::Right, theme::MUTED, 12.),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .on_press_maybe((!app.picking).then_some(open))
        .style(theme::action(selected))
        .padding(
            iced::padding::left(theme::SPACE_PROJECT_INDENT + 9.)
                .right(9.)
                .vertical(4.),
        )
        .width(Length::Fill);
        let add = mouse_area(container(control).id(spaces::add_project_id(space_index, false)));
        let add = if !app.picking
            && app
                .space_menu
                .is_none_or(|(_, menu)| menu.parent().is_none())
            && app.project_menu.is_none()
            && app.files.menu.is_none()
        {
            add.on_enter(Message::OpenSpaceAddMenu(space_index))
        } else {
            add
        };
        content.push(add.into());
        if let Some(progress) = slide {
            visible_projects.push(Vec::new());
            if progress > 0. {
                group_body = group_body.push(panel_slide::reveal(
                    Column::with_children(content)
                        .spacing(2)
                        .width(Length::Fill),
                    progress,
                ));
            }
        } else {
            visible_projects.push(visible);
            group_body = group_body.extend(content);
        }
        groups = groups.push(group_body);
    }
    if app.workspace.spaces.is_empty() {
        container(
            text(app.i18n.text(Key::NoSpaces))
                .size(13)
                .style(theme::MUTED.text()),
        )
        .id("spaces-empty-message")
        .padding([12, 8])
        .into()
    } else if !can_reorder_projects(app) {
        groups.into()
    } else {
        reorder::groups(
            groups,
            visible_projects.iter().map(Vec::len).collect(),
            has_pinned,
            |from, to| Message::Space(spaces::Message::MoveSpace(from, to)),
            move |group, row, destination, slot| {
                let (source, project) = *visible_projects.get(group)?.get(row)?;
                let target = destination.checked_sub(usize::from(has_pinned))?;
                if group == destination {
                    let slot = slot?;
                    let (_, to) = *visible_projects.get(group)?.get(slot)?;
                    return Some(Message::Space(spaces::Message::MoveProject(
                        Some(source),
                        project,
                        to,
                    )));
                }
                let path = &app
                    .workspace
                    .spaces
                    .get(source)?
                    .projects
                    .get(project)?
                    .directory;
                let before = slot
                    .and_then(|slot| visible_projects.get(destination)?.get(slot))
                    .and_then(|&(_, index)| app.workspace.spaces[target].projects.get(index))
                    .map(|project| project.directory.clone());
                let selection = app.project_selection_for(source, path);
                selection
                    .destinations(&app.workspace)
                    .contains(&target)
                    .then(|| {
                        Message::Space(spaces::Message::DropProject {
                            source,
                            path: path.clone(),
                            target,
                            before,
                        })
                    })
            },
            |offset| Message::Space(spaces::Message::ScrollSpaces(offset)),
        )
    }
}

fn workspace_panes(app: &App) -> Element<'_, Message> {
    let animated = app.animated_bottom_panes();
    let state = animated.map_or(&app.panes, |(panes, _)| panes);
    let panes = pane_grid(state, |_, panel, _| {
        let content: Element<'_, Message> = match panel {
            Panel::Workspace => responsive(move |size| deployment_content(app, size.width)).into(),
            Panel::Module(id) => {
                let content = container(crate::ui::modules::panel(app, *id))
                    .width(Length::Fill)
                    .height(Length::Fill);
                let progress = animated.map_or(1., |(_, progress)| progress);
                container(panel_slide::bottom_pane(
                    container(content).id("module-slide-content"),
                    progress,
                ))
                .id("module-slide-viewport")
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
            }
        };
        pane_grid::Content::new(
            container(content)
                .width(Length::Fill)
                .height(Length::Fill)
                .style(theme::surface),
        )
    })
    .spacing(1)
    .style(theme::panes);
    let panes = if let Some((_, progress)) = animated {
        panes.min_size(50. * progress)
    } else {
        let panes = panes.on_resize(6, Message::Resize);
        if app.module_open(ModuleId::Git) || app.module_open(ModuleId::Pipelines) {
            panes.on_click(Message::PaneClicked)
        } else {
            panes
        }
    };
    container(panes)
        .style(theme::separator)
        .height(Length::Fill)
        .width(Length::Fill)
        .into()
}

fn external_zone(
    app: &App,
    placement: Placement,
    slot: Slot,
    edge: Edge,
    size: f32,
) -> Element<'_, Message> {
    let progress = app.panel_progress(slot);
    let panel = panel_slide::viewport(
        external_module_panel::zone_panel(app, placement),
        edge,
        size,
        size * progress,
    );
    match edge {
        Edge::Left => row![panel, container(vertical_divider()).width(progress)].into(),
        Edge::Right => row![container(vertical_divider()).width(progress), panel].into(),
        Edge::Top => column![panel, container(divider()).height(progress)].into(),
        Edge::Bottom => column![container(divider()).height(progress), panel].into(),
    }
}

fn deployment_content(app: &App, width: f32) -> Element<'_, Message> {
    use crate::{app::modules::deployment_message, modules::deployment::Event};
    let enabled = app.module_enabled(ModuleId::Deployment);
    let toolbar_width = if enabled {
        theme::FILE_PANEL_TOOLBAR_WIDTH + 1.
    } else {
        0.
    };
    let right_span = (EXTERNAL_ZONE_WIDTH + 1.) * app.panel_progress(Slot::Right);
    let maximum = (width - toolbar_width - right_span - 400.).clamp(220., 640.);
    let panel_width = app
        .workspace
        .preferences
        .deployment_panel_width
        .clamp(220., maximum);
    let visible = app.module_open(ModuleId::Deployment);
    let slide_width = panel_width * app.panel_progress(Slot::Deployment);
    let reserved = toolbar_width + slide_width + right_span;
    let tools = container(tooltip::view(
        container(IconButton::Inline(theme::FILE_PANEL_TOOL_SIZE).button(
            Icon::Server,
            Some(deployment_message(Event::Toggle)),
            visible,
        ))
        .id("deployment-toggle"),
        text(app.i18n.text(Key::Deployment)).size(12),
        tooltip::Position::Left,
    ))
    .padding(theme::FILE_PANEL_TOOL_INSET)
    .height(Length::Fill)
    .style(theme::sidebar);
    let mut body = row![
        container(project_content(app, (width - reserved).max(0.)))
            .width(Length::Fill)
            .height(Length::Fill),
        container(vertical_divider()).width(f32::from(enabled)),
        panel_slide::viewport(
            container(crate::ui::modules::panel(app, ModuleId::Deployment)).id("deployment-panel"),
            Edge::Right,
            panel_width,
            slide_width,
        )
        .id("deployment-slide-viewport"),
        external_zone(
            app,
            Placement::Right,
            Slot::Right,
            Edge::Right,
            EXTERNAL_ZONE_WIDTH
        ),
    ];
    if enabled {
        body = body.push(tools);
    }
    resize::right(
        body.width(Length::Fill).height(Length::Fill).into(),
        (visible && !app.panel_moving(Slot::Deployment)).then_some(panel_width),
        reserved,
        220. ..=maximum,
        |width, finished| deployment_message(Event::Resize(width, finished)),
    )
}

fn project_content(app: &App, width: f32) -> Element<'_, Message> {
    use crate::domain::workspace::FilePanel;
    if app.workspace.directory().is_none() {
        return preview(app);
    }
    let maximum =
        (width - 1. - theme::SOURCE_MIN_WIDTH).clamp(1., Preferences::MAX_FILE_PANEL_WIDTH);
    let minimum = Preferences::MIN_FILE_PANEL_WIDTH.min(maximum);
    let panel_width = app
        .workspace
        .preferences
        .file_panel_width
        .clamp(minimum, maximum);
    let (file_panel, progress, moving) = app.file_panel_slide();
    let files: Element<'_, Message> = if file_panel == FilePanel::Project {
        let panes = pane_grid(&app.outline.dock.panes, |_, panel, _| {
            pane_grid::Content::new(file_panel_content(app, *panel, panel_width))
        })
        .spacing(1)
        .min_size(85.)
        .style(theme::panes)
        .on_resize(6, |event| {
            Message::Outline(crate::app::outline::Event::Resize(event))
        });
        container(panes)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(theme::separator)
            .into()
    } else {
        file_panel_content(app, file_panel, panel_width)
    };
    let files = container(files)
        .id("project-files-panel")
        .width(Length::Fill)
        .height(Length::Fill)
        .style(theme::surface);
    let files = panel_slide::file_panel(
        files,
        app.file_panel_visible && file_panel == app.file_panel,
    );
    // Keep the preview in the same child slot when the file panel is hidden.
    let file_divider = container(container(vertical_divider()).width(progress)).width(1.);
    resize::horizontal(
        Row::from_vec(vec![
            panel_slide::viewport(files, Edge::Left, panel_width, panel_width * progress)
                .id("file-panel-slide-viewport")
                .into(),
            file_divider.id("file-panel-divider").into(),
            container(preview(app))
                .id("source-preview")
                .width(Length::Fill)
                .height(Length::Fill)
                .into(),
        ])
        .width(Length::Fill)
        .height(Length::Fill)
        .into(),
        (app.file_panel_visible && !moving).then_some(panel_width),
        panel_width * progress,
        minimum..=maximum,
        Message::ResizeFilePanel,
    )
}

fn file_panel_content(
    app: &App,
    file_panel: crate::domain::workspace::FilePanel,
    panel_width: f32,
) -> Element<'_, Message> {
    use crate::domain::workspace::FilePanel;
    let lower = matches!(file_panel, FilePanel::Structure | FilePanel::Bookmarks);
    let content: Element<'_, Message> = match file_panel {
        FilePanel::Project => {
            let root = app.workspace.directory().unwrap();
            let width = app
                .tree
                .get(root)
                .into_iter()
                .flatten()
                .map(|entry| tree_width(app, &entry.path, 0))
                .fold(panel_width - 2. * theme::FILE_PANEL_CONTENT_INSET, f32::max);
            file_tree(app, root, 0, Column::new()).width(width).into()
        }
        FilePanel::Changes => {
            super::working_changes::view(app, panel_width - 2. * theme::FILE_PANEL_CONTENT_INSET)
        }
        FilePanel::Structure | FilePanel::Bookmarks => container(outline::view(app, file_panel))
            .width((panel_width - 2. * theme::FILE_PANEL_CONTENT_INSET).max(1.))
            .into(),
        FilePanel::Problems => container(super::problems::view(app))
            .width((panel_width - 2. * theme::FILE_PANEL_CONTENT_INSET).max(1.))
            .into(),
        FilePanel::Dependencies => container(super::dependencies::view(app))
            .width((panel_width - 2. * theme::FILE_PANEL_CONTENT_INSET).max(1.))
            .into(),
    };
    let title = app.i18n.text(match file_panel {
        FilePanel::Project => Key::ProjectFiles,
        FilePanel::Structure => Key::Structure,
        FilePanel::Bookmarks => Key::Bookmarks,
        FilePanel::Problems => Key::Problems,
        FilePanel::Dependencies => Key::Dependencies,
        FilePanel::Changes => Key::WorkingChanges,
    });
    use crate::app::files::Event as Files;
    let mut heading = row![
        container(
            text(title)
                .size(13)
                .font(theme::semibold())
                .wrapping(text::Wrapping::None)
        )
        .id(if lower {
            "outline-title"
        } else {
            "file-panel-title"
        })
        .width(Length::Fill)
    ]
    .align_y(Alignment::Center);
    if lower {
        heading = heading.push(outline::controls(app, file_panel));
    }
    if file_panel == FilePanel::Dependencies {
        heading = heading.push(crate::ui::focus::panel(
            IconButton::Inline(26.).keyboard_view(
                "dependency-refresh",
                &app.i18n,
                Icon::Refresh,
                Key::Refresh,
                Some(Message::Dependencies(
                    crate::app::dependencies::Event::Refresh,
                )),
            ),
        ));
    }
    if file_panel == FilePanel::Project
        && let Some(root) = app.workspace.directory()
    {
        use crate::ui::focus;
        let select = IconButton::Inline(26.).keyboard_view(
            "project-locate",
            &app.i18n,
            Icon::Locate,
            Key::SelectOpenedFile,
            app.tree_target()
                .map(|_| Message::Files(Files::RevealOpened)),
        );
        let more = focus::menu_trigger(
            "project-behavior",
            container(icon(Icon::More, theme::MUTED)).padding(3),
            |point| Message::Files(Files::BehaviorMenu(Some(point))),
        );
        let controls = focus::inline_strip(
            row![
                select,
                tooltip::view(
                    more,
                    text(app.i18n.text(Key::TreeBehavior)).size(12),
                    tooltip::Position::Bottom,
                )
            ]
            .align_y(Alignment::Center),
        );
        let controls = context_menu::trigger(controls, move |point| {
            Message::Files(Files::OpenMenu(root.clone(), point))
        });
        let empty =
            app.tree.get(root).is_none_or(Vec::is_empty) && !app.files.errors.contains_key(root);
        heading = heading.push(if empty {
            focus::panel(controls)
        } else {
            controls
        });
    }
    let mut files = column![
        container(heading)
            .id(if lower {
                "outline-header"
            } else {
                "file-panel-header"
            })
            .height(theme::FILE_PANEL_HEADER_HEIGHT)
            .width(Length::Fill)
            .padding([0., theme::FILE_PANEL_CONTENT_INSET])
            .clip(true)
            .align_y(Alignment::Center),
        divider(),
    ];
    if file_panel == FilePanel::Changes {
        files = files
            .push(super::working_changes::toolbar(app, panel_width))
            .push(divider());
    }
    let browser = scrollable(container(content).padding(theme::FILE_PANEL_CONTENT_INSET))
        .id(if lower {
            "outline-browser"
        } else {
            "project-files-browser"
        })
        .width(Length::Fill)
        .direction(scrollable::Direction::Both {
            vertical: scrollable::Scrollbar::default(),
            horizontal: scrollable::Scrollbar::default(),
        })
        .style(theme::scroll)
        .height(Length::Fill);
    let browser = if file_panel == FilePanel::Project
        && let Some(root) = app.workspace.directory()
    {
        let tree = context_menu::fallback(browser, |point| {
            Message::Files(Files::OpenMenu(root.clone(), point))
        });
        crate::ui::focus::tree(context_menu::window_anchor(
            tree,
            |message, point| match message {
                Message::Files(Files::OpenMenu(path, _)) => {
                    Message::Files(Files::OpenMenu(path, point))
                }
                message => message,
            },
        ))
    } else if file_panel == FilePanel::Changes {
        crate::ui::focus::tree(browser.into())
    } else if file_panel == FilePanel::Dependencies {
        crate::ui::focus::filtered_list(browser, "dependency-search")
    } else if lower {
        crate::ui::focus::filtered_list(browser, "outline-filter")
    } else if file_panel == FilePanel::Problems {
        crate::ui::focus::filtered_list(browser, "problem-filter")
    } else {
        browser.into()
    };
    let mut files = files.push(browser);
    if file_panel == FilePanel::Changes {
        files = files
            .push(divider())
            .push(super::working_changes::footer(app, panel_width));
    }
    let files: Element<'_, Message> = if file_panel == FilePanel::Changes {
        crate::ui::focus::retain_rows(files, Some("commit-RefreshWorkingChanges"))
    } else if file_panel == FilePanel::Project {
        crate::ui::focus::form(crate::ui::focus::retain_rows(
            files,
            Some("project-behavior"),
        ))
    } else {
        files.into()
    };
    container(files)
        .width(Length::Fill)
        .height(Length::Fill)
        .clip(true)
        .style(theme::surface)
        .into()
}

fn space_project_entry(
    app: &App,
    space: usize,
    project: usize,
    last: bool,
) -> Element<'_, Message> {
    let branch = ProjectBranch { last };
    widget::stack![
        container(project_entry(app, space, project))
            .padding(iced::padding::left(theme::SPACE_PROJECT_INDENT).bottom(branch.gap())),
        container(
            canvas(branch)
                .width(theme::SPACE_PROJECT_INDENT)
                .height(Length::Fill)
        )
        .id(format!("space-project-branch-{space}-{project}")),
    ]
    .into()
}

struct ProjectBranch {
    last: bool,
}

impl ProjectBranch {
    fn gap(&self) -> f32 {
        if self.last { 0. } else { SPACE_PROJECT_ROW_GAP }
    }
}

impl canvas::Program<Message, Theme, Renderer> for ProjectBranch {
    type State = ();

    fn draw(
        &self,
        _: &Self::State,
        renderer: &Renderer,
        theme: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let color = theme::LINE.resolve(theme);
        let stem = bounds.width / 2.;
        let elbow = ((bounds.height - self.gap()) / 2.).floor();
        let stem_height = if self.last { elbow + 1. } else { bounds.height };
        frame.fill_rectangle(Point::new(stem, 0.), Size::new(1., stem_height), color);
        frame.fill_rectangle(Point::new(stem, elbow), Size::new(stem - 2., 1.), color);
        vec![frame.into_geometry()]
    }
}

fn reorderable_row<'a>(
    app: &'a App,
    row: Element<'a, Message>,
    space: usize,
    project: Option<usize>,
) -> Element<'a, Message> {
    reorder::keyboard_row(&app.workspace.preferences.shortcuts, row, move |down| {
        can_reorder_projects(app).then_some(Message::Space(spaces::Message::ReorderRow(
            space, project, down,
        )))
    })
}

fn project_entry(app: &App, space_index: usize, project_index: usize) -> Element<'_, Message> {
    let group = &app.workspace.spaces[space_index];
    let project = &group.projects[project_index];
    let active = app.workspace.selected_space == Some(space_index)
        && app.workspace.selected_project == Some(project_index);
    let marked = app
        .project_selection
        .as_ref()
        .map(|set| set.contains(space_index, &project.directory));
    let title: Element<'_, Message> = if app.show_all_projects || project.pinned {
        row![
            container(ellipsis::compact_text(project.name.as_str(), 13.))
                .id(format!("space-project-name-{space_index}-{project_index}"))
                .max_width(96),
            text("•").size(11).style(theme::FAINT.text()),
            container(ellipsis::text(group.name.as_str(), 11.))
                .style(|theme| container::Style::default().color(theme::MUTED.resolve(theme))),
        ]
        .spacing(4)
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .into()
    } else {
        column![
            container(text(short(&project.name, 20)).size(13))
                .id(format!("space-project-name-{space_index}-{project_index}"))
        ]
        .width(Length::Fill)
        .into()
    };
    let mut contents = Row::new().spacing(7).align_y(Alignment::Center);
    if marked == Some(true) {
        contents = contents.push(icon(Icon::Check, theme::BLUE));
    }
    contents = contents.push(title);
    if app.project_has_changes(&project.directory) {
        contents = contents.push(tooltip::view(
            container(sized_icon(
                Icon::Changes,
                theme::GREEN,
                theme::PROJECT_STATUS_ICON_SIZE,
            ))
            .id(format!("project-changes-{space_index}-{project_index}")),
            text(app.i18n.text(Key::WorkingChanges)).size(12),
            tooltip::Position::Right,
        ));
    }
    let entry = tooltip::view(
        button(contents)
            .padding([5, 9])
            .width(Length::Fill)
            .style(theme::action(marked.unwrap_or(active)))
            .on_press(if app.project_modifiers.command() {
                Message::ToggleProjectSelection(space_index, project.directory.clone())
            } else {
                Message::SelectProject(space_index, project_index)
            }),
        text(project.directory.to_string_lossy().into_owned()).size(12),
        tooltip::Position::Right,
    );
    let entry: Element<'_, Message> = if project.pinned {
        let pin = tooltip::view(
            container(IconButton::Inline(theme::SPACE_ACTION_SIZE).button(
                Icon::PinFilled,
                (!app.picking).then(|| {
                    Message::SetProjectPinned(space_index, project.directory.clone(), false)
                }),
                false,
            ))
            .id(format!("unpin-project-{space_index}-{project_index}")),
            text(app.i18n.text(Key::UnpinProject)).size(12),
            tooltip::Position::Right,
        );
        row![entry, pin].align_y(Alignment::Center).into()
    } else {
        entry.into()
    };
    let entry = container(entry)
        .width(Length::Fill)
        .id(if app.show_all_projects {
            format!("all-project-{space_index}-{project_index}")
        } else {
            format!("space-project-{space_index}-{project_index}")
        });
    let path = project.directory.clone();
    let entry = crate::ui::focus::tree_row(
        format!("space:{space_index}:project:{project_index}"),
        entry,
        Message::SelectProject(space_index, project_index),
        usize::from(!app.show_all_projects && !project.pinned),
        None,
        Some(Message::ToggleProjectSelection(space_index, path.clone())),
    );
    let entry = reorderable_row(app, entry, space_index, Some(project_index));
    context_menu::trigger(entry, move |point| {
        Message::ProjectMenu(space_index, path.clone(), point)
    })
}

fn spaces_sidebar_menu<'a>(app: &'a App, base: Element<'a, Message>) -> Element<'a, Message> {
    let layers = widget::stack![base];
    let Some(point) = app.spaces_sidebar_menu else {
        return layers.into();
    };
    layers
        .push(context_menu::overlay(
            space().width(Length::Fill).height(Length::Fill).into(),
            point,
            iced::Size::new(232., 108.),
            move || {
                let switch = if app.show_all_projects {
                    Key::Spaces
                } else {
                    Key::AllProjects
                };
                let item =
                    |key, message| context_menu::action(key, app.i18n.text(key)).on_press(message);
                column![
                    container(item(switch, Message::ToggleAllProjects)).id("spaces-menu-switch"),
                    container(item(Key::NewSpace, Message::Space(spaces::Message::New)))
                        .id("spaces-menu-new"),
                    container(item(
                        Key::SpaceArchive,
                        Message::Space(spaces::Message::OpenArchive)
                    ))
                    .id("spaces-menu-archive"),
                ]
                .into()
            },
            Message::Space(spaces::Message::SidebarMenu(None)),
        ))
        .into()
}

fn project_menu<'a>(app: &'a App, base: Element<'a, Message>) -> Element<'a, Message> {
    let base = space_menu(app, base);
    let layers = widget::stack![base];
    let Some((source, path, point)) = &app.project_menu else {
        return layers.into();
    };
    let Some(project) = app.workspace.spaces.get(*source).and_then(|space| {
        space
            .projects
            .iter()
            .find(|project| &project.directory == path)
    }) else {
        return layers.into();
    };
    use spaces::ProjectMenuPage;
    let Some(selection) = app.project_menu_selection() else {
        return layers.into();
    };
    let count = selection.len();
    let destinations = selection.destinations(&app.workspace);
    let can_edit = !app.modules.git.git_actions.pending && !app.picking;
    let has_destinations = !destinations.is_empty();
    let anchor = match app.project_menu_page {
        ProjectMenuPage::Destinations(anchor) => anchor,
        _ => None,
    };
    let parent = context_menu::overlay(
        space().width(Length::Fill).height(Length::Fill).into(),
        *point,
        iced::Size::new(252. + context_menu::ICON_COLUMN_WIDTH, 240.),
        move || {
            let item =
                |key, message| context_menu::action(key, app.i18n.text(key)).on_press(message);
            let transfer = || -> Element<'_, Message> {
                let open = (can_edit && has_destinations).then_some(Message::ProjectMenuPage(
                    ProjectMenuPage::Destinations(None),
                ));
                let control = context_menu::branch(
                    "project-move-spaces".into(),
                    Key::ProjectMoveToSpace,
                    app.i18n.text(Key::ProjectMoveToSpace),
                    anchor.is_some(),
                    open.clone(),
                    open,
                );
                if !has_destinations {
                    tooltip::view(
                        control,
                        text(app.i18n.text(Key::NoProjectDestination)).size(12),
                        tooltip::Position::Right,
                    )
                    .into()
                } else {
                    control
                }
            };
            if count > 1 {
                let mut items = column![
                    container(
                        text(selection_count(app, count))
                            .size(12)
                            .style(theme::MUTED.text())
                    )
                    .padding([4, 8]),
                    context_menu::separator()
                ];
                let confirm = app.project_menu_page == ProjectMenuPage::ConfirmRemoval;
                let confirmation =
                    app.confirmation(crate::domain::confirmation::Kind::RemoveProjects);
                if confirm {
                    items = items
                        .push(
                            container(text(app.i18n.text(Key::RemoveProjectsHint)).size(13))
                                .padding([6, 8]),
                        )
                        .push(container(confirmation.checkbox(&app.i18n, can_edit)).padding([4, 8]))
                        .push(item(
                            Key::Cancel,
                            Message::ProjectMenuPage(ProjectMenuPage::Actions),
                        ));
                } else {
                    items = items.push(transfer());
                }
                let remove = if confirm {
                    confirmation.accept(Message::RemoveProjectFromSpace)
                } else {
                    Message::ProjectMenuPage(ProjectMenuPage::ConfirmRemoval)
                };
                return items
                    .push(
                        container(
                            context_menu::action(
                                Key::RemoveSelectedProjects,
                                app.i18n.text(Key::RemoveSelectedProjects),
                            )
                            .on_press_maybe(can_edit.then_some(remove)),
                        )
                        .id("remove-selected-projects"),
                    )
                    .into();
            }
            let items = column![
                container(item(
                    if project.pinned {
                        Key::UnpinProject
                    } else {
                        Key::PinProject
                    },
                    Message::SetProjectPinned(*source, path.clone(), !project.pinned),
                ))
                .id("toggle-project-pin"),
                item(Key::ProjectOpenFolder, Message::ProjectFolder(false)),
                item(Key::CopyPath, Message::ProjectFolder(true)),
            ];
            items
                .push(transfer())
                .push(crate::ui::explain::submenu(
                    &app.i18n,
                    crate::domain::explain::Target::Project(project.name.clone(), path.clone()),
                    crate::ui::explain::choose,
                ))
                .push(context_menu::separator())
                .push(
                    container(
                        context_menu::action(
                            Key::RemoveProjectFromSpace,
                            app.i18n.text(Key::RemoveProjectFromSpace),
                        )
                        .on_press_maybe(can_edit.then_some(Message::RemoveProjectFromSpace)),
                    )
                    .id("remove-project-from-space"),
                )
                .push(
                    container(
                        context_menu::action(
                            Key::ArchiveProject,
                            app.i18n.text(Key::ArchiveProject),
                        )
                        .on_press_maybe(can_edit.then(|| {
                            Message::Space(spaces::Message::ArchiveProject(*source, path.clone()))
                        })),
                    )
                    .id("project-menu-archive"),
                )
                .into()
        },
        Message::CloseProjectMenu,
    );
    let menu = context_menu::beside(
        parent,
        anchor.map(|row| (row, Message::CloseProjectDestinations)),
        252.,
        move || {
            let choices = Column::with_children(destinations.iter().map(|&index| {
                container(
                    context_menu::row(context_menu::icon_label(
                        None,
                        app.workspace.spaces[index].name.clone(),
                    ))
                    .on_press_maybe(can_edit.then_some(Message::TransferProject(index))),
                )
                .id(format!("project-destination-{index}"))
                .into()
            }));
            container(
                scrollable(choices)
                    .height(Length::Shrink)
                    .style(theme::scroll),
            )
            .max_height(196.)
            .into()
        },
        true,
    );
    layers.push(menu).into()
}

fn space_menu<'a>(app: &'a App, base: Element<'a, Message>) -> Element<'a, Message> {
    let layers = widget::stack![base];
    let Some((index, menu)) = app.space_menu else {
        return layers.into();
    };
    let Some(group) = app.workspace.spaces.get(index) else {
        return layers.into();
    };
    // Keep the scrolling sidebar in the same widget tree while either menu is open.
    let background = space().width(Length::Fill).height(Length::Fill).into();
    let parent = menu.parent();
    let menu_layer = if let Some(point) = parent {
        context_menu::overlay(
            background,
            point,
            iced::Size::new(252. + context_menu::ICON_COLUMN_WIDTH, 212.),
            move || {
                use crate::app::spaces::Message as Space;
                let item =
                    |key, message| context_menu::action(key, app.i18n.text(key)).on_press(message);
                let mut items = column![
                    context_menu::branch(
                        spaces::add_project_id(index, true),
                        Key::AddProject,
                        app.i18n.text(Key::AddProject),
                        matches!(menu, spaces::Menu::AddProject { .. }),
                        Some(Message::OpenSpaceAddMenu(index)),
                        Some(Message::ProjectAdd(crate::app::project_add::Message::Open(
                            Some(index)
                        )))
                    ),
                    container(item(Key::EditSpace, Message::Space(Space::Edit(index))))
                        .id("space-menu-edit"),
                ];
                if !group.projects.is_empty() {
                    let key = if group.collapsed {
                        Key::SpaceExpandProjects
                    } else {
                        Key::SpaceCollapseProjects
                    };
                    items = items.push(item(key, Message::ToggleSpace(index)));
                }
                items
                    .push(
                        container(item(
                            Key::DeploymentSettings,
                            crate::app::modules::deployment_message(
                                crate::modules::deployment::Event::SpaceSettings(index),
                            ),
                        ))
                        .id("space-menu-deployment"),
                    )
                    .push(crate::ui::explain::submenu(
                        &app.i18n,
                        crate::domain::explain::Target::Space(index),
                        crate::ui::explain::choose,
                    ))
                    .push(context_menu::separator())
                    .push(
                        container(
                            context_menu::action(Key::DeleteSpace, app.i18n.text(Key::DeleteSpace))
                                .on_press_maybe(
                                    (!app.modules.git.git_actions.pending && !app.picking)
                                        .then_some(Message::Space(Space::RequestDelete(index))),
                                ),
                        )
                        .id("space-menu-delete"),
                    )
                    .push(
                        container(
                            context_menu::action(
                                Key::ArchiveSpace,
                                app.i18n.text(Key::ArchiveSpace),
                            )
                            .on_press_maybe(
                                (!app.modules.git.git_actions.pending && !app.picking)
                                    .then_some(Message::Space(Space::ArchiveSpace(index))),
                            ),
                        )
                        .id("space-menu-archive"),
                    )
                    .into()
            },
            Message::CloseSpaceMenu,
        )
    } else {
        background
    };
    let anchor = match menu {
        spaces::Menu::AddProject { anchor, .. } => anchor,
        spaces::Menu::Context(_) => None,
    };
    layers
        .push(context_menu::beside(
            menu_layer,
            anchor.map(|row| (row, Message::CloseSpaceAddMenu(index))),
            228.,
            move || {
                let action = |symbol, key, clone, id| {
                    container(
                        context_menu::row(context_menu::icon_label(
                            Some(symbol),
                            app.i18n.text(key),
                        ))
                        .on_press(Message::AddProjectFromMenu(index, clone)),
                    )
                    .id(id)
                };
                column![
                    action(
                        Icon::Folder,
                        Key::SpaceAddLocalProject,
                        false,
                        "space-add-local"
                    ),
                    action(Icon::Branch, Key::CloneRepository, true, "space-add-clone"),
                ]
                .into()
            },
            parent.is_some(),
        ))
        .into()
}

fn tree_width(app: &App, path: &Path, depth: usize) -> f32 {
    let name = path
        .file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy();
    let width = 46.
        + depth as f32 * theme::FILE_TREE_INDENT
        + crate::ui::ellipsis::measured_width(&name, theme::FILE_TREE_TEXT_SIZE).ceil();
    if app.expanded.contains(path) {
        app.tree
            .get(path)
            .into_iter()
            .flatten()
            .map(|entry| tree_width(app, &entry.path, depth + 1))
            .fold(width, f32::max)
    } else {
        width
    }
}

fn file_tree<'a>(
    app: &'a App,
    directory: &Path,
    depth: usize,
    mut body: Column<'a, Message>,
) -> Column<'a, Message> {
    if let Some(entries) = app.tree.get(directory) {
        for entry in entries {
            let expanded = app.expanded.contains(&entry.path);
            let event = if entry.directory {
                Message::ToggleFolder(entry.path.clone())
            } else {
                Message::OpenFile(entry.path.clone())
            };
            let active = if entry.directory {
                app.files.selected_path.as_ref() == Some(&entry.path)
            } else {
                app.preview().revision.is_none() && app.preview().path.as_ref() == Some(&entry.path)
            };
            let marker: Element<'_, Message> = if entry.directory {
                file_icons::chevron(expanded)
            } else {
                space().width(10).into()
            };
            let repository_index = app
                .changes
                .status
                .roots
                .iter()
                .position(|root| root == &entry.path);
            let symbol = if entry.directory
                && let Some(index) = repository_index
            {
                icon(Icon::Branch, theme::repository_color(index))
            } else if entry.directory {
                let package = app
                    .tree
                    .get(&entry.path)
                    .is_some_and(|entries| entries.iter().any(|item| item.name == "__init__.py"));
                file_icons::folder(expanded, package)
            } else {
                file_icons::project_file(&entry.path, || app.nestjs_icons_for(&entry.path))
            };
            let status = app.changes.status.status(&entry.path, entry.directory);
            let directory = entry.directory;
            let ignored = status == Some(crate::domain::changes::FileStatus::Ignored);
            let item = row![
                marker,
                symbol,
                text(&entry.name)
                    .size(theme::FILE_TREE_TEXT_SIZE)
                    .style(move |theme| theme::project_label(theme, directory, status))
                    .wrapping(text::Wrapping::None),
                space().width(Length::Fill),
            ]
            .spacing(4)
            .padding(iced::Padding {
                left: depth as f32 * theme::FILE_TREE_INDENT,
                right: 0.,
                top: 0.,
                bottom: 0.,
            })
            .height(theme::FILE_TREE_ROW_HEIGHT)
            .align_y(Alignment::Center);
            let mut hint = entry.path.to_string_lossy().into_owned();
            if (!directory || ignored)
                && let Some(status) = status
            {
                hint.push('\n');
                hint.push_str(&app.i18n.text(changed_tree::status_key(status)));
            }
            let preview_mode = !entry.directory && app.workspace.preferences.preview_tab;
            let item: Element<'_, Message> = if preview_mode {
                let background = |status| {
                    container(space())
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .style(move |theme| {
                            let style = theme::project_item(active, ignored)(theme, status);
                            container::Style {
                                background: style.background,
                                border: style.border,
                                ..Default::default()
                            }
                        })
                };
                let idle = background(button::Status::Active);
                let background = if active {
                    idle.into()
                } else {
                    widget::hover(idle, background(button::Status::Hovered))
                };
                let row = widget::Stack::new()
                    .push(container(item).padding([0, 6]).width(Length::Fill))
                    .push_under(background);
                mouse_area(row)
                    .on_press(Message::Files(crate::app::files::Event::Preview(
                        entry.path.clone(),
                    )))
                    .on_double_click(event.clone())
                    .interaction(iced::mouse::Interaction::Pointer)
                    .into()
            } else {
                button(item)
                    .on_press(event.clone())
                    .height(theme::FILE_TREE_ROW_HEIGHT)
                    .padding([0, 6])
                    .width(Length::Fill)
                    .style(theme::project_item(active, ignored))
                    .into()
            };
            let item = crate::ui::focus::tree_row(
                format!("project:{}", entry.path.display()),
                item,
                event,
                depth,
                directory.then_some(expanded),
                None,
            );
            body = body.push(context_menu::trigger(
                tooltip::view(
                    container(item)
                        .id(format!("file-tree-{}", entry.path.to_string_lossy()))
                        .width(Length::Fill),
                    text(hint).size(12),
                    tooltip::Position::FollowCursor,
                ),
                |point| {
                    Message::Files(crate::app::files::Event::OpenMenu(
                        entry.path.clone(),
                        point,
                    ))
                },
            ));
            if entry.directory && expanded {
                body = file_tree(app, &entry.path, depth + 1, body);
            }
        }
    } else if app.files.loading.contains(directory) {
        body = body.push(
            text(app.i18n.text(Key::Loading))
                .size(12)
                .style(theme::MUTED.text()),
        );
    }
    if let Some(error) = app.files.errors.get(directory) {
        let retry = Message::Files(crate::app::files::Event::Retry(directory.to_path_buf()));
        body = body.push(
            column![
                text(app.i18n.text(error_key(*error)))
                    .size(12)
                    .style(theme::YELLOW.text()),
                crate::ui::focus::tree_row(
                    format!("project-retry:{}", directory.display()),
                    theme::compact_button(app.i18n.text(Key::Retry)).on_press(retry.clone()),
                    retry.clone(),
                    depth,
                    None,
                    Some(retry),
                ),
            ]
            .spacing(6),
        );
    }
    body
}

fn file_tabs(app: &App) -> Element<'_, Message> {
    responsive(move |size| file_tabs_bar(app, size.width))
        .height(theme::FILE_TABS_HEIGHT)
        .into()
}

fn file_tabs_bar(app: &App, available_width: f32) -> Element<'_, Message> {
    use crate::ui::focus::{self, KeyboardButton};
    const MARKDOWN_BUTTONS: [(MarkdownViewMode, Icon, Key, &str); 3] = [
        (
            MarkdownViewMode::Source,
            Icon::MarkdownSource,
            Key::MarkdownSource,
            "markdown-source",
        ),
        (
            MarkdownViewMode::Split,
            Icon::MarkdownSplit,
            Key::MarkdownSplit,
            "markdown-split",
        ),
        (
            MarkdownViewMode::Preview,
            Icon::Image,
            Key::MarkdownPreview,
            "markdown-preview",
        ),
    ];
    let tab = app.preview();
    let markdown_mode = app.markdown_view_mode();
    let ready = tab.error.is_none() && !tab.loading;
    let comparison = ready
        && app
            .preview()
            .document
            .as_ref()
            .is_some_and(|document| document.comparison.is_some());
    let options = app.workspace.preferences.editor_tabs;
    let controls = usize::from(comparison);
    let markdown_width = if markdown_mode.is_some() {
        MARKDOWN_BUTTONS.len() as f32 * theme::FILE_TAB_TOOL_HEIGHT + theme::FILE_TAB_TOOL_GAP
    } else {
        0.
    };
    let labels: Vec<_> = app
        .tabs
        .files
        .iter()
        .filter(|preview| !preview.title.is_empty())
        .map(|preview| {
            let label = tab_label::for_tab(app, preview);
            let width = tab_label::width(&label);
            (preview, label, width)
        })
        .collect();
    let tabs_width: f32 = labels.iter().map(|(_, _, width)| width).sum();
    let remaining = (available_width
        - theme::FILE_TAB_TOOL_HEIGHT
        - theme::FILE_TAB_TOOL_GAP
        - markdown_width
        - controls as f32 * (theme::FILE_TAB_TOOL_SIZE + theme::FILE_TAB_TOOL_GAP))
        .max(0.);
    let overflow = tabs_width > remaining + 0.5;

    let tabs = labels.into_iter().map(|(preview, label, width)| {
        let active = preview.id == app.preview().id;
        let mut description = if let Some(revision) = preview.label_revision() {
            format!("{}\n{}", preview.title, revision)
        } else {
            preview.title.clone()
        };
        for label in file_status_labels(app, preview) {
            description.push('\n');
            description.push_str(&app.i18n.text(label));
        }
        if preview
            .document
            .as_ref()
            .is_some_and(|document| document.comparison_failed)
        {
            description.push_str(&format!("\n{}", app.i18n.text(Key::ComparisonFailed)));
        }
        if let Some(buffer) = &preview.editor {
            let status = buffer.error.or_else(|| {
                if buffer.saving {
                    Some(Key::EditorSaving)
                } else if buffer.document.dirty() {
                    Some(Key::EditorUnsaved)
                } else {
                    None
                }
            });
            if let Some(status) = status {
                description.push_str(&format!("\n{}", app.i18n.text(status)));
            }
        }
        let select = tooltip::view(
            container(
                Row::with_children((!options.hide_icons).then(|| {
                    if preview.git_log {
                        icon(Icon::Branch, theme::MUTED)
                    } else if preview.remote {
                        icon(Icon::Server, theme::MUTED)
                    } else {
                        let path = preview.path.as_deref();
                        file_icons::project_file(
                            path.unwrap_or_else(|| Path::new(&preview.title)),
                            || {
                                preview.revision.is_none()
                                    && path.is_some_and(|path| app.nestjs_icons_for(path))
                            },
                        )
                    }
                }))
                .push(
                    text(label)
                        .font(if preview.temporary {
                            iced::Font {
                                style: iced::font::Style::Italic,
                                ..theme::font()
                            }
                        } else {
                            theme::font()
                        })
                        .style(
                            preview
                                .path
                                .as_deref()
                                .filter(|_| !preview.remote && preview.revision.is_none())
                                .and_then(|path| app.changes.status.status(path, false))
                                .or_else(|| {
                                    preview
                                        .editor
                                        .as_ref()
                                        .filter(|buffer| buffer.document.dirty())
                                        .map(|_| crate::domain::changes::FileStatus::Modified)
                                })
                                .map(theme::file_status)
                                .unwrap_or(theme::TEXT)
                                .text(),
                        )
                        .size(theme::FILE_TAB_TEXT_SIZE)
                        .shaping(text::Shaping::Advanced)
                        .wrapping(text::Wrapping::None),
                )
                .spacing(theme::FILE_TAB_LABEL_GAP)
                .height(Length::Fill)
                .align_y(Alignment::Center),
            )
            .padding([4., theme::FILE_TAB_PADDING])
            .width(Length::Fill)
            .height(theme::FILE_TABS_HEIGHT - 2.)
            .id(format!("file-tab-{}", preview.id)),
            text(description).size(12),
            tooltip::Position::Bottom,
        );
        let close = tooltip::view(
            container(
                button(
                    if preview
                        .editor
                        .as_ref()
                        .is_some_and(|buffer| buffer.document.dirty())
                    {
                        text("•")
                            .size(18)
                            .style(
                                if preview
                                    .editor
                                    .as_ref()
                                    .is_some_and(|buffer| buffer.error.is_some())
                                {
                                    theme::RED.text()
                                } else {
                                    theme::YELLOW.text()
                                },
                            )
                            .into()
                    } else {
                        icon(Icon::Close, theme::FAINT)
                    },
                )
                .on_press(Message::CloseTab(preview.id))
                .padding(4)
                .width(theme::FILE_TAB_CLOSE_WIDTH)
                .height(28)
                .style(theme::action(false)),
            )
            .id(format!("close-file-tab-{}", preview.id)),
            text(app.i18n.text(Key::CloseTab)).size(12),
            tooltip::Position::Bottom,
        );
        let content = column![
            (if options.close_left {
                row![close, select]
            } else {
                row![select, close]
            })
            .push(space().width(theme::FILE_TAB_END_GAP))
            .align_y(Alignment::Center),
            container(space())
                .height(2)
                .width(Length::Fill)
                .style(theme::tab_indicator(active)),
        ];
        let content: Element<'_, Message> = if preview.temporary {
            mouse_area(content)
                .on_press(Message::SelectTab(preview.id))
                .on_double_click(Message::KeepPreviewTab(preview.id))
                .into()
        } else {
            content.into()
        };
        mouse_area(
            button(content)
                .width(width)
                .padding(0)
                .on_press(Message::SelectTab(preview.id))
                .style(theme::file_tab(active)),
        )
        .on_middle_press(Message::CloseTab(preview.id))
        .into()
    });
    let mut bar = row![
        scrollable(Row::with_children(tabs))
            .id("file-tabs")
            .direction(scrollable::Direction::Horizontal(
                scrollable::Scrollbar::default().width(4).scroller_width(4),
            ))
            .width(Length::Fill)
            .height(theme::FILE_TABS_HEIGHT)
            .style(theme::scroll),
    ]
    .spacing(theme::FILE_TAB_TOOL_GAP)
    .align_y(Alignment::Center);
    if tab.local_svg() {
        let label = if tab.svg_source {
            Key::SvgShowImage
        } else {
            Key::SvgEditSource
        };
        let available =
            !tab.loading && tab.editor.as_ref().is_none_or(|buffer| !buffer.protected());
        bar = bar.push(
            theme::compact_button(app.i18n.text(label))
                .style(theme::action(false))
                .keyboard_action(
                    "tab-svg-mode",
                    available.then_some(Message::ToggleSvgSource(tab.id)),
                ),
        );
    }
    if overflow {
        bar = bar.push(tooltip::view(
            focus::menu_trigger(
                "tab-overflow-trigger",
                container(
                    button(container(icon(Icon::Down, theme::MUTED)).center(Length::Fill))
                        .width(theme::FILE_TAB_TOOL_SIZE)
                        .height(theme::FILE_TAB_TOOL_HEIGHT)
                        .padding([4, 8])
                        .style(theme::action(
                            app.tabs.menu.is_some()
                                && app.tabs.menu_kind == crate::app::tabs::TabMenu::Open,
                        )),
                )
                .id("open-tabs"),
                Message::OpenTabMenu,
            ),
            text(tab_hint(app, crate::domain::shortcuts::Command::OpenTabs)).size(12),
            tooltip::Position::Bottom,
        ));
    }
    if comparison {
        let split = app.workspace.preferences.diff_view == DiffView::SideBySide;
        bar = bar.push(
            container(tooltip::view(
                button(
                    container(icon(
                        if split {
                            Icon::UnifiedDiff
                        } else {
                            Icon::SplitDiff
                        },
                        theme::MUTED,
                    ))
                    .center(Length::Fill),
                )
                .padding([4, 8])
                .width(theme::FILE_TAB_TOOL_SIZE)
                .height(theme::FILE_TAB_TOOL_HEIGHT)
                .style(theme::action(split))
                .keyboard_action("tab-diff-mode", Message::ToggleDiffView(app.preview().id)),
                text(app.i18n.text(if split {
                    Key::DiffUnified
                } else {
                    Key::DiffSideBySide
                }))
                .size(12),
                tooltip::Position::Bottom,
            ))
            .id("toggle-diff-view"),
        );
    }
    if let Some(selected) = markdown_mode {
        let buttons = MARKDOWN_BUTTONS.into_iter().map(|(mode, icon, label, id)| {
            let button = IconButton::Inline(theme::FILE_TAB_TOOL_HEIGHT).button(
                icon,
                Some(Message::SetMarkdownViewMode(tab.id, mode)),
                mode == selected,
            );
            tooltip::view(
                container(focus::setting(
                    format!("tab-{id}"),
                    button,
                    Message::SetMarkdownViewMode(tab.id, mode),
                ))
                .id(id),
                text(app.i18n.text(label)).size(12),
                tooltip::Position::Bottom,
            )
            .into()
        });
        bar = bar.push(Row::with_children(buttons));
    }
    bar = bar.push(tooltip::view(
        focus::menu_trigger(
            "tab-actions-trigger",
            container(
                button(container(icon(Icon::More, theme::MUTED)).center(Length::Fill))
                    .width(theme::FILE_TAB_TOOL_HEIGHT)
                    .height(theme::FILE_TAB_TOOL_HEIGHT)
                    .padding(4)
                    .style(theme::action(
                        app.tabs.menu.is_some()
                            && app.tabs.menu_kind != crate::app::tabs::TabMenu::Open,
                    )),
            )
            .id("tab-actions"),
            Message::OpenTabActions,
        ),
        text(tab_hint(app, crate::domain::shortcuts::Command::TabActions)).size(12),
        tooltip::Position::Bottom,
    ));
    focus::toolbar(
        container(bar)
            .id("file-tabs-header")
            .height(theme::FILE_TABS_HEIGHT)
            .style(theme::sidebar),
    )
}

fn tab_hint(app: &App, command: crate::domain::shortcuts::Command) -> String {
    let label = app.i18n.text(crate::app::shortcuts::title(command));
    let shortcuts = &app.workspace.preferences.shortcuts;
    if shortcuts.conflict(command) {
        label
    } else {
        format!("{label}  {}", shortcuts.binding(command).compact_label())
    }
}

fn source_pane(app: &App) -> Element<'_, Message> {
    let content: Element<'_, Message> = if let Some(buffer) = app.editor_buffer() {
        if app.is_editable_comparison()
            && let Some(document) = &app.preview().document
            && let Some(comparison) = &document.comparison
        {
            diff::view(app, document, comparison)
        } else {
            crate::ui::editor::view(app, buffer, app.animations_enabled())
        }
    } else if app.preview().loading
        && (app.preview().document.is_none() || app.preview().awaiting_editor())
    {
        center_message(&app.i18n, Key::Loading)
    } else if let Some(error) = app.preview().error {
        center_message(&app.i18n, error_key(error))
    } else if let Some(image) = &app.preview().image {
        image_preview::view(app.preview().id, image, app.preview().image_zoom)
    } else if let Some(document) = &app.preview().document {
        if let Some(comparison) = document
            .comparison
            .as_ref()
            .filter(|_| app.workspace.preferences.diff_view == DiffView::SideBySide)
        {
            diff::view(app, document, comparison)
        } else {
            responsive(move |viewport| {
                let size = app.workspace.preferences.code_size as f32;
                let height = size * (f32::from(app.workspace.preferences.code_line_height) / 100.);
                let gutter = if document.comparison.is_some() {
                    unified::gutter_width(document, size, app.workspace.preferences.line_numbers)
                        + 8.
                } else if app.workspace.preferences.line_numbers {
                    91.
                } else {
                    35.
                };
                let rail = if document.comparison.is_some() {
                    theme::CODE_SCROLLBAR_WIDTH
                } else {
                    0.
                };
                let width = (document.columns as f32 * size * 0.65 + gutter + 12. + rail)
                    .max(viewport.width);
                let count = app.preview().folding.len(document);
                let visible =
                    code::visible_rows(app.preview().scroll_y, viewport.height, height, count);
                let (start, end) = (visible.start, visible.end);
                let palette = app.theme();
                let lines = (start..end).map(|row| {
                    let index = match app.preview().folding.row(row) {
                        code::folding::Row::Line(index) => index,
                        code::folding::Row::Fold(range) => {
                            if document.comparison.is_some() {
                                return unified::fold(app, document, range, height);
                            }
                            let mut args = FluentArgs::new();
                            args.set("start", document.line_info[range.start].number);
                            args.set("end", document.line_info[range.end - 1].number);
                            return container(
                                button(
                                    row![
                                        space().width(48),
                                        file_icons::chevron(false),
                                        text(app.i18n.format(Key::UnchangedLines, &args))
                                            .size(12)
                                            .wrapping(text::Wrapping::None),
                                    ]
                                    .spacing(8)
                                    .height(height)
                                    .align_y(Alignment::Center),
                                )
                                .padding([0, 8])
                                .width(Length::Fill)
                                .height(height)
                                .style(theme::fold_row)
                                .on_press(
                                    Message::ExpandUnchanged(app.preview().id, range.clone()),
                                ),
                            )
                            .id(format!("unchanged-{}-{}", app.preview().id, range.start))
                            .width(Length::Fill)
                            .into();
                        }
                    };
                    if let Some(line) = document
                        .comparison
                        .as_ref()
                        .and_then(|comparison| comparison.unified_line(index))
                    {
                        return unified::line(app, document, line, index, height);
                    }
                    let highlighted = app.preview().selection.highlights_line(
                        document,
                        code::selection::Lane::Unified,
                        index,
                    );
                    let spans = &document.lines[index];
                    let code = code::selection::line(
                        app,
                        document,
                        index,
                        code::selection::Lane::Unified,
                        index,
                        spans
                            .iter()
                            .map(|(content, color)| {
                                widget::span(content.as_str()).color(color.resolve(&palette))
                            })
                            .collect::<Vec<_>>(),
                        size,
                    );
                    let info = document.line_info[index];
                    let color = info
                        .change
                        .map(|change| theme::line_change(change).resolve(&app.theme()))
                        .unwrap_or(iced::Color::TRANSPARENT);
                    let mut line = Row::new()
                        .spacing(10)
                        .height(height)
                        .width(Length::Fill)
                        .push(container(space()).width(3).height(height).style(move |_| {
                            container::Style {
                                background: Some(color.into()),
                                ..Default::default()
                            }
                        }));
                    if app.workspace.preferences.line_numbers {
                        line = line.push(
                            text(info.number)
                                .size(size)
                                .line_height(
                                    f32::from(app.workspace.preferences.code_line_height) / 100.,
                                )
                                .font(theme::selected_code_font(
                                    app.workspace.preferences.code_font,
                                ))
                                .style(theme::FAINT.text())
                                .width(46)
                                .align_x(Alignment::End),
                        );
                    }
                    let sign = match info.change {
                        Some(code::LineChange::Added) => "+",
                        Some(code::LineChange::Modified) => "~",
                        Some(code::LineChange::Removed) => "−",
                        None => "",
                    };
                    code::frozen_gutter::view(
                        container(
                            line.push(
                                text(sign)
                                    .font(theme::selected_code_font(
                                        app.workspace.preferences.code_font,
                                    ))
                                    .size(size)
                                    .line_height(
                                        f32::from(app.workspace.preferences.code_line_height)
                                            / 100.,
                                    )
                                    .color(color)
                                    .width(12),
                            )
                            .push(code),
                        )
                        .width(Length::Fill)
                        .style(move |theme| {
                            theme::source_row(
                                theme,
                                theme::diff_row(info.change)(theme),
                                highlighted,
                            )
                        }),
                        if app.workspace.preferences.line_numbers {
                            theme::SOURCE_GUTTER_WIDTH
                        } else {
                            theme::SOURCE_MARKERS_WIDTH
                        },
                    )
                });
                let scroll = scrollable(
                    container(column![
                        space().height(start as f32 * height),
                        code::rows(
                            (
                                app.preview().id,
                                document.fingerprint,
                                app.preview().preparation,
                                app.preview().folding.revision,
                                (
                                    app.preview().selection.revision,
                                    app.file_search().map(|search| (
                                        &search.query,
                                        search.selected,
                                        search.results.hits.len()
                                    ))
                                ),
                                (
                                    app.workspace.preferences.code_size,
                                    app.workspace.preferences.code_line_height,
                                    app.workspace.preferences.code_font
                                ),
                                app.workspace.preferences.line_numbers,
                                app.workspace.preferences.appearance,
                                app.i18n.text(Key::Loading),
                            ),
                            start..end,
                            lines
                        ),
                        space().height((count - end) as f32 * height)
                    ])
                    .padding(iced::Padding {
                        top: 0.,
                        right: rail,
                        bottom: 12.,
                        left: 0.,
                    })
                    .width(width),
                )
                .direction(scrollable::Direction::Both {
                    vertical: if document.comparison.is_some() {
                        theme::code_scrollbar()
                    } else {
                        scrollable::Scrollbar::default()
                    },
                    horizontal: scrollable::Scrollbar::default(),
                })
                .id("source-code")
                .selection_dragging(
                    app.preview()
                        .selection
                        .dragging(code::selection::Lane::Unified),
                )
                .wheel_scroll_scale(theme::CODE_WHEEL_SCROLL_SCALE)
                .style(if document.comparison.is_some() {
                    theme::code_scroll
                } else {
                    theme::scroll
                })
                .height(Length::Fill)
                .on_scroll(move |viewport| {
                    let offset = viewport.absolute_offset();
                    Message::CodeScrolled {
                        id: app.preview().id,
                        x: offset.x,
                        y: offset.y,
                    }
                })
                .width(Length::Fill);
                code::overview::view(
                    scroll,
                    document,
                    &app.preview().folding,
                    code::overview::Layout {
                        rows: count,
                        row_height: height,
                        viewport,
                        content_width: width,
                    },
                )
            })
            .into()
        }
    } else {
        empty_preview(app)
    };
    let content = if let Some((profile, path)) = &app.preview().pending_comparison {
        let key = if let Some(error) = app.preview().error {
            error_key(error)
        } else if app.preview().comparison_received() {
            Key::Loading
        } else {
            app.modules
                .deployment
                .comparison_error(profile, path)
                .as_ref()
                .map(crate::modules::deployment::error_key)
                .unwrap_or(Key::DeploymentLoadingRemote)
        };
        let heading = |key| {
            container(text(app.i18n.text(key)).size(12).style(theme::MUTED.text()))
                .padding([6, 12])
                .width(Length::Fill)
        };
        if app.workspace.preferences.diff_view == DiffView::Unified {
            column![heading(key), divider(), content]
                .height(Length::Fill)
                .into()
        } else {
            row![
                column![
                    heading(Key::DeploymentRemote),
                    divider(),
                    container(text(app.i18n.text(key)).size(13)).center(Length::Fill)
                ]
                .width(Length::FillPortion(1))
                .height(Length::Fill),
                vertical_divider(),
                column![heading(Key::DeploymentLocal), divider(), content]
                    .width(Length::FillPortion(1))
                    .height(Length::Fill)
            ]
            .height(Length::Fill)
            .into()
        }
    } else {
        content
    };
    let content = column![
        diff::toolbar(app).unwrap_or_else(|| space().into()),
        content,
    ]
    .height(Length::Fill)
    .into();
    if app.editor_buffer().is_none() && !app.preview().loading && app.preview().document.is_some() {
        let id = app.preview().id;
        context_menu::trigger(content, move |point| {
            crate::app::editor::menu::message(crate::app::editor::menu::Event::OpenViewer(
                id, point,
            ))
        })
    } else if app.preview().commit_index().is_some() {
        // Keep the comparison toolbar in the same slot while loading a sibling.
        context_menu::on_key(content, |_| None)
    } else {
        content
    }
}

fn file_panes(app: &App) -> Element<'_, Message> {
    let Some(mode @ (MarkdownViewMode::Split | MarkdownViewMode::Preview)) =
        app.markdown_view_mode()
    else {
        return source_pane(app);
    };
    let preferences = &app.workspace.preferences;
    let formatted = crate::ui::markdown::view(
        &app.markdown.items,
        &app.theme(),
        theme::selected_code_font(preferences.code_font),
        preferences.code_size,
        (app.preview().id, app.markdown.revision),
        &preferences.shortcuts,
    )
    .map(|action| match action {
        crate::ui::markdown::Action::Link(url) => app.preview().markdown_link(url),
        crate::ui::markdown::Action::Copy(text) => Message::CopyMarkdownText(text),
    });
    if mode == MarkdownViewMode::Preview {
        return formatted;
    }
    row![
        container(source_pane(app))
            .width(Length::FillPortion(1))
            .clip(true),
        vertical_divider(),
        container(formatted)
            .width(Length::FillPortion(1))
            .clip(true),
    ]
    .height(Length::Fill)
    .into()
}

fn empty_preview(app: &App) -> Element<'_, Message> {
    use crate::{
        app::search_everywhere::{Event, Scope},
        domain::shortcuts::Command,
        ui::focus::{self, KeyboardButton},
    };
    if app.workspace.directory().is_none() {
        let empty = app.workspace.spaces.is_empty();
        let mut content = column![
            text(app.i18n.text(if empty {
                Key::Greeting
            } else {
                Key::ChooseProject
            }))
            .size(30)
            .font(theme::semibold())
            .align_x(Alignment::Center),
            text(app.i18n.text(if empty {
                Key::WelcomeDescription
            } else {
                Key::ChooseProjectDescription
            }))
            .size(16)
            .line_height(1.5)
            .style(theme::MUTED.text())
            .align_x(Alignment::Center)
        ]
        .spacing(16)
        .align_x(Alignment::Center)
        .max_width(520);
        if empty {
            content = content.push(space().height(8)).push(
                container(
                    theme::text_button(app.i18n.text(Key::NewSpace))
                        .style(theme::primary)
                        .keyboard_action(
                            "empty-new-space",
                            (app.loaded && !app.picking)
                                .then_some(Message::Space(crate::app::spaces::Message::New)),
                        ),
                )
                .id("preview-empty-action"),
            );
        }
        return focus::panel(container(content).padding(40).center(Length::Fill));
    }
    let mut hints = Column::new().spacing(4);
    for (key, command, scope) in [
        (Key::SearchEverywhere, None, Scope::All),
        (Key::GoToFile, Some(Command::GoToFile), Scope::Files),
        (Key::RecentFiles, Some(Command::RecentFiles), Scope::Recent),
        (
            Key::RecentLocations,
            Some(Command::RecentLocations),
            Scope::Locations(false),
        ),
        (
            Key::NavigationBar,
            Some(Command::NavigationBar),
            Scope::Navigation(None),
        ),
    ] {
        let shortcut = command.map_or_else(
            || app.i18n.text(Key::DoubleShift),
            |c| {
                app.workspace
                    .preferences
                    .shortcuts
                    .binding(c)
                    .compact_label()
            },
        );
        let id = if command.is_none() {
            "empty-search".to_owned()
        } else {
            format!("empty-{key:?}")
        };
        hints = hints.push(focus::action_row(
            button(
                row![
                    text(app.i18n.text(key)).size(16).style(theme::MUTED.text()),
                    text(shortcut).size(16).style(theme::BLUE.text())
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .padding([5, 8])
            .style(theme::action(false))
            .keyboard_action(id, Message::SearchEverywhere(Event::Open(scope))),
        ));
    }
    if !app.file_panel_visible || app.file_panel != crate::domain::workspace::FilePanel::Project {
        hints = hints.push(focus::action_row(
            container(
                button(
                    text(app.i18n.text(Key::ProjectFiles))
                        .size(16)
                        .style(theme::MUTED.text()),
                )
                .style(theme::action(false))
                .padding([5, 8])
                .keyboard_action(
                    "empty-project",
                    Message::SelectFilePanel(crate::domain::workspace::FilePanel::Project),
                ),
            )
            .id("preview-empty-action"),
        ));
    }
    hints = hints.push(
        container(
            text(app.i18n.text(Key::DropToOpen))
                .style(theme::MUTED.text())
                .size(16),
        )
        .padding([5, 8]),
    );
    container(focus::toolbar(focus::rows(hints)))
        .padding(16)
        .center(Length::Fill)
        .style(theme::code_surface)
        .into()
}

fn preview(app: &App) -> Element<'_, Message> {
    let has_tabs = app
        .tabs
        .files
        .iter()
        .any(|preview| !preview.title.is_empty());
    if app.preview().git_log {
        let log = super::git::editor(app, app.preview().id);
        return (if app.workspace.preferences.editor_tabs.bottom {
            column![log, divider(), file_tabs(app)]
        } else {
            column![file_tabs(app), divider(), log]
        })
        .height(Length::Fill)
        .into();
    }
    let body = file_panes(app);
    let body = if app.preview().commit_comparison()
        || app
            .preview()
            .document
            .as_ref()
            .is_some_and(|d| d.page.is_some())
    {
        crate::ui::editor::paged_language_overlays(app, body)
    } else {
        body
    };
    let content = super::text_search::file_panel(app, body);
    // Keep the editor subtree in place when a recommendation or setup issue changes.
    let content = column![crate::ui::editor::language_support::view(app), content]
        .height(Length::Fill)
        .into();
    let content = crate::modules::deployment::target_popup(
        &app.modules.deployment,
        &app.i18n,
        content,
        crate::app::modules::deployment_message,
    );
    if has_tabs {
        let progress = if app.preview().loading {
            match app.preview().preparation {
                crate::app::tabs::Preparation::Text => 15.,
                crate::app::tabs::Preparation::Syntax => 45.,
                crate::app::tabs::Preparation::Changes => 80.,
            }
        } else {
            0.
        };
        // Keep the scroll widget in the same tree position when preparation finishes.
        let content = widget::stack![
            container(content)
                .width(Length::Fill)
                .height(Length::Fill)
                .style(theme::code_surface),
            widget::progress_bar(0.0..=100., progress)
                .girth(2)
                .style(theme::source_progress)
        ]
        .height(Length::Fill);
        (if app.workspace.preferences.editor_tabs.bottom {
            column![file_part_controls(app), content, divider(), file_tabs(app)]
        } else {
            column![file_tabs(app), divider(), file_part_controls(app), content]
        })
        .height(Length::Fill)
        .into()
    } else {
        content
    }
}

fn file_status_labels(app: &App, preview: &crate::app::tabs::Preview) -> impl Iterator<Item = Key> {
    let ignored = !preview.remote
        && preview.revision.is_none()
        && preview.path.as_ref().is_some_and(|path| {
            app.changes.status.status(path, false)
                == Some(crate::domain::changes::FileStatus::Ignored)
        });
    let facts = preview.file_facts;
    [
        (facts.dependency, Key::PackageFile),
        (facts.generated, Key::GeneratedFile),
        (ignored, Key::FileIgnored),
        (facts.read_only, Key::FileReadOnly),
    ]
    .into_iter()
    .filter_map(|(applies, key)| applies.then_some(key))
}

fn file_part_controls(app: &App) -> Element<'_, Message> {
    let mut status = Column::new();
    let labels = file_status_labels(app, app.preview())
        .map(|k| app.i18n.text(k))
        .collect::<Vec<_>>()
        .join(" · ");
    if !labels.is_empty() {
        status = status
            .push(container(text(labels).size(12).style(theme::MUTED.text())).padding([4, 12]));
    }

    let Some(page) = app
        .preview()
        .document
        .as_ref()
        .and_then(|document| document.page)
    else {
        return status.into();
    };
    let id = app.preview().id;
    let ready = !app.preview().loading;
    use crate::{app::tabs::PageDirection, ui::focus};
    let control = |name: &'static str, key, direction, enabled| {
        let action = (ready && enabled).then_some(Message::ReadFilePart(id, direction));
        let button = theme::compact_button(app.i18n.text(key))
            .on_press_maybe(action.clone())
            .style(theme::action(false));
        focus::optional_setting(name, button, action)
    };
    let controls = row![
        control(
            "file-part-previous",
            Key::PreviousFilePart,
            PageDirection::Previous,
            page.cursor.offset > 0
        ),
        control(
            "file-part-next",
            Key::NextFilePart,
            PageDirection::Next,
            page.next.is_some()
        ),
        control(
            "file-part-refresh",
            Key::Refresh,
            PageDirection::Refresh,
            true
        ),
    ]
    .spacing(4);
    status
        .push(
            container(
                column![
                    text(app.i18n.text(Key::FilePartsNotice))
                        .size(12)
                        .style(theme::MUTED.text()),
                    focus::strip(controls, true),
                ]
                .spacing(4),
            )
            .padding([6, 12])
            .width(Length::Fill),
        )
        .into()
}

pub(super) fn short_path(value: &str, limit: usize) -> String {
    let count = value.chars().count();
    if count <= limit {
        value.to_owned()
    } else {
        format!("…{}", value.chars().skip(count - limit).collect::<String>())
    }
}

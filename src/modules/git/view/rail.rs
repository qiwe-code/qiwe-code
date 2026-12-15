use super::iced::widget::column;
use super::*;
use crate::modules::git::actions::{
    Action, Message as Git, allowed,
    history::{Action as Read, Event as History, Target},
};
use crate::ui::icons::sized_icon;

pub(super) const WIDTH: f32 = 43.;

fn event(value: SelectionEvent) -> Message {
    Message::BranchSelection(value)
}

type Tool = (&'static str, Icon, Key, bool, Option<Message>);
pub(crate) fn tools(app: View<'_>) -> [Tool; 13] {
    let pane = &app.state.pane;

    let selected = pane
        .focused
        .as_ref()
        .or(app.state.branch.as_ref())
        .and_then(|key| {
            app.repository
                .as_ref()?
                .get(&key.root)?
                .branches
                .iter()
                .find(|b| b.reference == key.reference)
                .map(|b| (key, b))
        });
    let favorite = selected.is_some_and(|(k, _)| pane.favorites.contains(k));
    let choose = |action| {
        selected
            .filter(|(_, b)| allowed(action, b))
            .map(|(k, _)| Message::Git(Git::Choose(action, k.clone())))
    };
    let read = |action| {
        selected
            .filter(|(_, b)| action != Read::Compare || !b.current)
            .map(|(k, _)| history::event(History::Choose(Target::Branch(k.clone()), action)))
    };
    [
        (
            "git-new-branch",
            Icon::Plus,
            Key::GitNewBranch,
            false,
            choose(Action::Create),
        ),
        (
            "git-update",
            Icon::UpdateBranch,
            Key::GitUpdateSelected,
            false,
            choose(Action::Update),
        ),
        (
            "git-delete",
            Icon::Trash,
            Key::GitDelete,
            false,
            choose(Action::Delete),
        ),
        (
            "git-compare",
            Icon::SplitDiff,
            Key::GitCompare,
            false,
            read(Read::Compare),
        ),
        (
            "git-mine",
            Icon::Search,
            Key::GitMine,
            pane.mine.is_some(),
            Some(event(SelectionEvent::Mine)),
        ),
        (
            "git-fetch",
            Icon::Fetch,
            Key::GitFetchAll,
            false,
            Some(Message::Git(Git::Fetch)),
        ),
        (
            "git-favorite",
            Icon::Star,
            if favorite {
                Key::GitUnfavorite
            } else {
                Key::GitFavorite
            },
            favorite,
            selected.map(|(key, _)| event(SelectionEvent::Favorite(key.clone()))),
        ),
        (
            "git-tip",
            Icon::Locate,
            Key::GitHistoryTip,
            false,
            read(Read::Tip),
        ),
        (
            "git-pane-settings",
            Icon::Settings,
            Key::GitPaneSettings,
            pane.settings.is_some(),
            None,
        ),
        (
            "git-group",
            Icon::Folder,
            Key::BranchGroupPrefix,
            !pane.flat,
            Some(event(SelectionEvent::Group)),
        ),
        (
            "git-expand",
            Icon::ExpandLines,
            Key::GitExpandBranches,
            false,
            Some(event(SelectionEvent::Expand(true))),
        ),
        (
            "git-collapse",
            Icon::CollapseLines,
            Key::GitCollapseBranches,
            false,
            Some(event(SelectionEvent::Expand(false))),
        ),
        (
            "git-push",
            Icon::Upload,
            Key::GitPush,
            false,
            choose(Action::Push),
        ),
    ]
    .map(|(id, icon, key, active, msg)| {
        (
            id,
            icon,
            key,
            active,
            msg.filter(|_| !app.state.git_actions.pending),
        )
    })
}
pub(super) fn view<'a>(app: View<'a>, height: f32) -> Element<'a, Message> {
    let hidden = app.state.pane.hidden_ratio.is_some();
    let button_height = 26.;
    let item = |id, symbol, key, active, msg: Option<Message>| {
        let color = if msg.is_none() && !matches!(symbol, Icon::Settings | Icon::Down) {
            theme::FAINT
        } else if active && symbol == Icon::Star {
            theme::YELLOW
        } else if active {
            theme::BLUE
        } else {
            theme::MUTED
        };
        tooltip::view(
            container(
                button(
                    container(sized_icon(symbol, color, 17.))
                        .center_x(Length::Fill)
                        .center_y(button_height),
                )
                .padding(0)
                .width(Length::Fill)
                .style(theme::tree_item(active))
                .keyboard_action(app.state.widget_id(id), msg),
            )
            .id(id),
            text(app.i18n.text(key)).size(12),
            tooltip::Position::Right,
        )
    };
    let mut tools = column![
        item(
            "git-toggle-branches",
            if hidden { Icon::Right } else { Icon::Back },
            if hidden {
                Key::ShowBranches
            } else {
                Key::GitHideBranches
            },
            false,
            Some(event(SelectionEvent::CollapsePane))
        ),
        divider()
    ];
    if hidden {
        let label = iced::widget::canvas::Canvas::new(VerticalLabel(app.i18n.text(Key::Branches)))
            .width(24)
            .height(84);
        tools = tools.push(
            button(container(label).center_x(Length::Fill))
                .padding(0)
                .style(theme::action(false))
                .on_press(event(SelectionEvent::CollapsePane)),
        );
    } else {
        let actions = self::tools(app);
        // Include padding, gaps, separators and the collapse button.
        let step = button_height + tool_rail::GAP;
        let needed = |n: usize| {
            6. + (n + 1) as f32 * step - tool_rail::GAP
                + 3. * (1 + [8, 9, 12].into_iter().filter(|i| *i < n).count()) as f32
        };
        let count = (0..=actions.len())
            .rev()
            .find(|&n| needed(n) + if n < actions.len() { step } else { 0. } <= height)
            .unwrap_or(0);
        for (i, (id, symbol, key, active, msg)) in actions.into_iter().take(count).enumerate() {
            if [8, 9, 12].contains(&i) {
                tools = tools.push(divider());
            }
            let button = item(id, symbol, key, active, msg);
            tools = if symbol == Icon::Settings {
                tools.push(focus::menu_trigger(
                    app.state.widget_id("git-settings-action"),
                    button,
                    |p| event(SelectionEvent::Settings(Some(p))),
                ))
            } else {
                tools.push(button)
            };
        }
        if count < 13 {
            tools = tools.push(focus::menu_trigger(
                app.state.widget_id("git-more-action"),
                item("git-more-tools", Icon::Down, Key::BranchMore, false, None),
                move |p| {
                    Message::Log(crate::modules::git::log::Action::Tools(
                        app.state.log_id,
                        p,
                        count,
                    ))
                },
            ));
        }
    }
    focus::toolbar(tool_rail::view_with_width(
        "git-toolbar",
        "git-toolbar-scroll",
        tools,
        WIDTH,
    ))
}

pub(super) fn settings<'a>(app: View<'a>, base: Element<'a, Message>) -> Element<'a, Message> {
    let pane = &app.state.pane;
    let Some(point) = pane.settings else {
        return context_menu::idle(base);
    };
    context_menu::overlay(
        base,
        point,
        Size::new(310., 145.),
        move || {
            let option = |key, checked: bool, value| {
                context_menu::row(
                    row![ellipsis::text(app.i18n.text(key), 13.)]
                        .extend(checked.then(|| sized_icon(Icon::Check, theme::BLUE, 14.)))
                        .align_y(Alignment::Center),
                )
                .on_press(event(value))
            };
            column![
                container(
                    text(app.i18n.text(Key::GitSingleClick))
                        .size(12)
                        .style(theme::FAINT.text())
                )
                .padding([4, 10]),
                option(
                    Key::GitFilterBranch,
                    !pane.navigate,
                    SelectionEvent::Navigate(false)
                ),
                option(
                    Key::GitHistoryTip,
                    pane.navigate,
                    SelectionEvent::Navigate(true)
                ),
                context_menu::separator(),
                option(Key::BranchShowTags, !pane.hide_tags, SelectionEvent::Tags)
            ]
            .into()
        },
        event(SelectionEvent::Settings(None)),
    )
}

struct VerticalLabel(String);

impl iced::widget::canvas::Program<Message, iced::Theme> for VerticalLabel {
    type State = ();
    fn draw(
        &self,
        _: &(),
        renderer: &iced::Renderer,
        theme: &iced::Theme,
        bounds: iced::Rectangle,
        _: iced::mouse::Cursor,
    ) -> Vec<iced::widget::canvas::Geometry> {
        use super::iced::widget::canvas;
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        frame.translate(iced::Vector::new(bounds.width / 2., bounds.height / 2.));
        frame.rotate(-std::f32::consts::FRAC_PI_2);
        frame.fill_text(canvas::Text {
            content: self.0.clone(),
            font: theme::font(),
            size: 12.into(),
            color: theme::MUTED.resolve(theme),
            align_x: iced::alignment::Horizontal::Center.into(),
            align_y: iced::alignment::Vertical::Center,
            ..Default::default()
        });
        vec![frame.into_geometry()]
    }
}

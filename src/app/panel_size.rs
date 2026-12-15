//! Route keyboard resizing through the same messages as divider drags.

use super::{
    App, GitPanel, Message, Navigation, Panel, modules::deployment_message, outline,
    panel_motion::Slot,
};
use crate::{
    domain::workspace::{DiffView, FilePanel, Preferences},
    modules::{ModuleId, deployment},
};
use iced::widget::pane_grid::{Axis, Node, Pane, ResizeEvent};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Target {
    Spaces,
    Files,
    Deployment,
    Bottom,
    DiffBefore,
    GitBranches,
    GitFiles,
    Bookmarks,
    Structure,
}

impl Target {
    pub(crate) const ALL: [Self; 9] = [
        Self::Spaces,
        Self::Files,
        Self::Deployment,
        Self::Bottom,
        Self::DiffBefore,
        Self::GitBranches,
        Self::GitFiles,
        Self::Bookmarks,
        Self::Structure,
    ];
}

fn step(current: f32, delta: f32, min: f32, max: f32) -> Option<f32> {
    if !current.is_finite() {
        return None;
    }
    let current = current.clamp(min, max);
    let next = (current + delta).clamp(min, max);
    ((next - current).abs() > f32::EPSILON).then_some(next)
}

fn lower_pane(node: &Node, change: f32) -> Option<ResizeEvent> {
    let Node::Split {
        id,
        axis: Axis::Horizontal,
        ratio,
        ..
    } = *node
    else {
        return None;
    };
    // The split ratio describes the upper pane.
    Some(ResizeEvent {
        split: id,
        ratio: step(ratio, -change, 0.15, 0.85)?,
    })
}

// Closing Branches promotes the Commits and Files split to the root.
fn git_divider(node: &Node, pane: Pane, change: f32) -> Option<ResizeEvent> {
    let Node::Split {
        id,
        axis: Axis::Vertical,
        ratio,
        a,
        b,
    } = node
    else {
        return None;
    };
    let delta = match (a.as_ref(), b.as_ref()) {
        (Node::Pane(left), _) if *left == pane => change,
        (_, Node::Pane(right)) if *right == pane => -change,
        _ => return git_divider(a, pane, change).or_else(|| git_divider(b, pane, change)),
    };
    Some(ResizeEvent {
        split: *id,
        ratio: step(*ratio, delta, 0.12, 0.88)?,
    })
}

impl App {
    fn resize_git_column(&self, target: Target, share: f32) -> Option<Message> {
        if !self.module_enabled(ModuleId::Git) {
            return None;
        }
        let id = if self.preview().git_log {
            self.preview().id
        } else if self.animated_bottom_panes().is_none()
            && self
                .panes
                .iter()
                .any(|(_, pane)| matches!(pane, Panel::Module(ModuleId::Git)))
        {
            self.logs.active
        } else {
            return None;
        };
        let state = if id == 0 {
            if self.repository_error.is_some() || self.repository.is_none() {
                return None;
            }
            &self.modules.git
        } else {
            let log = self.logs.extra.get(&id)?;
            if log.file.is_some() || log.error.is_some() || log.repo.is_none() {
                return None;
            }
            &log.git
        };
        let (pane, _) = state.git_panes.iter().find(|(_, column)| {
            matches!(
                (target, column),
                (Target::GitBranches, GitPanel::Branches) | (Target::GitFiles, GitPanel::Files)
            )
        })?;
        let message = Message::ResizeGit(git_divider(state.git_panes.layout(), *pane, share)?);
        Some(if id == 0 {
            message
        } else {
            Message::LogEvent(id, Box::new(message))
        })
    }

    pub(crate) fn resize_panel_message(&self, target: Target, grow: bool) -> Option<Message> {
        if self.navigation == Navigation::Settings || !self.menu_actions_enabled() {
            return None;
        }
        let prefs = &self.workspace.preferences;
        let width = if grow { 32. } else { -32. };
        let share = if grow { 0.05 } else { -0.05 };
        Some(match target {
            Target::Spaces if self.can_resize_spaces_sidebar() => Message::ResizeSpacesSidebar(
                step(
                    prefs.spaces_sidebar_width,
                    width,
                    Preferences::MIN_SPACES_SIDEBAR_WIDTH,
                    Preferences::MAX_SPACES_SIDEBAR_WIDTH,
                )?,
                true,
            ),
            Target::Files
                if self.workspace.directory().is_some()
                    && self.file_panel_visible
                    && !self.file_panel_slide().2 =>
            {
                Message::ResizeFilePanel(
                    step(
                        prefs.file_panel_width,
                        width,
                        Preferences::MIN_FILE_PANEL_WIDTH,
                        Preferences::MAX_FILE_PANEL_WIDTH,
                    )?,
                    true,
                )
            }
            Target::Deployment
                if self.module_open(ModuleId::Deployment)
                    && !self.panel_moving(Slot::Deployment) =>
            {
                deployment_message(deployment::Event::Resize(
                    step(prefs.deployment_panel_width, width, 220., 640.)?,
                    true,
                ))
            }
            Target::Bottom if self.animated_bottom_panes().is_none() => {
                Message::Resize(lower_pane(self.panes.layout(), share)?)
            }
            Target::GitBranches | Target::GitFiles => self.resize_git_column(target, share)?,
            Target::Bookmarks | Target::Structure
                if self.workspace.directory().is_some() && !self.file_panel_slide().2 =>
            {
                if !matches!(
                    (target, self.lower_file_panel()?),
                    (Target::Bookmarks, FilePanel::Bookmarks)
                        | (Target::Structure, FilePanel::Structure)
                ) {
                    return None;
                }
                Message::Outline(outline::Event::Resize(lower_pane(
                    self.outline.dock.panes.layout(),
                    share,
                )?))
            }
            Target::DiffBefore if prefs.diff_view == DiffView::SideBySide => {
                let preview = self.preview();
                if preview.git_log
                    || preview.document.as_ref()?.comparison.is_none()
                    || (!self.is_editable_comparison()
                        && (self.editor_buffer().is_some()
                            || preview.error.is_some()
                            || preview.image.is_some()
                            || (preview.loading && preview.awaiting_editor())))
                {
                    return None;
                }
                let min = Preferences::MIN_DIFF_PANE_SHARE;
                Message::ResizeDiff {
                    id: preview.id,
                    before_share: step(prefs.diff_before_share, share, min, 1. - min)?,
                    finished: true,
                }
            }
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests;

//! Share source-tab labels and measured widths with tab scrolling.

use super::{ellipsis, theme};
use std::path::Path;

pub(crate) fn for_tab(app: &crate::app::App, tab: &crate::app::tabs::Preview) -> String {
    let options = app.workspace.preferences.editor_tabs;
    fn name(title: &str, hide: bool) -> Option<&std::ffi::OsStr> {
        let path = Path::new(title);
        if hide {
            path.file_stem()
        } else {
            path.file_name()
        }
    }
    let title = name(&tab.title, options.hide_extensions)
        .and_then(|n| n.to_str())
        .unwrap_or(&tab.title);
    let mut result = label(title, tab.label_revision());
    if options.show_directory
        && app.tabs.files.iter().any(|other| {
            other.id != tab.id
                && name(&other.title, options.hide_extensions)
                    == name(&tab.title, options.hide_extensions)
                && other.path != tab.path
        })
        && let Some(parent) = tab
            .path
            .as_deref()
            .and_then(Path::parent)
            .and_then(Path::file_name)
    {
        result.push_str(" · ");
        result.push_str(&label(&parent.to_string_lossy(), None));
    }
    result
}

pub(crate) fn label(title: &str, revision: Option<&str>) -> String {
    let filename = Path::new(title)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(title);
    let filename = if filename.chars().count() > theme::FILE_TAB_NAME_LIMIT {
        format!(
            "{}…",
            filename
                .chars()
                .take(theme::FILE_TAB_NAME_LIMIT - 1)
                .collect::<String>()
        )
    } else {
        filename.to_owned()
    };
    if let Some(revision) = revision {
        format!(
            "{filename} · {}",
            revision.chars().take(7).collect::<String>()
        )
    } else {
        filename
    }
}

pub(crate) fn width(label: &str) -> f32 {
    let text = ellipsis::measured_width(label, theme::FILE_TAB_TEXT_SIZE).ceil();
    (text
        + theme::FILE_TAB_ICON_WIDTH
        + theme::FILE_TAB_LABEL_GAP
        + theme::FILE_TAB_PADDING * 2.
        + theme::FILE_TAB_CLOSE_WIDTH
        + theme::FILE_TAB_END_GAP
        + 2.)
        .max(theme::FILE_TAB_MIN_WIDTH)
}

#[cfg(test)]
mod tests;

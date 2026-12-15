mod auth;
mod dependencies;
mod diff;
mod file_menu;
pub(crate) mod git;
mod git_actions;
mod header_projects;
mod header_repositories;
mod line_navigation;
#[cfg(any(target_os = "windows", test))]
pub(crate) mod menu_bar;
mod nestjs;
mod problems;
use crate::ui::modal;
pub(crate) mod pipelines;
mod project_add;
mod search_everywhere;
pub(crate) mod settings;
mod space_form;
mod tab_menu;
mod unified;
mod working_changes;
pub(crate) mod workspace;

pub(crate) mod text_search;

//! Merge bounded history streams while preserving each repository's topology.

use super::{Failure, HISTORY_PAGE_SIZE, discovery, load_history, load_metadata, populate_history};
use crate::domain::repository::project::{
    BranchKey, HistorySource, ProjectHistoryCursor, ProjectHistoryPage, RepositorySet,
    ScopedCommit, assign_graph,
};
use std::path::PathBuf;

#[cfg(test)]
async fn load_project(
    directory: PathBuf,
    selection: Option<BranchKey>,
) -> Result<RepositorySet, Failure> {
    load_project_with_options(Default::default(), directory, selection).await
}
pub(crate) async fn load_project_with_options(
    options: super::HistoryOptions,
    directory: PathBuf,
    selection: Option<BranchKey>,
) -> Result<RepositorySet, Failure> {
    let discovery = discovery::discover(&directory).await?;
    let mut failures = discovery.failures;
    let multiple = discovery.roots.len() > 1;
    let mut repositories = Vec::new();
    for root in discovery.roots {
        match load_metadata(root.clone()).await {
            Ok(repo) => repositories.push(repo),
            Err(error) => failures.push((root, error)),
        }
    }
    // Resolve the filter first. A missing branch must restore the complete project history.
    let mut selected = None;
    if let Some(key) = selection
        && let Some(repo) = repositories.iter_mut().find(|repo| repo.root == key.root)
        && repo
            .branches
            .iter()
            .any(|branch| branch.reference == key.reference)
    {
        populate_history(repo, Some(&key.reference), false, options).await?;
        selected = Some(key);
    }
    if selected.is_none() {
        let mut loaded = Vec::with_capacity(repositories.len());
        for mut repo in repositories {
            match populate_history(&mut repo, None, multiple, options).await {
                Ok(()) => loaded.push(repo),
                Err(error) => failures.push((repo.root, error)),
            }
        }
        repositories = loaded;
    }
    let Some(first) = repositories.first() else {
        return Err(failures
            .first()
            .map_or(Failure::NotRepository, |(_, error)| *error));
    };
    let active_root = selected
        .as_ref()
        .map_or_else(|| first.root.clone(), |key| key.root.clone());
    let sources = repositories
        .iter_mut()
        .filter(|repo| selected.as_ref().is_none_or(|key| repo.root == key.root))
        .map(|repo| HistorySource {
            root: repo.root.clone(),
            buffered: std::mem::take(&mut repo.commits).into(),
            next: repo.next_history.take(),
        })
        .collect();
    let history = load_project_history(ProjectHistoryCursor {
        options,
        sources,
        lanes: Vec::new(),
    })
    .await?;
    Ok(RepositorySet {
        repositories,
        active_root,
        commits: history.commits,
        next_history: history.next,
        failures,
    })
}

pub(crate) async fn load_project_history(
    mut cursor: ProjectHistoryCursor,
) -> Result<ProjectHistoryPage, Failure> {
    let mut commits = Vec::with_capacity(HISTORY_PAGE_SIZE);
    while commits.len() < HISTORY_PAGE_SIZE {
        // Refill before choosing a head so older rows never precede an unread newer page.
        for source in &mut cursor.sources {
            if source.buffered.is_empty()
                && let Some(next) = source.next.take()
            {
                let page = load_history(source.root.clone(), next).await?;
                source.buffered = page.commits.into();
                source.next = page.next;
            }
        }
        let source = cursor
            .sources
            .iter_mut()
            .filter(|source| !source.buffered.is_empty())
            .max_by(|left, right| {
                left.buffered
                    .front()
                    .unwrap()
                    .timestamp
                    .cmp(&right.buffered.front().unwrap().timestamp)
                    .then_with(|| right.root.cmp(&left.root))
            });
        let Some(source) = source else { break };
        commits.push(ScopedCommit {
            root: source.root.clone(),
            commit: source.buffered.pop_front().unwrap(),
        });
    }
    if !cursor.options.no_merges {
        cursor.lanes = assign_graph(&mut commits, cursor.lanes, cursor.options.first_parent);
    }
    let more = cursor
        .sources
        .iter()
        .any(|source| !source.buffered.is_empty() || source.next.is_some());
    Ok(ProjectHistoryPage {
        commits,
        next: more.then_some(cursor),
    })
}

#[cfg(test)]
mod tests;

/// Read provider endpoints without loading Git history or branch lists.
pub(crate) async fn load_project_remotes(directory: PathBuf) -> Result<RepositorySet, Failure> {
    let found = discovery::discover(&directory).await?;
    let mut failures = found.failures;
    let mut repositories = Vec::new();
    for root in found.roots {
        match super::load_remote(root.clone()).await {
            Ok(repository) => repositories.push(repository),
            Err(error) => failures.push((root, error)),
        }
    }
    let active_root = repositories
        .first()
        .ok_or(Failure::NotRepository)?
        .root
        .clone();
    Ok(RepositorySet {
        repositories,
        active_root,
        commits: Vec::new(),
        next_history: None,
        failures,
    })
}

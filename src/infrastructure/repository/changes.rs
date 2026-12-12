//! Read working-tree status and bounded source versions for comparison.

use super::{blob, discovery, git, valid_id, workspace};
use crate::domain::{
    Failure,
    changes::{FileChange, FileStatus, Source, Worktree},
    repository::{ChangedFile, Commit},
};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

fn status_entries(bytes: &[u8]) -> impl Iterator<Item = (&str, FileStatus, Option<&str>)> {
    let mut fields = bytes.split(|byte| *byte == 0);
    std::iter::from_fn(move || {
        loop {
            let field = fields.next()?;
            if field.len() < 4 {
                continue;
            }
            let xy = &field[..2];
            let renamed = xy.contains(&b'R') || xy.contains(&b'C');
            let original = renamed
                .then(|| fields.next())
                .flatten()
                .and_then(|path| std::str::from_utf8(path).ok());
            let Ok(path) = std::str::from_utf8(&field[3..]) else {
                continue;
            };
            let status = if xy == b"!!" {
                FileStatus::Ignored
            } else if xy == b"??" {
                FileStatus::Untracked
            } else if xy.contains(&b'U') || xy == b"AA" || xy == b"DD" {
                FileStatus::Conflict
            } else if xy.contains(&b'D') {
                FileStatus::Deleted
            } else if renamed {
                FileStatus::Renamed
            } else if xy.contains(&b'A') {
                FileStatus::Added
            } else if xy.contains(&b'M') || xy.contains(&b'T') {
                FileStatus::Modified
            } else {
                continue;
            };
            return Some((path, status, original));
        }
    })
}

fn parse_status(bytes: &[u8], root: &Path) -> BTreeMap<PathBuf, FileChange> {
    status_entries(bytes)
        .map(|(path, status, original)| {
            (
                root.join(path),
                FileChange {
                    status,
                    original: original.map(|old| root.join(old)),
                },
            )
        })
        .collect()
}

async fn status_bytes(root: &Path) -> Result<Vec<u8>, Failure> {
    git(
        root,
        &["status", "--porcelain=v1", "-z", "--untracked-files=all"],
    )
    .await
}

pub(crate) async fn has_working_changes(directory: &Path) -> Result<bool, Failure> {
    let discovery = discovery::discover(directory).await?;
    let mut failure = discovery.failures.first().map(|(_, error)| *error);
    for root in &discovery.roots {
        match status_bytes(root).await {
            Ok(bytes) => {
                let mut entries = status_entries(&bytes);
                let changed = if discovery.roots.len() == 1 && root == &discovery.scope {
                    entries.next().is_some()
                } else {
                    entries.any(|(path, _, _)| {
                        let path = root.join(path);
                        path.starts_with(&discovery.scope)
                            && discovery::owner(&discovery.roots, &path) == Some(root)
                    })
                };
                if changed {
                    return Ok(true);
                }
            }
            Err(error) => {
                failure.get_or_insert(error);
            }
        }
    }
    failure.map_or(Ok(false), Err)
}

pub(crate) async fn working_status(directory: PathBuf) -> Result<Worktree, Failure> {
    let discovery = discovery::discover(&directory).await?;
    let mut files = BTreeMap::new();
    let mut ignored = std::collections::BTreeSet::new();
    let mut roots = Vec::new();
    let mut operations = BTreeMap::new();
    let mut failures = discovery.failures;
    for root in &discovery.roots {
        let status_read = git(
            root,
            &[
                "status",
                "--porcelain=v1",
                "-z",
                "--untracked-files=all",
                "--ignored=matching",
            ],
        );
        let (status_read, operation) = tokio::join!(status_read, super::operation::current(root));
        if let Ok(Some(operation)) = operation {
            operations.insert(root.clone(), operation);
        }
        let bytes = match status_read {
            Ok(bytes) => bytes,
            Err(error) => {
                failures.push((root.clone(), error));
                continue;
            }
        };
        roots.push(
            root.strip_prefix(&discovery.scope)
                .map_or_else(|_| directory.clone(), |path| directory.join(path)),
        );
        let entries = parse_status(&bytes, root);
        if let Some(operation) = operations.get_mut(root) {
            operation.blocked = entries
                .values()
                .any(|change| change.status == FileStatus::Conflict);
        }
        for (path, mut change) in entries {
            if discovery::owner(&discovery.roots, &path) != Some(root) {
                continue;
            }
            if change.status == FileStatus::Ignored && discovery.scope.starts_with(&path) {
                ignored.insert(directory.clone());
            }
            let Ok(relative) = path.strip_prefix(&discovery.scope) else {
                continue;
            };
            if change.status == FileStatus::Ignored {
                ignored.insert(directory.join(relative));
                continue;
            }
            change.original = change.original.and_then(|path| {
                path.strip_prefix(&discovery.scope)
                    .ok()
                    .map(|path| directory.join(path))
            });
            files.insert(directory.join(relative), change);
        }
    }
    if roots.is_empty() {
        return Err(failures.first().map_or(Failure::Read, |(_, error)| *error));
    }
    let mut status = Worktree::new(&directory, files);
    status.operations = operations;
    status.ignored = ignored;
    status.roots = roots;
    status.failures = failures;
    status.comparison_scope = Some(discovery.scope);
    status.comparison_roots = discovery.roots;
    Ok(status)
}

pub(super) async fn baseline(
    root: &Path,
    revision: &str,
    path: &str,
) -> Result<Option<String>, Failure> {
    if !valid_id(revision) {
        return Err(Failure::Read);
    }
    let entry = git(
        root,
        &[
            "--literal-pathspecs",
            "ls-tree",
            "-l",
            "-z",
            revision,
            "--",
            path,
        ],
    )
    .await?;
    if entry.is_empty() {
        return Ok(None);
    }
    let (metadata, _) = entry.split_at(
        entry
            .iter()
            .position(|byte| *byte == b'\t')
            .ok_or(Failure::Read)?,
    );
    let mut fields = std::str::from_utf8(metadata)
        .map_err(|_| Failure::Read)?
        .split_ascii_whitespace();
    // Submodule entries contain commit objects instead of source blobs.
    if fields.nth(1) != Some("blob") {
        return Ok(None);
    }
    let object = fields
        .next()
        .filter(|id| valid_id(id))
        .ok_or(Failure::Read)?;
    let size = fields
        .next()
        .and_then(|size| size.parse::<u64>().ok())
        .ok_or(Failure::Read)?;
    if size > workspace::PREVIEW_LIMIT {
        return Err(Failure::TooLarge);
    }
    workspace::decode(git(root, &["cat-file", "blob", object]).await?).map(Some)
}

/// Retain one bounded baseline, keyed by repository, immutable revision, and original path.
#[derive(Default)]
pub(crate) struct BaselineCache {
    key: Option<(PathBuf, String, String)>,
    text: Option<String>,
}

pub(crate) struct WorkingSnapshot {
    scope: PathBuf,
    roots: Vec<PathBuf>,
    change: Option<FileChange>,
    failures: Vec<(PathBuf, Failure)>,
}

pub(crate) fn working_snapshot(status: &Worktree, path: &Path) -> Option<WorkingSnapshot> {
    Some(WorkingSnapshot {
        scope: status.comparison_scope.clone()?,
        roots: status.comparison_roots.clone(),
        change: status.files.get(path).cloned(),
        failures: status.failures.clone(),
    })
}

pub(crate) async fn working_file_cached(
    directory: PathBuf,
    path: PathBuf,
    snapshot: WorkingSnapshot,
    cache: std::sync::Arc<tokio::sync::Mutex<BaselineCache>>,
) -> Result<Source, Failure> {
    let text = workspace::read(directory.clone(), path.clone()).await;
    let deleted = text.is_err()
        && matches!(tokio::fs::try_exists(&path).await, Ok(false))
        && snapshot
            .change
            .as_ref()
            .is_some_and(|change| change.status == FileStatus::Deleted);
    if !deleted && let Err(error) = text {
        return Err(error);
    }
    let previous = cached_baseline(&directory, &path, &snapshot, cache).await;
    if deleted {
        let previous = previous?.ok_or(Failure::Read)?;
        return Ok(Source {
            text: previous.clone(),
            previous: Some(previous),
            deleted: true,
            ..Source::default()
        });
    }
    Ok(Source {
        text: text?,
        comparison_failed: previous.is_err(),
        previous: previous.ok().flatten(),
        ..Source::default()
    })
}

pub(crate) async fn cached_baseline(
    directory: &Path,
    path: &Path,
    snapshot: &WorkingSnapshot,
    cache: std::sync::Arc<tokio::sync::Mutex<BaselineCache>>,
) -> Result<Option<String>, Failure> {
    let absolute = snapshot
        .scope
        .join(path.strip_prefix(directory).map_err(|_| Failure::Read)?);
    if snapshot
        .failures
        .iter()
        .any(|(failed, _)| absolute.starts_with(failed))
    {
        return Err(Failure::Read);
    }
    let Some(root) = discovery::owner(&snapshot.roots, &absolute) else {
        return Ok(None);
    };
    let head = git(root, &["rev-parse", "--revs-only", "HEAD"]).await?;
    let head = String::from_utf8(head).map_err(|_| Failure::Read)?;
    let Some(head) = head.lines().find(|line| valid_id(line)) else {
        return Ok(snapshot.change.as_ref().map(|_| String::new()));
    };
    let original = snapshot
        .change
        .as_ref()
        .and_then(|change| change.original.as_deref())
        .unwrap_or(path);
    let absolute = snapshot.scope.join(
        original
            .strip_prefix(directory)
            .map_err(|_| Failure::Read)?,
    );
    let relative = absolute
        .strip_prefix(root)
        .map_err(|_| Failure::Read)?
        .components()
        .map(|part| part.as_os_str().to_str().ok_or(Failure::Read))
        .collect::<Result<Vec<_>, _>>()?
        .join("/");
    let key = (root.clone(), head.to_owned(), relative);
    let mut cache = cache.lock().await;
    if cache.key.as_ref() != Some(&key) {
        let text = baseline(root, head, &key.2).await?;
        cache.key = Some(key);
        cache.text = text;
    }
    Ok(cache
        .text
        .clone()
        .or_else(|| snapshot.change.as_ref().map(|_| String::new())))
}

async fn working_baseline(directory: &Path, path: &Path) -> Result<Option<String>, Failure> {
    let discovery = match discovery::discover(directory).await {
        Ok(discovery) => discovery,
        Err(Failure::NotRepository | Failure::MissingTool) => return Ok(None),
        Err(error) => return Err(error),
    };
    let absolute = discovery
        .scope
        .join(path.strip_prefix(directory).map_err(|_| Failure::Read)?);
    let Some(root) = discovery::owner(&discovery.roots, &absolute) else {
        return Ok(None);
    };
    // A path filter hides the deleted side of staged renames.
    let (status, head) = tokio::try_join!(
        git(
            root,
            &["status", "--porcelain=v1", "-z", "--untracked-files=no"],
        ),
        git(root, &["rev-parse", "--revs-only", "HEAD"]),
    )?;
    let relative = absolute
        .strip_prefix(root)
        .map_err(|_| Failure::Read)?
        .components()
        .map(|part| part.as_os_str().to_str().ok_or(Failure::Read))
        .collect::<Result<Vec<_>, _>>()?
        .join("/");
    let change = status_entries(&status).find(|(path, _, _)| *path == relative);
    let head = String::from_utf8(head).map_err(|_| Failure::Read)?;
    if let Some(head) = head.lines().find(|line| valid_id(line)) {
        let old_path = change
            .and_then(|(_, _, original)| original)
            .unwrap_or(&relative);
        if let Some(before) = baseline(root, head, old_path).await? {
            return Ok(Some(before));
        }
    }
    if change.is_some() {
        return Ok(Some(String::new()));
    }
    let untracked = git(
        root,
        &[
            "--literal-pathspecs",
            "ls-files",
            "--others",
            "--exclude-standard",
            "-z",
            "--",
            &relative,
        ],
    )
    .await?;
    Ok((untracked.strip_suffix(&[0]) == Some(relative.as_bytes())).then(String::new))
}

pub(crate) async fn working_file(directory: PathBuf, path: PathBuf) -> Result<Source, Failure> {
    let text = working_text(directory.clone(), path.clone()).await?;
    Ok(working_comparison(directory, path, text).await)
}

pub(crate) async fn working_text(directory: PathBuf, path: PathBuf) -> Result<String, Failure> {
    match workspace::read(directory.clone(), path.clone()).await {
        Ok(text) => Ok(text),
        Err(error) => {
            if error == Failure::Read
                && !tokio::fs::try_exists(&path)
                    .await
                    .map_err(|_| Failure::Read)?
            {
                let status = working_status(directory.clone()).await?;
                if status
                    .files
                    .get(&path)
                    .is_some_and(|change| change.status == FileStatus::Deleted)
                {
                    return working_baseline(&directory, &path)
                        .await?
                        .ok_or(Failure::Read);
                }
            }
            Err(error)
        }
    }
}

pub(crate) async fn working_page(
    directory: PathBuf,
    path: PathBuf,
    cursor: crate::domain::changes::TextCursor,
    version: Option<(u64, u128)>,
) -> Result<(String, crate::domain::changes::TextPage), Failure> {
    if tokio::fs::try_exists(&path)
        .await
        .map_err(|_| Failure::Read)?
    {
        return workspace::pages::read(directory, path, cursor, version).await;
    }
    let status = working_status(directory.clone()).await?;
    if status
        .files
        .get(&path)
        .is_none_or(|change| change.status != FileStatus::Deleted)
    {
        return Err(Failure::Read);
    }
    let discovery = discovery::discover(&directory).await?;
    let absolute = discovery
        .scope
        .join(path.strip_prefix(&directory).map_err(|_| Failure::Read)?);
    let root = discovery::owner(&discovery.roots, &absolute).ok_or(Failure::Read)?;
    let relative = absolute
        .strip_prefix(root)
        .map_err(|_| Failure::Read)?
        .components()
        .map(|part| part.as_os_str().to_str().ok_or(Failure::Read))
        .collect::<Result<Vec<_>, _>>()?
        .join("/");
    let head = git(root, &["rev-parse", "--verify", "HEAD"]).await?;
    let head = String::from_utf8(head).map_err(|_| Failure::Read)?;
    super::blob_page(root.clone(), head.trim().to_owned(), relative, cursor).await
}

pub(crate) async fn working_comparison(directory: PathBuf, path: PathBuf, text: String) -> Source {
    let comparison = working_baseline(&directory, &path).await;
    let deleted = matches!(tokio::fs::try_exists(&path).await, Ok(false))
        && comparison.as_ref().is_ok_and(|before| before.is_some());
    Source {
        text,
        deleted,
        comparison_failed: comparison.is_err(),
        previous: comparison.ok().flatten(),
    }
}

pub(crate) async fn commit_text(
    root: PathBuf,
    commit: Commit,
    file: ChangedFile,
) -> Result<String, Failure> {
    if file.status == 'D' {
        let parent = commit.parents.first().ok_or(Failure::Read)?;
        return blob(root, parent.clone(), file.path).await;
    }
    blob(root, commit.id, file.path).await
}

pub(crate) async fn commit_comparison(
    root: PathBuf,
    commit: Commit,
    file: ChangedFile,
    text: String,
) -> Source {
    if file.status == 'D' {
        return Source {
            text,
            deleted: true,
            ..Source::default()
        };
    }
    let previous = if let Some(parent) = commit.parents.first() {
        baseline(
            &root,
            parent,
            file.original.as_deref().unwrap_or(&file.path),
        )
        .await
        .map(|text| Some(text.unwrap_or_default()))
    } else {
        Ok(Some(String::new()))
    };
    Source {
        text,
        comparison_failed: previous.is_err(),
        previous: previous.ok().flatten(),
        ..Source::default()
    }
}

#[cfg(test)]
async fn commit_file(root: PathBuf, commit: Commit, file: ChangedFile) -> Result<Source, Failure> {
    let text = commit_text(root.clone(), commit.clone(), file.clone()).await?;
    Ok(commit_comparison(root, commit, file, text).await)
}

#[cfg(test)]
mod tests;

//! Inspect the worktree-specific Git directory, including linked worktrees.
use super::{Failure, git, valid_id};
use crate::domain::changes::{InProgress, OperationKind};
use std::path::{Path, PathBuf};

async fn directory(root: &Path) -> Result<PathBuf, Failure> {
    let path = root.join(".git");
    if tokio::fs::metadata(&path).await.is_ok_and(|m| m.is_dir()) {
        return Ok(path);
    }
    let bytes = git(root, &["rev-parse", "--absolute-git-dir"]).await?;
    Ok(PathBuf::from(
        String::from_utf8(bytes)
            .map_err(|_| Failure::Read)?
            .trim_end_matches(['\r', '\n']),
    ))
}

async fn detect(root: &Path) -> Result<Option<(OperationKind, PathBuf)>, Failure> {
    use OperationKind::*;
    let dir = directory(root).await?;
    tokio::task::spawn_blocking(move || {
        for (name, kind) in [
            ("rebase-merge", Rebase),
            ("rebase-apply/applying", Apply),
            ("rebase-apply", Rebase),
            ("MERGE_HEAD", Merge),
            ("CHERRY_PICK_HEAD", Pick),
            ("REVERT_HEAD", Revert),
            ("sequencer", Sequence),
            ("BISECT_START", Bisect),
        ] {
            let path = dir.join(name);
            if path.try_exists().map_err(|_| Failure::Read)? {
                return Ok(Some((kind, path)));
            }
        }
        Ok(None)
    })
    .await
    .map_err(|_| Failure::Read)?
}

pub(crate) async fn operation_kind(root: &Path) -> Result<Option<OperationKind>, Failure> {
    Ok(detect(root).await?.map(|(kind, _)| kind))
}

async fn number(path: PathBuf) -> Option<usize> {
    let info = tokio::fs::symlink_metadata(&path).await.ok()?;
    if !info.is_file() || info.len() > 32 {
        return None;
    }
    tokio::fs::read_to_string(path)
        .await
        .ok()?
        .trim()
        .parse()
        .ok()
}

pub(super) async fn current(root: &Path) -> Result<Option<InProgress>, Failure> {
    let Some((kind, path)) = detect(root).await? else {
        return Ok(None);
    };
    let step = if kind == OperationKind::Rebase {
        let (a, b) = if path.ends_with("rebase-merge") {
            ("msgnum", "end")
        } else {
            ("next", "last")
        };
        let (a, b) = tokio::join!(number(path.join(a)), number(path.join(b)));
        a.zip(b).filter(|(a, b)| *a > 0 && a <= b)
    } else {
        None
    };
    let bytes = git(root, &["rev-parse", "--revs-only", "HEAD"]).await?;
    let head = String::from_utf8(bytes).map_err(|_| Failure::Read)?;
    let head = head
        .lines()
        .find(|id| valid_id(id))
        .unwrap_or_default()
        .to_owned();
    Ok(Some(InProgress {
        kind,
        step,
        head,
        blocked: true,
    }))
}

//! Limit writes to explicit, repository-relative literal paths.
use super::{WRITE_LOCK, run, run_bytes};
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone)]
pub(crate) struct Draft {
    pub message: String,
    pub author: String,
    pub sign: bool,
    pub check: bool,
    pub amend: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Problem {
    Failed,
    Changed,
    Whitespace,
    Unsafe,
}

pub(crate) async fn history(root: &Path) -> Result<Vec<(String, String)>, Problem> {
    let log = run(root, &["log", "-20", "-z", "--format=%H%x00%B"])
        .await
        .map_err(|_| Problem::Failed)?;
    let mut fields = log.split_terminator('\0');
    let mut result = Vec::new();
    while let (Some(hash), Some(body)) = (fields.next(), fields.next()) {
        result.push((hash.to_owned(), body.trim_end().to_owned()));
    }
    Ok(result)
}

pub(crate) async fn apply(
    root: &Path,
    paths: &[PathBuf],
    draft: Option<Draft>,
) -> Result<(), Problem> {
    let _guard = WRITE_LOCK.lock().await;
    if super::history::unfinished(root)
        .await
        .map_err(|_| Problem::Failed)?
        .is_some()
    {
        return Err(Problem::Changed);
    }
    let mut names = Vec::new();
    for path in paths {
        let relative = path.strip_prefix(root).map_err(|_| Problem::Unsafe)?;
        if relative.as_os_str().is_empty()
            || relative
                .components()
                .any(|c| !matches!(c, Component::Normal(_)))
            || path.is_dir()
        {
            return Err(Problem::Unsafe);
        }
        names.push(
            relative
                .components()
                .map(|c| c.as_os_str().to_str().ok_or(Problem::Unsafe))
                .collect::<Result<Vec<_>, _>>()?
                .join("/"),
        );
    }
    if names.is_empty() && draft.as_ref().is_none_or(|d| d.amend.is_none()) {
        return Err(Problem::Unsafe);
    }
    let names = names.iter().map(String::as_str).collect::<Vec<_>>();
    let invoke = async |args: &[&str], files: &[&str]| {
        let mut cmd = vec!["--literal-pathspecs"];
        cmd.extend_from_slice(args);
        cmd.push("--");
        cmd.extend_from_slice(files);
        run_bytes(root, &cmd).await.map_err(|_| Problem::Failed)
    };
    let Some(draft) = draft else {
        // Do not remove added or untracked files, including paths that changed after confirmation.
        let tracked = invoke(&["ls-tree", "-r", "-z", "--name-only", "HEAD"], &names).await?;
        let listed: std::collections::BTreeSet<_> = tracked.split(|b| *b == 0).collect();
        if names.iter().any(|p| !listed.contains(p.as_bytes())) {
            return Err(Problem::Unsafe);
        }
        invoke(
            &["restore", "--source=HEAD", "--staged", "--worktree"],
            &names,
        )
        .await?;
        return Ok(());
    };
    if draft.message.trim().is_empty() {
        return Err(Problem::Unsafe);
    }
    let mut args = vec!["commit", "--only", "-m", &draft.message];
    if let Some(expected) = draft.amend {
        if run(root, &["rev-parse", "HEAD"])
            .await
            .map_err(|_| Problem::Failed)?
            .trim()
            != expected
        {
            return Err(Problem::Changed);
        }
        args.push("--amend");
    }
    if draft.sign {
        args.push("--signoff")
    }
    if !draft.author.trim().is_empty() {
        args.extend(["--author", draft.author.trim()]);
    }
    // Intent-to-add lets commit --only include new files without staging their contents.
    let new = if names.is_empty() {
        Vec::new()
    } else {
        invoke(
            &["ls-files", "-z", "--others", "--exclude-standard"],
            &names,
        )
        .await?
    };
    let added: Vec<_> = new
        .split(|b| *b == 0)
        .filter(|p| !p.is_empty())
        .map(|p| std::str::from_utf8(p).map_err(|_| Problem::Unsafe))
        .collect::<Result<_, _>>()?;
    if added.iter().any(|p| !names.contains(p)) {
        return Err(Problem::Unsafe);
    }
    if !added.is_empty() {
        invoke(&["add", "-N"], &added).await?;
    }
    let result = if draft.check
        && !names.is_empty()
        && invoke(&["diff", "--check", "HEAD"], &names).await.is_err()
    {
        Err(Problem::Whitespace)
    } else {
        invoke(&args, &names).await.map(|_| ())
    };
    if result.is_err() && !added.is_empty() {
        invoke(&["reset", "-q"], &added).await?;
    }
    result
}

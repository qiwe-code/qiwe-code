//! Execute explicit Git operations using validated references and bounded processes.

pub(crate) mod commit;
pub(crate) mod history;

use crate::domain::git::{Error, Operation};
use crate::infrastructure::process;
use std::path::{Path, PathBuf};

#[cfg(target_os = "macos")]
const GIT_ENV: &[(&str, &str)] = &[
    ("GIT_ASKPASS", "/usr/bin/false"),
    (
        "GIT_SSH_COMMAND",
        "/usr/bin/ssh -o BatchMode=yes -o UseKeychain=no",
    ),
    ("GIT_SSH_VARIANT", "ssh"),
    ("SSH_ASKPASS_REQUIRE", "never"),
];
#[cfg(not(target_os = "macos"))]
const GIT_ENV: &[(&str, &str)] = &[];

static WRITE_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

async fn run(root: &Path, args: &[&str]) -> Result<String, Error> {
    String::from_utf8(run_bytes(root, args).await?).map_err(|_| Error::Failed)
}

async fn run_bytes(root: &Path, args: &[&str]) -> Result<Vec<u8>, Error> {
    let mut options = vec![
        "--no-pager",
        "-c",
        "color.ui=false",
        "-c",
        "core.fsmonitor=false",
        "-c",
        "merge.autoStash=false",
        "-c",
        "rebase.autoStash=false",
        "-c",
        "rebase.updateRefs=false",
    ];
    // Helpers can open Keychain dialogs even when terminal prompts are disabled.
    #[cfg(target_os = "macos")]
    options.extend(["-c", "credential.helper="]);
    options.extend_from_slice(args);
    let mut env = GIT_ENV.to_vec();
    env.extend([("GIT_EDITOR", "true"), ("GIT_SEQUENCE_EDITOR", "true")]);
    process::run_with_env(
        "git",
        &options,
        Some(root),
        std::time::Duration::from_secs(180),
        &env,
    )
    .await
    .map_err(|_| Error::Failed)
}

async fn reference(root: &Path, value: &str) -> Result<(), Error> {
    if !["refs/heads/", "refs/remotes/", "refs/tags/"]
        .iter()
        .any(|prefix| value.starts_with(prefix))
    {
        return Err(Error::InvalidName);
    }
    run(root, &["check-ref-format", value])
        .await
        .map_err(|_| Error::InvalidName)?;
    run(root, &["show-ref", "--verify", "--quiet", value]).await?;
    Ok(())
}

async fn name(root: &Path, value: &str) -> Result<(), Error> {
    if value.is_empty() || value.starts_with('-') || value == "HEAD" {
        return Err(Error::InvalidName);
    }
    run(root, &["check-ref-format", &format!("refs/heads/{value}")])
        .await
        .map_err(|_| Error::InvalidName)?;
    Ok(())
}

async fn clean(root: &Path) -> Result<(), Error> {
    if !run_bytes(
        root,
        &["status", "--porcelain=v1", "-z", "--untracked-files=normal"],
    )
    .await?
    .is_empty()
    {
        return Err(Error::Dirty);
    }
    Ok(())
}

async fn remote(root: &Path, value: &str) -> Result<(), Error> {
    if !run(root, &["remote"])
        .await?
        .lines()
        .any(|item| item == value)
    {
        return Err(Error::InvalidName);
    }
    Ok(())
}

async fn remote_branch(root: &Path, value: &str) -> Result<(String, String), Error> {
    let remotes = run(root, &["remote"]).await?;
    let mut remotes = remotes.lines().collect::<Vec<_>>();
    remotes.sort_by_key(|name| std::cmp::Reverse(name.len()));
    for remote in remotes {
        if let Some(branch) = value.strip_prefix(&format!("refs/remotes/{remote}/")) {
            return Ok((remote.to_owned(), branch.to_owned()));
        }
    }
    Err(Error::InvalidName)
}

pub(crate) async fn execute(root: PathBuf, operation: Operation) -> Result<(), Error> {
    execute_checked(root, operation, None).await
}

pub(crate) async fn execute_checked(
    root: PathBuf,
    operation: Operation,
    expected: Option<(
        crate::modules::git::actions::history::Target,
        crate::modules::git::actions::history::Context,
    )>,
) -> Result<(), Error> {
    let _guard = WRITE_LOCK.lock().await;
    if let Some((target, context)) = expected
        && history::inspect(&target).await.map_err(|_| Error::Stale)? != context
    {
        return Err(Error::Stale);
    }
    if !matches!(operation, Operation::Fetch) && history::unfinished(&root).await?.is_some() {
        return Err(Error::Unfinished);
    }
    match operation {
        Operation::Fetch => {
            run(&root, &["fetch", "--all"]).await?;
        }
        Operation::Checkout(source) => {
            let (valid, status) = tokio::join!(reference(&root, &source), clean(&root));
            valid?;
            status?;
            if let Some(local) = source.strip_prefix("refs/heads/") {
                run(&root, &["switch", "--no-overwrite-ignore", "--", local]).await?;
            } else if source.starts_with("refs/remotes/") {
                let (_, branch) = remote_branch(&root, &source).await?;
                name(&root, &branch).await?;
                run(
                    &root,
                    &[
                        "switch",
                        "--no-overwrite-ignore",
                        "--track",
                        "--create",
                        &branch,
                        &source,
                    ],
                )
                .await?;
            } else {
                run(
                    &root,
                    &["switch", "--no-overwrite-ignore", "--detach", "--", &source],
                )
                .await?;
            }
        }
        Operation::Create {
            source,
            name: new,
            checkout,
        } => {
            reference(&root, &source).await?;
            name(&root, &new).await?;
            if checkout {
                clean(&root).await?;
                run(
                    &root,
                    &["switch", "--no-overwrite-ignore", "--create", &new, &source],
                )
                .await?;
            } else {
                run(&root, &["branch", "--", &new, &source]).await?;
            }
        }
        Operation::Update(source) => {
            reference(&root, &source).await?;
            if source.starts_with("refs/remotes/") {
                let (remote, _) = remote_branch(&root, &source).await?;
                run(&root, &["fetch", "--", &remote]).await?;
                return Ok(());
            }
            if !source.starts_with("refs/heads/") {
                return Err(Error::InvalidName);
            }
            let upstream = run(
                &root,
                &[
                    "for-each-ref",
                    "--format=%(upstream:remotename)%00%(upstream:remoteref)",
                    &source,
                ],
            )
            .await?;
            let (remote_name, upstream_ref) = upstream
                .trim_end()
                .split_once('\0')
                .ok_or(Error::MissingUpstream)?;
            if remote_name.is_empty() || !upstream_ref.starts_with("refs/heads/") {
                return Err(Error::MissingUpstream);
            }
            if remote_name != "." {
                remote(&root, remote_name).await?;
            }
            let current = run(&root, &["symbolic-ref", "--quiet", "HEAD"])
                .await
                .unwrap_or_default();
            if current.trim() == source {
                clean(&root).await?;
                run(
                    &root,
                    &[
                        "pull",
                        "--ff-only",
                        "--no-rebase",
                        "--no-autostash",
                        "--",
                        remote_name,
                        upstream_ref,
                    ],
                )
                .await?;
            } else {
                // Git rejects non-fast-forward updates and branches checked out in any worktree.
                run(
                    &root,
                    &[
                        "fetch",
                        "--no-tags",
                        "--",
                        remote_name,
                        &format!("{upstream_ref}:{source}"),
                    ],
                )
                .await?;
            }
        }
        Operation::Push {
            source,
            remote: target,
            name: destination,
        } => {
            reference(&root, &source).await?;
            if !source.starts_with("refs/heads/") {
                return Err(Error::InvalidName);
            }
            name(&root, &destination).await?;
            remote(&root, &target).await?;
            run(
                &root,
                &[
                    "-c",
                    &format!("remote.{target}.mirror=false"),
                    "push",
                    "--set-upstream",
                    "--no-follow-tags",
                    "--no-mirror",
                    "--",
                    &target,
                    &format!("{source}:refs/heads/{destination}"),
                ],
            )
            .await?;
        }
        Operation::Rename { source, name: new } => {
            reference(&root, &source).await?;
            name(&root, &new).await?;
            let old = source
                .strip_prefix("refs/heads/")
                .ok_or(Error::InvalidName)?;
            run(&root, &["branch", "--move", "--", old, &new]).await?;
        }
        Operation::Delete(source) => {
            reference(&root, &source).await?;
            if let Some(local) = source.strip_prefix("refs/heads/") {
                let current = run(&root, &["symbolic-ref", "--quiet", "HEAD"])
                    .await
                    .unwrap_or_default();
                if current.trim() == source {
                    return Err(Error::CurrentBranch);
                }
                let worktrees = run(&root, &["worktree", "list", "--porcelain", "-z"]).await?;
                if worktrees
                    .split('\0')
                    .any(|field| field.strip_prefix("branch ") == Some(source.as_str()))
                {
                    return Err(Error::BranchInWorktree);
                }
                run(&root, &["branch", "--delete", "--", local]).await?;
            } else if source.starts_with("refs/remotes/") {
                let (remote, branch) = remote_branch(&root, &source).await?;
                run(
                    &root,
                    &[
                        "-c",
                        &format!("remote.{remote}.mirror=false"),
                        "push",
                        "--no-follow-tags",
                        "--no-mirror",
                        "--",
                        &remote,
                        &format!(":refs/heads/{branch}"),
                    ],
                )
                .await?;
            } else {
                return Err(Error::InvalidName);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;

pub(crate) async fn mine(
    roots: Vec<PathBuf>,
) -> std::collections::BTreeSet<crate::domain::repository::project::BranchKey> {
    use crate::domain::repository::project::BranchKey;
    let mut keys = std::collections::BTreeSet::new();
    for root in roots {
        let Ok(email) = run(&root, &["config", "--get", "user.email"]).await else {
            continue;
        };
        let Ok(refs) = run(
            &root,
            &[
                "for-each-ref",
                "--format=%(refname)%00%(authoremail:trim)",
                "refs/heads",
                "refs/remotes",
            ],
        )
        .await
        else {
            continue;
        };
        for line in refs.lines() {
            if let Some((reference, author)) = line.split_once('\0')
                && !author.is_empty()
                && author.eq_ignore_ascii_case(email.trim())
            {
                keys.insert(BranchKey {
                    root: root.clone(),
                    reference: reference.to_owned(),
                });
            }
        }
    }
    keys
}

/// Apply only the inverse of the selected file patch, leaving the index untouched.
pub(crate) async fn revert_file(
    root: PathBuf,
    commit: crate::domain::repository::Commit,
    path: String,
) -> Result<(), Error> {
    use std::io::Write;
    let _guard = WRITE_LOCK.lock().await;
    if history::unfinished(&root).await?.is_some() {
        return Err(Error::Unfinished);
    }
    let original = crate::infrastructure::repository::changed_files(root.clone(), commit.clone())
        .await
        .map_err(|_| Error::Stale)?
        .into_iter()
        .find(|file| file.path == path)
        .ok_or(Error::Stale)?
        .original;
    let patch = crate::infrastructure::repository::patch_bytes(
        &root,
        &commit,
        &path,
        original.as_deref(),
        true,
    )
    .await
    .map_err(|_| Error::Stale)?;
    let mut file = tempfile::NamedTempFile::new().map_err(|_| Error::Stale)?;
    file.write_all(&patch).map_err(|_| Error::Stale)?;
    let mut args = vec![
        "--literal-pathspecs",
        "status",
        "--porcelain",
        "--ignored",
        "--untracked-files=all",
        "--",
        &path,
    ];
    args.extend(original.as_deref());
    let status = run(&root, &args).await?;
    if !status.is_empty() {
        return Err(Error::Stale);
    }
    run(
        &root,
        &[
            "apply",
            "--reverse",
            "--whitespace=nowarn",
            "--",
            file.path().to_str().ok_or(Error::Stale)?,
        ],
    )
    .await?;
    Ok(())
}

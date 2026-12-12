//! Read Git metadata and historical blobs without modifying the working tree.

mod changes;
mod discovery;
mod operation;
mod project;
pub(crate) use operation::operation_kind;
mod stage;
pub(crate) use changes::{
    BaselineCache, cached_baseline, commit_comparison, commit_text, has_working_changes,
    working_comparison, working_file, working_file_cached, working_page, working_snapshot,
    working_status, working_text,
};
pub(crate) use project::{load_project_history, load_project_remotes, load_project_with_options};
pub(crate) use stage::{StageChange, conflict_versions, mark_resolved, stage_change};

use super::{
    process::{self, Failure},
    workspace,
};
use crate::domain::repository::{
    Branch, ChangedFile, Commit, GraphRow, HistoryCursor, HistoryOptions, HistoryPage,
    ReferenceKind, Remote, Repository, assign_graph,
};
use std::path::{Path, PathBuf};

pub(crate) const HISTORY_PAGE_SIZE: usize = 250;

async fn git(root: &Path, args: &[&str]) -> Result<Vec<u8>, Failure> {
    let mut arguments = vec![
        "--no-pager",
        "--no-optional-locks",
        "-c",
        "core.fsmonitor=false",
        "-c",
        "color.ui=false",
    ];
    arguments.extend_from_slice(args);
    process::run("git", &arguments, Some(root)).await
}

pub(crate) async fn load(
    directory: PathBuf,
    reference: Option<String>,
) -> Result<Repository, Failure> {
    let root = discovery::root(&directory).await?;
    let mut repo = load_metadata(root).await?;
    populate_history(&mut repo, reference.as_deref(), false, Default::default()).await?;
    Ok(repo)
}

async fn load_metadata(root: PathBuf) -> Result<Repository, Failure> {
    let (branches, head, remote) = tokio::join!(
        read_branches(&root),
        git(&root, &["symbolic-ref", "--quiet", "--short", "HEAD"]),
        read_remote(&root),
    );
    let (remote, remotes) = remote?;
    Ok(Repository {
        root,
        branches: branches?,
        commits: Vec::new(),
        next_history: None,
        remote,
        remotes,
        head: head
            .map(|bytes| String::from_utf8_lossy(&bytes).trim().to_owned())
            .unwrap_or_default(),
    })
}

async fn read_branches(root: &Path) -> Result<Vec<Branch>, Failure> {
    let branches = git(
        root,
        &[
            "for-each-ref",
            "--sort=-committerdate",
            "--format=%(HEAD)%00%(refname)%00%(refname:short)%00%(symref)",
            "refs/heads",
            "refs/remotes",
            "refs/tags",
        ],
    )
    .await?;
    let branches = String::from_utf8_lossy(&branches)
        .lines()
        .filter_map(|line| {
            let fields: Vec<_> = line.split('\0').collect();
            if fields.len() != 4 || !fields[3].is_empty() {
                return None;
            }
            let (kind, name) = if let Some(name) = fields[1].strip_prefix("refs/tags/") {
                (ReferenceKind::Tag, name)
            } else if let Some(name) = fields[1].strip_prefix("refs/remotes/") {
                (ReferenceKind::Remote, name)
            } else {
                (
                    ReferenceKind::Local,
                    fields[1].strip_prefix("refs/heads/").unwrap_or(fields[2]),
                )
            };
            Some(Branch {
                name: name.to_owned(),
                reference: fields[1].to_owned(),
                current: fields[0] == "*",
                kind,
            })
        })
        .collect::<Vec<_>>();
    Ok(branches)
}

async fn populate_history(
    repo: &mut Repository,
    reference: Option<&str>,
    all: bool,
    options: HistoryOptions,
) -> Result<(), Failure> {
    let root = &repo.root;
    let mut args = vec!["rev-parse", "--revs-only"];
    if let Some(reference) = reference {
        if !repo
            .branches
            .iter()
            .any(|branch| branch.reference == reference)
        {
            return Err(Failure::Read);
        }
        args.push(reference);
    } else if all || options.all {
        args.extend(["--all", "HEAD"]);
    } else {
        args.push("HEAD");
    }
    let revisions = git(root, &args).await?;
    let mut revisions: Vec<_> = String::from_utf8_lossy(&revisions)
        .lines()
        .filter(|id| valid_id(id))
        .map(str::to_owned)
        .collect();
    revisions.sort();
    revisions.dedup();
    let history = load_history(
        root.clone(),
        HistoryCursor {
            options,
            revisions,
            offset: 0,
            lanes: Vec::new(),
        },
    )
    .await?;
    repo.commits = history.commits;
    repo.next_history = history.next;
    Ok(())
}

pub(crate) async fn load_history(
    root: PathBuf,
    cursor: HistoryCursor,
) -> Result<HistoryPage, Failure> {
    if cursor.revisions.iter().any(|id| !valid_id(id)) {
        return Err(Failure::Read);
    }
    if cursor.revisions.is_empty() {
        return Ok(HistoryPage {
            commits: Vec::new(),
            next: None,
        });
    }
    let limit = (HISTORY_PAGE_SIZE + 1).to_string();
    let skip = cursor.offset.to_string();
    let options = cursor.options;
    let mut args = vec![
        if options.topological {
            "--topo-order"
        } else {
            "--date-order"
        },
        "-n",
        &limit,
        "--skip",
        &skip,
    ];
    if options.first_parent {
        args.push("--first-parent");
    }
    if options.no_merges {
        args.push("--no-merges");
    }
    args.extend(cursor.revisions.iter().map(String::as_str));
    args.push("--");
    let mut commits = read_commits(&root, &args, options.signature).await?;
    let has_more = commits.len() > HISTORY_PAGE_SIZE;
    commits.truncate(HISTORY_PAGE_SIZE);
    let offset = cursor.offset + commits.len();
    let lanes = if options.first_parent || options.no_merges {
        Vec::new()
    } else {
        assign_graph(&mut commits, cursor.lanes)
    };
    Ok(HistoryPage {
        commits,
        next: has_more.then_some(HistoryCursor {
            options,
            revisions: cursor.revisions,
            offset,
            lanes,
        }),
    })
}

pub(crate) async fn load_commit(root: &Path, id: &str) -> Result<Commit, Failure> {
    if !valid_id(id) {
        return Err(Failure::Read);
    }
    read_commits(root, &["--no-walk", "-1", id, "--"], false)
        .await?
        .pop()
        .ok_or(Failure::Read)
}

async fn read_commits(
    root: &Path,
    revisions: &[&str],
    signature: bool,
) -> Result<Vec<Commit>, Failure> {
    let format = format!(
        "--format=%H%x00%P%x00%s%x00%an%x00%ae%x00%aE%x00%ad%x00%D%x00%ct%x00%cd%x00{}%x00",
        if signature { "%G?" } else { "" }
    );
    let mut args = vec!["log", "--date=format:%Y-%m-%d %H:%M", &format];
    args.extend_from_slice(revisions);
    let (log, email) = tokio::join!(
        git(root, &args),
        git(root, &["config", "--get", "user.email"])
    );
    let email = email
        .as_deref()
        .ok()
        .and_then(|v| std::str::from_utf8(v).ok())
        .map(str::trim)
        .filter(|v| !v.is_empty());
    Ok(parse_log(&log?, email))
}

fn parse_log(bytes: &[u8], current_email: Option<&str>) -> Vec<Commit> {
    let text = String::from_utf8_lossy(bytes);
    let mut fields = text.split('\0');
    let mut result = Vec::new();
    while let [
        Some(id),
        Some(parents),
        Some(subject),
        Some(author),
        Some(email),
        Some(canonical_email),
        Some(date),
        Some(refs),
        Some(timestamp),
        Some(committed),
        Some(signature),
    ] = std::array::from_fn(|_| fields.next())
    {
        let id = id.trim();
        if !valid_id(id) {
            continue;
        }
        result.push(Commit {
            id: id.to_owned(),
            parents: parents.split_whitespace().map(str::to_owned).collect(),
            subject: subject.to_owned(),
            author: author.to_owned(),
            committed: committed.into(),
            signature: signature.into(),
            is_current_author: current_email.is_some_and(|value| {
                value.eq_ignore_ascii_case(email) || value.eq_ignore_ascii_case(canonical_email)
            }),
            date: date.to_owned(),
            timestamp: timestamp.parse().unwrap_or_default(),
            refs: refs.to_owned(),
            graph: GraphRow::default(),
        });
    }
    result
}

fn valid_id(id: &str) -> bool {
    matches!(id.len(), 40 | 64) && id.bytes().all(|byte| byte.is_ascii_hexdigit())
}

pub(crate) async fn changed_files(
    root: PathBuf,
    commit: Commit,
) -> Result<Vec<ChangedFile>, Failure> {
    if !valid_id(&commit.id) {
        return Err(Failure::Read);
    }
    let mut args = vec![
        "diff-tree",
        "--no-commit-id",
        "--name-status",
        "--find-renames",
        "--root",
        "-r",
        "-z",
    ];
    if let Some(parent) = commit.parents.first() {
        args.push(parent);
    }
    args.extend([commit.id.as_str(), "--"]);
    let bytes = git(&root, &args).await?;
    let mut fields = bytes.split(|byte| *byte == 0);
    let mut files = Vec::new();
    while let Some(status) = fields.next().and_then(|field| field.first()).copied() {
        let original = if status == b'R' {
            Some(fields.next().ok_or(Failure::Read)?)
        } else {
            None
        };
        let path = fields.next().ok_or(Failure::Read)?;
        let Ok(path) = std::str::from_utf8(path) else {
            continue;
        };
        let Ok(original) = original.map(std::str::from_utf8).transpose() else {
            continue;
        };
        files.push(ChangedFile {
            status: char::from(status),
            path: path.to_owned(),
            original: original.map(str::to_owned),
        });
    }
    Ok(files)
}

pub(crate) async fn blob(root: PathBuf, revision: String, path: String) -> Result<String, Failure> {
    if !valid_id(&revision) {
        return Err(Failure::Read);
    }
    let object = format!("{revision}:{path}");
    let size = git(&root, &["cat-file", "-s", &object]).await?;
    let size = String::from_utf8_lossy(&size)
        .trim()
        .parse::<u64>()
        .map_err(|_| Failure::Read)?;
    if size > workspace::PREVIEW_LIMIT {
        return Err(Failure::TooLarge);
    }
    workspace::decode(git(&root, &["cat-file", "blob", &object]).await?)
}

pub(crate) async fn blob_page(
    root: PathBuf,
    revision: String,
    path: String,
    cursor: crate::domain::changes::TextCursor,
) -> Result<(String, crate::domain::changes::TextPage), Failure> {
    if !valid_id(&revision) {
        return Err(Failure::Read);
    }
    let object = format!("{revision}:{path}");
    let size = git(&root, &["cat-file", "-s", &object]).await?;
    let size = String::from_utf8_lossy(&size)
        .trim()
        .parse::<u64>()
        .map_err(|_| Failure::Read)?;
    if cursor.offset > size {
        return Err(Failure::Read);
    }
    let length = (size - cursor.offset).min(workspace::pages::READ_BYTES as u64) as usize;
    let bytes = process::read_range(
        "git",
        &["--no-pager", "cat-file", "blob", &object],
        &root,
        cursor.offset,
        length,
    )
    .await?;
    workspace::pages::decode(bytes, cursor, size, None)
}

#[cfg(test)]
mod tests;

async fn read_remote(root: &Path) -> Result<(Option<Remote>, Vec<String>), Failure> {
    let remote_names = git(root, &["remote"]).await?;
    let remote_names = String::from_utf8_lossy(&remote_names);
    let selected_remote = if remote_names.lines().any(|name| name == "origin") {
        Some("origin")
    } else {
        remote_names.lines().next()
    };
    let remote = if let Some(name) = selected_remote {
        git(root, &["remote", "get-url", name])
            .await
            .ok()
            .and_then(|bytes| Remote::parse(String::from_utf8_lossy(&bytes).trim()))
    } else {
        None
    };
    Ok((remote, remote_names.lines().map(str::to_owned).collect()))
}

async fn load_remote(root: PathBuf) -> Result<Repository, Failure> {
    let (remote, remotes) = read_remote(&root).await?;
    Ok(Repository {
        root,
        remote,
        remotes,
        branches: Vec::new(),
        commits: Vec::new(),
        next_history: None,
        head: String::new(),
    })
}

#[derive(Clone, Debug)]
pub(crate) struct FileRevision {
    pub commit: Commit,
    pub path: String,
    pub committed: String,
    pub signature: String,
}

/// Request signature verification only when the user enables its column.
pub(crate) async fn file_history(
    root: PathBuf,
    path: String,
    reference: String,
    signatures: bool,
) -> Result<Vec<FileRevision>, Failure> {
    if reference != "HEAD" && !reference.starts_with("refs/") && !valid_id(&reference) {
        return Err(Failure::Read);
    }
    let signature = if signatures { "%G?" } else { "" };
    let format = format!(
        "--format=%H%x00%P%x00%s%x00%an%x00%ae%x00%aE%x00%ad%x00%D%x00%ct%x00%cd%x00{signature}"
    );
    let bytes = git(
        &root,
        &[
            "--literal-pathspecs",
            "log",
            "--follow",
            "--name-only",
            "-z",
            "--date=format:%Y-%m-%d %H:%M",
            &format,
            &reference,
            "--",
            &path,
        ],
    )
    .await?;
    let mut rows = Vec::new();
    let mut fields = bytes.split(|b| *b == 0);
    while let Some(id) = fields.next().filter(|id| !id.is_empty()) {
        let mut metadata = id.to_vec();
        for _ in 0..10 {
            metadata.push(0);
            metadata.extend_from_slice(fields.next().ok_or(Failure::Read)?);
        }
        let mut next = || {
            String::from_utf8(fields.next().ok_or(Failure::Read)?.to_vec())
                .map_err(|_| Failure::Read)
        };

        let name = next()?;
        let path = name.strip_prefix('\n').ok_or(Failure::Read)?.to_owned();
        let commit = parse_log(&metadata, None).pop().ok_or(Failure::Read)?;
        rows.push(FileRevision {
            committed: commit.committed.clone(),
            signature: commit.signature.clone(),
            commit,
            path,
        });
    }
    Ok(rows)
}

pub(crate) async fn file_patch(root: PathBuf, row: FileRevision) -> Result<String, Failure> {
    commit_patch(root, row.commit, row.path, None).await
}
pub(crate) async fn commit_patch(
    root: PathBuf,
    commit: Commit,
    path: String,
    original: Option<String>,
) -> Result<String, Failure> {
    Ok(String::from_utf8_lossy(
        &patch_bytes(&root, &commit, &path, original.as_deref(), false).await?,
    )
    .into_owned())
}
pub(crate) async fn patch_bytes(
    root: &Path,
    commit: &Commit,
    path: &str,
    original: Option<&str>,
    binary: bool,
) -> Result<Vec<u8>, Failure> {
    if !valid_id(&commit.id) {
        return Err(Failure::Read);
    }
    let mut args = vec![
        "--literal-pathspecs",
        "diff-tree",
        "-p",
        "--root",
        "--no-commit-id",
        "--no-ext-diff",
        "--no-textconv",
    ];
    if let Some(parent) = commit.parents.first() {
        args.push(parent);
    }
    args.extend([
        if original.is_some() {
            "--find-renames"
        } else {
            "--no-renames"
        },
        "--no-color",
        "--src-prefix=a/",
        "--dst-prefix=b/",
    ]);
    if binary {
        args.push("--binary");
    }
    args.extend([&commit.id, "--", path]);
    args.extend(original);
    git(root, &args).await
}

pub(crate) async fn commit_metadata(root: PathBuf, id: String) -> (String, String) {
    if !valid_id(&id) {
        return Default::default();
    }
    let author = [
        "show",
        "-s",
        "--no-show-signature",
        "--format=%ae",
        &id,
        "--",
    ];
    let branches = [
        "for-each-ref",
        "--contains",
        &id,
        "--format=%(refname:short)",
        "refs/heads",
        "refs/remotes",
    ];
    let ancestor = ["merge-base", "--is-ancestor", &id, "HEAD"];
    let (email, refs, head) = tokio::join!(
        git(&root, &author),
        git(&root, &branches),
        git(&root, &ancestor)
    );
    let mut names = Vec::new();
    if head.is_ok() {
        names.push("HEAD");
    }
    let refs = refs.unwrap_or_default();
    let refs = String::from_utf8_lossy(&refs);
    names.extend(refs.lines().filter(|n| !n.ends_with("/HEAD")));
    (
        String::from_utf8_lossy(&email.unwrap_or_default())
            .trim()
            .to_owned(),
        names.join(", "),
    )
}

pub(crate) async fn project_authors(roots: Vec<PathBuf>) -> std::collections::BTreeSet<String> {
    let mut users = std::collections::BTreeSet::new();
    for root in roots {
        if let Ok(data) = git(&root, &["shortlog", "-s", "--all", "HEAD", "--"]).await {
            for line in String::from_utf8_lossy(&data).lines() {
                if let Some((_, name)) = line.split_once('\t') {
                    users.insert(name.to_owned());
                }
            }
        }
    }
    users
}

pub(crate) async fn highlight_ids(
    roots: Vec<PathBuf>,
    branch: Option<crate::domain::repository::project::BranchKey>,
    unpicked: bool,
) -> std::collections::BTreeMap<PathBuf, std::collections::BTreeSet<String>> {
    let mut result = std::collections::BTreeMap::new();
    for root in roots {
        let data = if unpicked {
            let Some(key) = branch
                .as_ref()
                .filter(|key| key.root == root && key.reference.starts_with("refs/"))
            else {
                continue;
            };
            git(&root, &["cherry", "HEAD", &key.reference]).await
        } else {
            git(&root, &["rev-list", "HEAD", "--"]).await
        };
        if let Ok(bytes) = data {
            let ids = String::from_utf8_lossy(&bytes)
                .lines()
                .filter_map(|line| {
                    if unpicked {
                        line.strip_prefix("+ ")
                    } else {
                        Some(line)
                    }
                })
                .filter(|id| valid_id(id))
                .map(str::to_owned)
                .collect();
            result.insert(root, ids);
        }
    }
    result
}

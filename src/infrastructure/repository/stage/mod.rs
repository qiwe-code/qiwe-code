//! Apply one reviewed text change to the Git index.

use super::{changes::baseline, discovery, git, valid_id, workspace};
use crate::domain::{Failure, editor::hunks::line_bytes};
use similar::{DiffTag, TextDiff};
use std::{
    io::Write,
    ops::Range,
    path::{Component, Path, PathBuf},
    sync::Arc,
    time::Duration,
};

#[derive(Debug)]
pub(crate) struct StageChange {
    pub directory: PathBuf,
    pub path: PathBuf,
    pub before: Arc<String>,
    pub working: Option<String>,
    pub old: Range<usize>,
    pub new: Range<usize>,
}

async fn target(directory: &Path, path: &Path) -> Result<(PathBuf, PathBuf, String), Failure> {
    let scope = discovery::discover(directory).await?;
    let absolute = scope
        .scope
        .join(path.strip_prefix(directory).map_err(|_| Failure::Read)?);
    let root = discovery::owner(&scope.roots, &absolute).ok_or(Failure::NotRepository)?;
    let relative = absolute
        .strip_prefix(root)
        .map_err(|_| Failure::Read)?
        .components()
        .map(|part| match part {
            Component::Normal(name) => name.to_str().ok_or(Failure::Read),
            _ => Err(Failure::Read),
        })
        .collect::<Result<Vec<_>, _>>()?
        .join("/");
    Ok((root.to_owned(), absolute, relative))
}

async fn index_blob(root: &Path, object: &str) -> Result<String, Failure> {
    let size = git(root, &["cat-file", "-s", object]).await?;
    if std::str::from_utf8(&size)
        .ok()
        .and_then(|size| size.trim().parse::<u64>().ok())
        .is_none_or(|size| size > workspace::PREVIEW_LIMIT)
    {
        return Err(Failure::TooLarge);
    }
    workspace::decode(git(root, &["cat-file", "blob", object]).await?)
}

pub(crate) async fn conflict_versions(
    directory: PathBuf,
    path: PathBuf,
) -> Result<[String; 3], Failure> {
    let (root, _, relative) = target(&directory, &path).await?;
    let entries = git(
        &root,
        &[
            "--literal-pathspecs",
            "ls-files",
            "--unmerged",
            "-z",
            "--",
            &relative,
        ],
    )
    .await?;
    let mut ids = [""; 3];
    for entry in std::str::from_utf8(&entries)
        .map_err(|_| Failure::Read)?
        .split_terminator('\0')
    {
        let (header, name) = entry.split_once('\t').ok_or(Failure::Read)?;
        let mut fields = header.split_whitespace();
        let (Some("100644" | "100755"), Some(id), Some(stage), None) =
            (fields.next(), fields.next(), fields.next(), fields.next())
        else {
            return Err(Failure::Read);
        };
        let index = match stage {
            "1" => 0,
            "2" => 1,
            "3" => 2,
            _ => return Err(Failure::Read),
        };
        if name != relative || !valid_id(id) || !ids[index].is_empty() {
            return Err(Failure::Read);
        }
        ids[index] = id;
    }
    if ids.contains(&"") {
        return Err(Failure::Read);
    }
    let (base, left, right) = tokio::try_join!(
        index_blob(&root, ids[0]),
        index_blob(&root, ids[1]),
        index_blob(&root, ids[2])
    )?;
    Ok([base, left, right])
}

/// Only stage the saved, reviewed version of a still-unmerged regular file.
pub(crate) async fn mark_resolved(
    directory: PathBuf,
    path: PathBuf,
    expected: Arc<String>,
) -> Result<(), Failure> {
    let (root, absolute, relative) = target(&directory, &path).await?;
    let args = [
        "--literal-pathspecs",
        "ls-files",
        "--unmerged",
        "-z",
        "--",
        &relative,
    ];
    let entries = git(&root, &args).await?;
    if entries.is_empty()
        || !tokio::fs::symlink_metadata(&absolute)
            .await
            .map_err(|_| Failure::Read)?
            .is_file()
    {
        return Err(Failure::Read);
    }
    let saved = workspace::read(directory, path).await?;
    if saved != *expected
        || saved.lines().any(|line| {
            ["<<<<<<<", "|||||||", ">>>>>>>"]
                .iter()
                .any(|prefix| line.starts_with(prefix))
                || line.trim_end() == "======="
        })
        || git(&root, &args).await? != entries
    {
        return Err(Failure::Read);
    }
    git(&root, &["--literal-pathspecs", "add", "--", &relative]).await?;
    Ok(())
}

pub(crate) async fn stage_change(change: StageChange) -> Result<(), Failure> {
    let (root, absolute, relative) = target(&change.directory, &change.path).await?;
    let root = root.as_path();
    match &change.working {
        Some(text)
            if workspace::read(change.directory.clone(), change.path.clone())
                .await?
                .as_str()
                == text => {}
        None if !tokio::fs::try_exists(&absolute)
            .await
            .map_err(|_| Failure::Read)? => {}
        _ => return Err(Failure::Read),
    }
    let head = git(root, &["rev-parse", "--revs-only", "HEAD"]).await?;
    let head = std::str::from_utf8(&head).map_err(|_| Failure::Read)?;
    let base = match head.lines().find(|id| valid_id(id)) {
        Some(id) => baseline(root, id, &relative).await?,
        None => None,
    }
    .unwrap_or_default();
    if base != *change.before {
        return Err(Failure::Read);
    }
    let entry = git(
        root,
        &[
            "--literal-pathspecs",
            "ls-files",
            "--stage",
            "-z",
            "--",
            &relative,
        ],
    )
    .await?;
    let staged = if entry.is_empty() {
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
        if untracked.strip_suffix(&[0]) != Some(relative.as_bytes()) {
            return Err(Failure::Read);
        }
        None
    } else {
        let entry = entry
            .strip_suffix(&[0])
            .filter(|entry| !entry.contains(&0))
            .ok_or(Failure::Read)?;
        let (fields, path) = std::str::from_utf8(entry)
            .map_err(|_| Failure::Read)?
            .split_once('\t')
            .ok_or(Failure::Read)?;
        let mut fields = fields.split_whitespace();
        let (Some(mode @ ("100644" | "100755")), Some(object), Some("0"), None) =
            (fields.next(), fields.next(), fields.next(), fields.next())
        else {
            return Err(Failure::Read);
        };
        if path != relative || !valid_id(object) {
            return Err(Failure::Read);
        }
        Some((mode.to_owned(), index_blob(root, object).await?))
    };
    let create_mode = if staged.is_none() {
        Some(file_mode(&absolute).await?)
    } else {
        None
    };
    let delete = change.working.is_none();
    let root = root.to_owned();
    let patch = tokio::task::spawn_blocking(move || {
        let indexed = staged.as_ref().map_or("", |(_, text)| text.as_str());
        let old = index_lines(&base, indexed, change.old).ok_or(Failure::Read)?;
        let working = change.working.as_deref().unwrap_or("");
        let old = line_bytes(indexed, old).ok_or(Failure::Read)?;
        let new = line_bytes(working, change.new).ok_or(Failure::Read)?;
        let mut proposed = indexed.to_owned();
        proposed.replace_range(old, &working[new]);
        if proposed == indexed || (delete && !proposed.is_empty()) {
            return Err(Failure::Read);
        }
        let delete_mode = staged
            .as_ref()
            .filter(|_| delete)
            .map(|(mode, _)| mode.as_str());
        write_patch(indexed, &proposed, &relative, create_mode, delete_mode)
    })
    .await
    .map_err(|_| Failure::Read)??;
    let file = patch.path().to_str().ok_or(Failure::Read)?;
    let _ = git(
        &root,
        &["apply", "--cached", "--whitespace=nowarn", "--", file],
    )
    .await?;
    Ok(())
}

fn index_lines(before: &str, indexed: &str, lines: Range<usize>) -> Option<Range<usize>> {
    if before == indexed {
        return Some(lines);
    }
    let diff = TextDiff::configure()
        .timeout(Duration::from_millis(250))
        .diff_lines(before, indexed);
    if lines.is_empty()
        && diff.ops().iter().any(|op| {
            let old = op.old_range();
            op.tag() != DiffTag::Equal && old.start <= lines.start && lines.start <= old.end
        })
    {
        return None;
    }
    diff.ops().iter().find_map(|op| {
        let old = op.old_range();
        if op.tag() != DiffTag::Equal || lines.start < old.start || lines.end > old.end {
            return None;
        }
        let start = op.new_range().start + lines.start - old.start;
        Some(start..start + lines.len())
    })
}

async fn file_mode(path: &Path) -> Result<&'static str, Failure> {
    let metadata = tokio::fs::symlink_metadata(path)
        .await
        .map_err(|_| Failure::Read)?;
    if !metadata.is_file() {
        return Err(Failure::Read);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o100 != 0 {
            return Ok("100755");
        }
    }
    Ok("100644")
}

fn write_patch(
    indexed: &str,
    proposed: &str,
    relative: &str,
    create_mode: Option<&str>,
    delete_mode: Option<&str>,
) -> Result<tempfile::NamedTempFile, Failure> {
    let a = patch_path("a", relative);
    let b = patch_path("b", relative);
    let diff = TextDiff::configure()
        .timeout(Duration::from_millis(250))
        .diff_lines(indexed, proposed);
    let mut file = tempfile::NamedTempFile::new().map_err(|_| Failure::Read)?;
    writeln!(file, "diff --git {a} {b}").map_err(|_| Failure::Read)?;
    if let Some(mode) = create_mode {
        writeln!(file, "new file mode {mode}").map_err(|_| Failure::Read)?;
    } else if let Some(mode) = delete_mode {
        writeln!(file, "deleted file mode {mode}").map_err(|_| Failure::Read)?;
    }
    diff.unified_diff()
        .context_radius(indexed.lines().count().max(proposed.lines().count()))
        .header(
            if create_mode.is_some() {
                "/dev/null"
            } else {
                &a
            },
            if delete_mode.is_some() {
                "/dev/null"
            } else {
                &b
            },
        )
        .to_writer(&mut file)
        .map_err(|_| Failure::Read)?;
    file.flush().map_err(|_| Failure::Read)?;
    Ok(file)
}

fn patch_path(prefix: &str, relative: &str) -> String {
    use std::fmt::Write as _;
    let mut path = format!("\"{prefix}/");
    for byte in relative.bytes() {
        match byte {
            b'"' | b'\\' => {
                path.push('\\');
                path.push(char::from(byte));
            }
            b' '..=b'~' => path.push(char::from(byte)),
            _ => {
                let _ = write!(path, "\\{byte:03o}");
            }
        }
    }
    path.push('"');
    path
}

#[cfg(test)]
mod tests;

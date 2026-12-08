//! Install the Vue server version supported by the editor's Vue profile.

use super::discovery::{self, NODE};
use crate::{
    domain::language::pack,
    infrastructure::{paths, registry_lock::RegistryLock},
};
use std::{
    fs, io,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::process::Command;

pub(super) const PROGRAM: &str = "vue-language-server";
const PACKAGE: &str = "@vue/language-server";
const VERSION: semver::Version = semver::Version::new(2, 2, 12);
const MINIMATCH_VERSION: &str = "11.0.10";

#[derive(Debug, Clone, Copy)]
pub(crate) enum Error {
    Runtime,
    Install,
}

pub(super) fn supports(id: &str, spec: &pack::Server) -> bool {
    id == "vue"
        && spec.program.as_deref() == Some(PROGRAM)
        && spec.npm_package.as_deref() == Some(PACKAGE)
        && spec
            .npm_version
            .as_ref()
            .is_none_or(|range| range.matches(&VERSION))
}

pub(super) fn directory() -> Option<PathBuf> {
    Some(install_root()?.join(format!("vue-{VERSION}")))
}

fn install_root() -> Option<PathBuf> {
    Some(paths::data_dir()?.join("language-servers"))
}

pub(crate) async fn install() -> Result<(), Error> {
    let root = install_root().ok_or(Error::Install)?;
    let destination = directory().ok_or(Error::Install)?;
    let search = discovery::search_directories(std::env::var_os("PATH").as_deref());
    if usable(&destination, &search) {
        return Ok(());
    }
    let (node, npm) = runtime(&search).ok_or(Error::Runtime)?;
    fs::create_dir_all(&root).map_err(|_| Error::Install)?;
    let stage = tempfile::Builder::new()
        .prefix(".vue-install-")
        .tempdir_in(&root)
        .map_err(|_| Error::Install)?;
    // Volar 2's minimatch range excludes the security fixes in version 11.
    let manifest = serde_json::json!({
        "private": true,
        "dependencies": {(PACKAGE): VERSION.to_string()},
        "overrides": {"minimatch@^9.0.3": MINIMATCH_VERSION}
    });
    fs::write(stage.path().join("package.json"), manifest.to_string())
        .map_err(|_| Error::Install)?;
    let prefix = stage.path().canonicalize().map_err(|_| Error::Install)?;
    let mut command = Command::new(node);
    command
        .arg(npm)
        .args([
            "install",
            "--registry=https://registry.npmjs.org",
            "--ignore-scripts",
            "--no-audit",
            "--no-fund",
            "--no-save",
            "--no-package-lock",
            "--engine-strict",
            "--no-workspaces",
            "--no-update-notifier",
            "--userconfig=./user.npmrc",
            "--globalconfig=./global.npmrc",
        ])
        .arg("--prefix")
        .arg(dunce::simplified(&prefix))
        .current_dir(stage.path())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x08000000);
    let status = tokio::time::timeout(Duration::from_secs(90), command.status())
        .await
        .map_err(|_| Error::Install)?
        .map_err(|_| Error::Install)?;
    if !status.success() || !usable(stage.path(), &search) {
        return Err(Error::Install);
    }
    tokio::task::spawn_blocking(move || {
        let _lock = RegistryLock::acquire(&root, ".vue-install.lock")?;
        publish(stage.path(), &destination, &search)
    })
    .await
    .map_err(|_| Error::Install)?
    .map_err(|_| Error::Install)
}

fn runtime(search: &[PathBuf]) -> Option<(PathBuf, PathBuf)> {
    search.iter().find_map(|directory| {
        let node = directory.join(NODE);
        if !node.is_file() {
            return None;
        }
        let npm = directory.join("node_modules/npm/bin/npm-cli.js");
        if npm.is_file() {
            return Some((node, npm));
        }
        let npm = directory.join("npm").canonicalize().ok()?;
        (npm.file_name()? == "npm-cli.js" && npm.is_file()).then_some((node, npm))
    })
}

fn usable(root: &Path, search: &[PathBuf]) -> bool {
    discovery::npm_entry(
        root,
        PROGRAM,
        PACKAGE,
        &[],
        search.iter().map(PathBuf::as_path),
    )
    .and_then(|server| server.npm_version(PACKAGE))
    .is_some_and(|installed| installed == VERSION)
}

fn publish(stage: &Path, destination: &Path, search: &[PathBuf]) -> io::Result<()> {
    if usable(destination, search) {
        return Ok(());
    }
    match fs::remove_dir_all(destination) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        result => result?,
    }
    fs::rename(stage, destination)
}

#[cfg(test)]
mod tests;

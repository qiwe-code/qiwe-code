//! Locate configured language servers without invoking a command shell.

use crate::domain::language::Language;
use std::path::{Path, PathBuf};

#[cfg(test)]
mod tests;

pub(crate) fn check(language: Language, configured: Option<&str>) -> bool {
    let Some(managed) = managed_directories() else {
        return false;
    };
    discover_configured(language, &managed, configured)
        .is_some_and(|server| server.program.is_file())
}

pub(super) fn managed_directories() -> Option<[PathBuf; 2]> {
    let base = directories::BaseDirs::new()?;
    Some(["qiwe", "iwe"].map(|name| base.data_dir().join(name).join("language-servers")))
}

#[derive(Debug, Clone)]
pub(crate) struct Server {
    pub program: PathBuf,
    pub arguments: Vec<String>,
}

impl Server {
    pub(super) fn npm_version(&self, package: &str) -> Option<semver::Version> {
        self.npm_metadata(package)?.1["version"]
            .as_str()?
            .parse()
            .ok()
    }
    pub(super) fn npm_metadata(&self, package: &str) -> Option<(PathBuf, serde_json::Value)> {
        use std::io::Read;
        let script = if self
            .program
            .file_stem()
            .is_some_and(|name| name.eq_ignore_ascii_case("node"))
        {
            Path::new(self.arguments.first()?)
        } else {
            &self.program
        };
        let script = script.canonicalize().ok()?;
        for directory in script.ancestors().skip(1) {
            if !directory.ends_with(package) {
                continue;
            }
            let mut bytes = Vec::new();
            let len = std::fs::File::open(directory.join("package.json"))
                .ok()?
                .take(256 * 1024 + 1)
                .read_to_end(&mut bytes)
                .ok()?;
            if len > 256 * 1024 {
                return None;
            }
            let metadata: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
            if metadata["name"].as_str() == Some(package) {
                return Some((directory.to_owned(), metadata));
            }
        }
        None
    }
}

pub(crate) fn discover_configured(
    language: Language,
    managed: &[PathBuf],
    configured: Option<&str>,
) -> Option<Server> {
    let (name, arguments) = language.server_command()?;
    discover(
        name,
        arguments,
        language.provider().npm_package,
        managed,
        configured,
    )
}

/// Use the same search path to locate servers and their child runtimes on macOS.
pub(in crate::infrastructure) fn search_directories(
    path: Option<&std::ffi::OsStr>,
) -> Vec<PathBuf> {
    let directories = path
        .into_iter()
        .flat_map(std::env::split_paths)
        .filter(|dir| dir.is_absolute())
        .collect::<Vec<_>>();
    #[cfg(target_os = "macos")]
    let directories = {
        let mut directories = directories;
        for fallback in
            ["/opt/homebrew/bin", "/usr/local/bin", "/usr/local/go/bin"].map(PathBuf::from)
        {
            if !directories.contains(&fallback) {
                directories.push(fallback);
            }
        }
        directories
    };
    directories
}

pub(in crate::infrastructure) fn discover(
    name: &str,
    arguments: &[&str],
    npm_package: Option<&str>,
    managed: &[PathBuf],
    configured: Option<&str>,
) -> Option<Server> {
    let directories = server_directories(managed);
    if let Some(program) = configured {
        return configured_server(program, name, arguments, npm_package, &directories);
    }
    system_servers(name, arguments, npm_package, &directories).next()
}

fn server_directories(managed: &[PathBuf]) -> Vec<PathBuf> {
    let mut directories = search_directories(std::env::var_os("PATH").as_deref());
    for root in managed {
        directories.push(root.join("node_modules/.bin"));
        directories.push(root.join("bin"));
    }
    if let Some(base) = directories::BaseDirs::new() {
        directories.push(base.home_dir().join(".cargo/bin"));
        directories.push(base.home_dir().join("go/bin"));
    }
    directories
}

fn configured_server(
    program: &str,
    name: &str,
    arguments: &[&str],
    npm_package: Option<&str>,
    directories: &[PathBuf],
) -> Option<Server> {
    let program = PathBuf::from(program);
    let extension = program.extension();
    if extension.is_some_and(|ext| ext.eq_ignore_ascii_case("phar")) {
        return php_archive(&program, arguments, directories);
    }
    if cfg!(windows) && extension.is_some_and(|ext| ext.eq_ignore_ascii_case("cmd")) {
        let directory = program.parent()?;
        return npm_entry(
            directory,
            name,
            npm_package?,
            arguments,
            std::iter::once(directory).chain(directories.iter().map(PathBuf::as_path)),
        );
    }
    Some(Server {
        program,
        arguments: arguments.iter().map(|value| (*value).to_owned()).collect(),
    })
}

fn system_servers<'a>(
    name: &'a str,
    arguments: &'a [&'a str],
    npm_package: Option<&'a str>,
    directories: &'a [PathBuf],
) -> impl Iterator<Item = Server> + 'a {
    directories.iter().filter_map(move |directory| {
        let program = directory.join(if cfg!(windows) {
            format!("{name}.exe")
        } else {
            name.to_owned()
        });
        if program.is_file() {
            return Some(Server {
                program,
                arguments: arguments.iter().map(|value| (*value).to_owned()).collect(),
            });
        }
        if let Some(server) = php_archive(
            &directory.join(format!("{name}.phar")),
            arguments,
            directories,
        ) {
            return Some(server);
        }
        if cfg!(windows)
            && let Some(package) = npm_package
            && let Some(server) = npm_entry(
                directory,
                name,
                package,
                arguments,
                std::iter::once(directory.as_path())
                    .chain(directories.iter().map(PathBuf::as_path)),
            )
        {
            return Some(server);
        }
        None
    })
}

pub(super) fn discover_package(
    spec: &crate::domain::language::pack::Server,
    name: &str,
    arguments: &[&str],
    roots: impl Iterator<Item = PathBuf>,
    managed: &[PathBuf],
    configured: Option<&str>,
) -> Option<Server> {
    let package = spec.npm_package.as_deref();
    let directories = server_directories(managed);
    if let Some(program) = configured {
        return configured_server(program, name, arguments, package, &directories);
    }
    let local = roots.filter_map(|root| {
        npm_entry(
            &root,
            name,
            package?,
            arguments,
            directories.iter().map(PathBuf::as_path),
        )
    });
    let mut incompatible = None;
    for server in local.chain(system_servers(name, arguments, package, &directories)) {
        if let Some(required) = &spec.npm_version
            && let Some(version) = package.and_then(|package| server.npm_version(package))
            && !required.matches(&version)
        {
            incompatible.get_or_insert(server);
        } else {
            return Some(server);
        }
    }
    incompatible
}

// Invoke a PHP archive directly through its interpreter on every supported platform.
fn php_archive(archive: &Path, arguments: &[&str], search: &[PathBuf]) -> Option<Server> {
    if !archive.is_file() {
        return None;
    }
    let runtime = if cfg!(windows) { "php.exe" } else { "php" };
    let program = std::iter::once(archive.parent()?)
        .chain(search.iter().map(PathBuf::as_path))
        .map(|dir| dir.join(runtime))
        .find(|path| path.is_file())?;
    let mut parameters = vec![dunce::simplified(archive).to_str()?.to_owned()];
    parameters.extend(arguments.iter().map(|value| (*value).to_owned()));
    Some(Server {
        program,
        arguments: parameters,
    })
}

#[cfg(test)]
fn npm_server(
    directory: &Path,
    name: &str,
    arguments: &[&str],
    search: &[PathBuf],
) -> Option<Server> {
    npm_entry(
        directory,
        name,
        crate::domain::language::compatibility()
            .iter()
            .find(|p| p.program == Some(name))?
            .npm_package?,
        arguments,
        search.iter().map(PathBuf::as_path),
    )
}

pub(super) const NODE: &str = if cfg!(windows) { "node.exe" } else { "node" };

pub(in crate::infrastructure) fn npm_entry<'a>(
    directory: &Path,
    name: &str,
    package: &str,
    arguments: &[&str],
    search: impl Iterator<Item = &'a Path>,
) -> Option<Server> {
    use std::io::Read;
    let modules = if directory.file_name().is_some_and(|name| name == ".bin") {
        directory.parent()?.to_owned()
    } else {
        directory.join("node_modules")
    };
    let package_root = modules.join(package);
    let mut bytes = Vec::new();
    std::fs::File::open(package_root.join("package.json"))
        .ok()?
        .take(256 * 1024 + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() > 256 * 1024 {
        return None;
    }
    let metadata: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    if metadata["name"].as_str() != Some(package) {
        return None;
    }
    let entry = metadata["bin"]
        .as_str()
        .or_else(|| metadata["bin"][name].as_str())?;
    let relative = Path::new(entry);
    if relative.components().any(|part| {
        !matches!(
            part,
            std::path::Component::Normal(_) | std::path::Component::CurDir
        )
    }) {
        return None;
    }
    let script = package_root.join(relative);
    if !script.is_file() {
        return None;
    }
    let node = search
        .map(|directory| directory.join(NODE))
        .find(|node| node.is_file())?;
    let mut parameters = vec![dunce::simplified(&script).to_str()?.to_owned()];
    parameters.extend(arguments.iter().map(|argument| (*argument).to_owned()));
    Some(Server {
        program: node,
        arguments: parameters,
    })
}

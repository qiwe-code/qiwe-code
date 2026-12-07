//! Read declared dependencies when a project has no usable language adapter.

mod python;
#[cfg(test)]
mod tests;

use crate::domain::{
    Failure,
    language::dependencies::{Edge, Graph, Kind, Origin, Package},
};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};
use toml::Table;

const LIMIT: u64 = 16 * 1024 * 1024;
const MANIFESTS: &[&str] = &[
    "Cargo.toml",
    "go.work",
    "go.mod",
    "composer.json",
    "package.json",
    "pyproject.toml",
    "Pipfile",
    "requirements.txt",
    "requirements.in",
    "requirements-dev.txt",
];

pub(crate) fn is_input(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| {
            MANIFESTS.contains(&name)
                || matches!(
                    name,
                    "Cargo.lock"
                        | "composer.lock"
                        | "package-lock.json"
                        | "npm-shrinkwrap.json"
                        | "uv.lock"
                        | "poetry.lock"
                        | "Pipfile.lock"
                        | "pnpm-workspace.yaml"
                        | "pnpm-lock.yaml"
                        | "yarn.lock"
                        | "bun.lock"
                )
        })
        || (path.parent().is_some_and(|directory| {
            directory
                .file_name()
                .is_some_and(|name| name == "requirements")
        }) && path
            .extension()
            .is_some_and(|ext| matches!(ext.to_str(), Some("txt" | "in"))))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Ecosystem {
    Cargo,
    Go,
    Composer,
    Node,
    Python,
}

impl Ecosystem {
    pub(super) fn adapter(self) -> &'static str {
        match self {
            Self::Cargo => "cargo",
            Self::Go => "go",
            Self::Composer => "composer",
            Self::Node => "node",
            Self::Python => "python",
        }
    }

    fn from_name(name: &str) -> Self {
        match name {
            "Cargo.toml" => Self::Cargo,
            "go.work" | "go.mod" => Self::Go,
            "composer.json" => Self::Composer,
            "package.json" => Self::Node,
            _ => Self::Python,
        }
    }

    fn preferred(self, file: &Path) -> bool {
        file.file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| MANIFESTS.contains(&name) && Self::from_name(name) == self)
            || match file.extension().and_then(|ext| ext.to_str()).unwrap_or("") {
                "rs" => self == Self::Cargo,
                "go" | "gotmpl" | "gohtml" => self == Self::Go,
                "php" | "phtml" => self == Self::Composer,
                "js" | "jsx" | "ts" | "tsx" | "mjs" | "cjs" | "mts" | "cts" | "vue" | "svelte"
                | "astro" | "css" | "scss" | "less" | "sass" => self == Self::Node,
                "py" | "pyi" | "pyw" => self == Self::Python,
                _ => false,
            }
    }
}

#[derive(Clone)]
pub(super) struct Manifest {
    pub(super) path: PathBuf,
    pub(super) ecosystem: Ecosystem,
}

impl Manifest {
    pub(super) fn preferred(&self, file: &Path) -> bool {
        self.ecosystem.preferred(file)
    }
}

pub(super) fn find(root: &Path, start: &Path, file: &Path) -> Option<Manifest> {
    let ancestors = start.ancestors().take_while(|dir| dir.starts_with(root));
    for preferred in [true, false] {
        for directory in ancestors.clone() {
            if let Some(manifest) = in_directory(directory).find(|m| m.preferred(file) == preferred)
            {
                return Some(manifest);
            }
        }
    }
    let mut manifests = descendants(root);
    manifests.sort_by_key(|m| {
        (
            !m.preferred(file),
            m.path.components().count(),
            m.path.clone(),
        )
    });
    manifests.into_iter().next()
}

fn in_directory(directory: &Path) -> impl Iterator<Item = Manifest> + '_ {
    MANIFESTS.iter().filter_map(move |&name| {
        let path = directory.join(name);
        path.symlink_metadata().ok().filter(|meta| meta.is_file())?;
        Some(Manifest {
            path,
            ecosystem: Ecosystem::from_name(name),
        })
    })
}

fn descendants(root: &Path) -> Vec<Manifest> {
    ignore::WalkBuilder::new(root)
        .max_depth(Some(6))
        .require_git(false)
        .filter_entry(|entry| {
            !entry.file_type().is_some_and(|kind| kind.is_dir())
                || !matches!(
                    entry.file_name().to_str(),
                    Some("node_modules" | "vendor" | "target" | "dist" | "build" | "__pycache__")
                )
        })
        .build()
        .take(8_192)
        .filter_map(Result::ok)
        .filter(|entry| entry.depth() > 0 && entry.file_type().is_some_and(|kind| kind.is_file()))
        .filter_map(|entry| {
            let name = entry.file_name().to_str()?;
            let ecosystem = Ecosystem::from_name(name);
            MANIFESTS.contains(&name).then(|| Manifest {
                ecosystem,
                path: entry.into_path(),
            })
        })
        .collect()
}

type Versions = BTreeMap<String, BTreeSet<String>>;

struct Model {
    name: String,
    version: String,
    packages: BTreeMap<String, Package>,
    edges: Vec<Edge>,
}

impl Model {
    fn new(manifest: &Path, name: Option<&str>, version: Option<&str>) -> Self {
        Self {
            name: name
                .filter(|name| !name.is_empty())
                .map(str::to_owned)
                .unwrap_or_else(|| {
                    manifest
                        .parent()
                        .and_then(Path::file_name)
                        .map(|name| name.to_string_lossy().into_owned())
                        .unwrap_or_else(|| manifest.to_string_lossy().into_owned())
                }),
            version: version.unwrap_or_default().to_owned(),
            packages: BTreeMap::new(),
            edges: Vec::new(),
        }
    }

    fn add(&mut self, name: &str, alias: &str, requirement: &str, version: &str, kind: Kind) {
        if name.is_empty() {
            return;
        }
        let id = format!("dep:{name}@{version}");
        self.packages.entry(id.clone()).or_insert_with(|| {
            Package::declared(name.to_owned(), version.to_owned(), Origin::Registry)
        });
        self.edges.push(Edge {
            package: id,
            alias: alias.to_owned(),
            requirement: (!requirement.is_empty()).then(|| requirement.to_owned()),
            kind,
            platform: None,
            optional: false,
            indirect: false,
            declared: Some(true),
        });
    }

    fn finish(self, manifest: PathBuf, graph: &mut Graph) {
        let id = format!("member:{}", manifest.display());
        let mut member = Package::declared(self.name, self.version, Origin::Workspace);
        member.manifest = Some(manifest);
        member.dependencies = self.edges;
        graph.members.push(id.clone());
        graph.packages.insert(id, member);
        graph.packages.extend(self.packages);
    }
}

fn read(path: &Path) -> Option<String> {
    if !path
        .symlink_metadata()
        .ok()
        .is_some_and(|meta| meta.is_file() && meta.len() <= LIMIT)
    {
        return None;
    }
    let mut contents = String::new();
    File::open(path)
        .ok()?
        .take(LIMIT + 1)
        .read_to_string(&mut contents)
        .ok()?;
    (contents.len() as u64 <= LIMIT).then_some(contents)
}

fn table(path: &Path) -> Option<Table> {
    read(path)?.parse().ok()
}

fn json(path: &Path) -> Option<Value> {
    serde_json::from_str(&read(path)?).ok()
}

fn locked<'a>(versions: &'a Versions, name: &str) -> Option<&'a str> {
    let versions = versions.get(name)?;
    versions
        .first()
        .filter(|_| versions.len() == 1)
        .map(String::as_str)
}

fn toml_versions(directory: &Path, files: &[&str]) -> Versions {
    let mut versions = Versions::new();
    for file in files {
        if let Some(content) = table(&directory.join(file))
            && let Some(packages) = content.get("package").and_then(toml::Value::as_array)
        {
            for package in packages {
                if let (Some(name), Some(version)) = (
                    package.get("name").and_then(toml::Value::as_str),
                    package.get("version").and_then(toml::Value::as_str),
                ) {
                    versions
                        .entry(name.to_owned())
                        .or_default()
                        .insert(version.to_owned());
                }
            }
            break;
        }
    }
    versions
}

pub(super) fn graph(root: &Path, manifest: Manifest) -> Result<Graph, Failure> {
    let mut graph = Graph::declared();
    let directory = manifest.path.parent().ok_or(Failure::Read)?;
    let members = workspace_members(directory, &manifest);
    let primary = match manifest.ecosystem {
        Ecosystem::Go => manifest
            .path
            .file_name()
            .is_some_and(|name| name == "go.mod"),
        Ecosystem::Cargo if !members.is_empty() => {
            table(&manifest.path).is_some_and(|manifest| manifest.contains_key("package"))
        }
        _ => true,
    };
    if primary {
        read_model(root, &manifest)?.finish(manifest.path, &mut graph);
    }
    for member in members {
        if let Ok(model) = read_model(root, &member) {
            model.finish(member.path, &mut graph);
        }
    }
    (!graph.members.is_empty())
        .then_some(graph)
        .ok_or(Failure::Read)
}

fn workspace_members(directory: &Path, manifest: &Manifest) -> Vec<Manifest> {
    let (patterns, exclusions, marker) = match manifest.ecosystem {
        Ecosystem::Cargo => {
            let manifest = table(&manifest.path).unwrap_or_default();
            let workspace = manifest.get("workspace");
            let read = |key| {
                workspace
                    .and_then(|w| w.get(key))
                    .and_then(toml::Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(toml::Value::as_str)
                    .map(str::to_owned)
                    .collect()
            };
            (read("members"), read("exclude"), "Cargo.toml")
        }
        Ecosystem::Node => {
            let manifest = json(&manifest.path).unwrap_or_default();
            let workspaces = &manifest["workspaces"];
            let mut patterns: Vec<String> = workspaces
                .as_array()
                .or_else(|| workspaces["packages"].as_array())
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect();
            if let Some(config) = read(&directory.join("pnpm-workspace.yaml"))
                .and_then(|text| serde_saphyr::from_str::<Value>(&text).ok())
            {
                patterns.extend(
                    config["packages"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str)
                        .map(str::to_owned),
                );
            }
            let (included, excluded): (Vec<_>, Vec<_>) = patterns
                .into_iter()
                .partition(|pattern| !pattern.starts_with('!'));
            (
                included,
                excluded
                    .into_iter()
                    .map(|pattern| pattern[1..].to_owned())
                    .collect(),
                "package.json",
            )
        }
        Ecosystem::Go
            if manifest
                .path
                .file_name()
                .is_some_and(|name| name == "go.work") =>
        {
            let patterns = read(&manifest.path)
                .into_iter()
                .flat_map(|source| {
                    go_rows(&source, "use")
                        .into_iter()
                        .filter_map(|(name, _)| {
                            let name = name.trim_start_matches("./");
                            (!name.is_empty()).then(|| name.to_owned())
                        })
                        .collect::<Vec<_>>()
                })
                .collect();
            (patterns, Vec::new(), "go.mod")
        }
        _ => return Vec::new(),
    };
    let compile = |patterns: Vec<String>| {
        let mut set = globset::GlobSetBuilder::new();
        for pattern in patterns {
            if let Ok(glob) =
                globset::GlobBuilder::new(pattern.trim_start_matches("./").trim_end_matches('/'))
                    .literal_separator(true)
                    .build()
            {
                set.add(glob);
            }
        }
        set.build().ok()
    };
    let include_root = patterns
        .iter()
        .any(|pattern| matches!(pattern.as_str(), "." | "./"));
    let Some(included) = compile(patterns) else {
        return Vec::new();
    };
    if included.is_empty() && !include_root {
        return Vec::new();
    }
    let excluded = compile(exclusions);
    let mut members: Vec<_> = descendants(directory)
        .into_iter()
        .filter(|candidate| {
            candidate.path != manifest.path
                && candidate
                    .path
                    .file_name()
                    .is_some_and(|name| name == marker)
                && candidate
                    .path
                    .parent()
                    .and_then(|path| path.strip_prefix(directory).ok())
                    .is_some_and(|path| {
                        (included.is_match(path) || (include_root && path.as_os_str().is_empty()))
                            && !excluded.as_ref().is_some_and(|set| set.is_match(path))
                    })
        })
        .take(128)
        .collect();
    members.sort_by(|a, b| a.path.cmp(&b.path));
    members
}

fn read_model(root: &Path, manifest: &Manifest) -> Result<Model, Failure> {
    let path = &manifest.path;
    match manifest.ecosystem {
        Ecosystem::Cargo => cargo(root, path),
        Ecosystem::Go => go(path),
        Ecosystem::Node => json_model(root, path, false),
        Ecosystem::Composer => json_model(root, path, true),
        Ecosystem::Python => python::model(root, path),
    }
    .ok_or(Failure::Read)
}

fn cargo(root: &Path, path: &Path) -> Option<Model> {
    let manifest = table(path)?;
    let directory = path.parent()?;
    let package = manifest.get("package");
    let mut model = Model::new(
        path,
        package
            .and_then(|p| p.get("name"))
            .and_then(toml::Value::as_str),
        package
            .and_then(|p| p.get("version"))
            .and_then(toml::Value::as_str),
    );
    let workspace = directory
        .ancestors()
        .take_while(|p| p.starts_with(root))
        .find_map(|parent| {
            table(&parent.join("Cargo.toml"))
                .and_then(|manifest| manifest.get("workspace").cloned())
        });
    let shared = workspace
        .as_ref()
        .and_then(|workspace| workspace.get("dependencies"));
    let versions = directory
        .ancestors()
        .take_while(|p| p.starts_with(root))
        .map(|dir| toml_versions(dir, &["Cargo.lock"]))
        .find(|versions| !versions.is_empty())
        .unwrap_or_default();
    for section in std::iter::once(&manifest).chain(
        manifest
            .get("target")
            .and_then(toml::Value::as_table)
            .into_iter()
            .flat_map(|targets| targets.values().filter_map(toml::Value::as_table)),
    ) {
        for (key, kind) in [
            ("dependencies", Kind::Normal),
            ("dev-dependencies", Kind::Dev),
            ("build-dependencies", Kind::Build),
        ] {
            for (alias, spec) in section
                .get(key)
                .and_then(toml::Value::as_table)
                .into_iter()
                .flatten()
            {
                let spec = if spec.get("workspace").and_then(toml::Value::as_bool) == Some(true) {
                    shared.and_then(|d| d.get(alias)).unwrap_or(spec)
                } else {
                    spec
                };
                let name = spec
                    .get("package")
                    .and_then(toml::Value::as_str)
                    .unwrap_or(alias);
                let requirement = spec
                    .as_str()
                    .or_else(|| spec.get("version").and_then(toml::Value::as_str))
                    .unwrap_or("");
                model.add(
                    name,
                    alias,
                    requirement,
                    locked(&versions, name).unwrap_or(""),
                    kind,
                );
            }
        }
    }
    Some(model)
}

fn json_model(root: &Path, path: &Path, composer: bool) -> Option<Model> {
    let manifest = json(path)?;
    manifest.as_object()?;
    let directory = path.parent()?;
    let mut model = Model::new(
        path,
        manifest["name"].as_str(),
        manifest["version"].as_str(),
    );
    let mut versions = Versions::new();
    if composer && let Some(lock) = json(&directory.join("composer.lock")) {
        for key in ["packages", "packages-dev"] {
            for package in lock[key].as_array().into_iter().flatten() {
                if let (Some(name), Some(version)) =
                    (package["name"].as_str(), package["version"].as_str())
                {
                    versions
                        .entry(name.to_owned())
                        .or_default()
                        .insert(version.to_owned());
                }
            }
        }
    }
    let node_lock = (!composer)
        .then(|| {
            directory
                .ancestors()
                .take_while(|p| p.starts_with(root))
                .find_map(|p| {
                    ["npm-shrinkwrap.json", "package-lock.json"]
                        .iter()
                        .find_map(|lock| json(&p.join(lock)))
                        .map(|lock| (p, lock))
                })
        })
        .flatten();
    let fields: &[_] = if composer {
        &[("require", Kind::Normal), ("require-dev", Kind::Dev)]
    } else {
        &[
            ("dependencies", Kind::Normal),
            ("devDependencies", Kind::Dev),
            ("peerDependencies", Kind::Peer),
            ("optionalDependencies", Kind::Normal),
        ]
    };
    for (field, kind) in fields {
        for (name, requirement) in manifest[field].as_object().into_iter().flatten() {
            let Some(requirement) = requirement.as_str() else {
                continue;
            };
            let version = if composer {
                locked(&versions, name).map(str::to_owned)
            } else {
                node_version(root, directory, name, node_lock.as_ref())
            };
            model.add(
                name,
                name,
                requirement,
                version.as_deref().unwrap_or(""),
                *kind,
            );
        }
    }
    Some(model)
}

fn node_version(
    root: &Path,
    directory: &Path,
    name: &str,
    lock: Option<&(&Path, Value)>,
) -> Option<String> {
    let is_component = |value: &str| {
        !value.is_empty()
            && value != "."
            && value != ".."
            && value
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte))
    };
    let valid = if let Some(scoped) = name.strip_prefix('@') {
        scoped
            .split_once('/')
            .is_some_and(|(scope, package)| is_component(scope) && is_component(package))
    } else {
        is_component(name)
    };
    if !valid {
        return None;
    }
    for parent in directory.ancestors().take_while(|p| p.starts_with(root)) {
        if let Some((lock_root, lock)) = lock
            && let Ok(relative) = parent.strip_prefix(lock_root)
        {
            let prefix = relative.to_string_lossy().replace('\\', "/");
            let key = if prefix.is_empty() {
                format!("node_modules/{name}")
            } else {
                format!("{prefix}/node_modules/{name}")
            };
            if let Some(package) = lock["packages"].get(&key)
                && let Some(version) = package["version"]
                    .as_str()
                    .or_else(|| lock["packages"][package["resolved"].as_str()?]["version"].as_str())
            {
                return Some(version.to_owned());
            }
        }
        if let Some(content) = json(&parent.join("node_modules").join(name).join("package.json"))
            && let Some(version) = content["version"].as_str()
        {
            return Some(version.to_owned());
        }
    }
    lock?.1["dependencies"][name]["version"]
        .as_str()
        .map(str::to_owned)
}

fn go(path: &Path) -> Option<Model> {
    let source = read(path)?;
    let identity = go_rows(&source, "module").into_iter().next()?.0;
    let mut model = Model::new(path, Some(identity), None);
    for (name, version) in go_rows(&source, "require") {
        if !version.is_empty() {
            model.add(name, name, version, version, Kind::Normal);
        }
    }
    Some(model)
}

fn go_rows<'a>(source: &'a str, directive: &str) -> Vec<(&'a str, &'a str)> {
    let mut rows = Vec::new();
    let mut block = false;
    for line in source.lines() {
        let mut tokens = line
            .split_once("//")
            .map_or(line, |(body, _)| body)
            .split_whitespace();
        let Some(first) = tokens.next() else { continue };
        let item = if block {
            if first == ")" {
                block = false;
                continue;
            }
            first
        } else if first == directive {
            let Some(item) = tokens.next() else { continue };
            if item == "(" {
                block = true;
                continue;
            }
            item
        } else {
            continue;
        };
        rows.push((item.trim_matches('"'), tokens.next().unwrap_or("")));
    }
    rows
}

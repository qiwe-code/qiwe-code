//! Locate a selected Nest workspace and prepare its local CLI command.

use super::language_server::discovery;
use crate::domain::nestjs::{ModuleTarget, Options, Schematic, valid_name};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    fs::File,
    io::Read,
    path::{Component, Path, PathBuf},
};

pub(crate) const CONFIG: &str = "nest-cli.json";
const MAX_CONFIG: u64 = 256 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Error {
    Workspace,
    Configuration,
    Name,
    MissingCli,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Project {
    source_root: PathBuf,
    #[serde(default)]
    generate_options: GenerateOptions,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GenerateOptions {
    base_dir: Option<PathBuf>,
    flat: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Configuration {
    source_root: Option<PathBuf>,
    collection: Option<String>,
    #[serde(default)]
    projects: BTreeMap<String, Project>,
    #[serde(default)]
    generate_options: GenerateOptions,
}

#[derive(Clone, Debug)]
pub(crate) struct Workspace {
    pub root: PathBuf,
    selected: PathBuf,
    source_root: PathBuf,
    projects: BTreeMap<String, Project>,
    base_dir: PathBuf,
    flat: bool,
    default_collection: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Command {
    pub directory: PathBuf,
    pub program: PathBuf,
    pub arguments: Vec<String>,
}

impl Workspace {
    pub(crate) fn discover(root: &Path, selected: &Path) -> Result<Self, Error> {
        let root = root.canonicalize().map_err(|_| Error::Workspace)?;
        let selected = selected.canonicalize().map_err(|_| Error::Workspace)?;
        let selected = if selected.is_dir() {
            selected
        } else {
            selected.parent().ok_or(Error::Workspace)?.to_owned()
        };
        let workspace = selected
            .ancestors()
            .take_while(|directory| directory.starts_with(&root))
            .find(|directory| directory.join(CONFIG).is_file())
            .ok_or(Error::Workspace)?
            .to_owned();
        let config_file = workspace
            .join(CONFIG)
            .canonicalize()
            .map_err(|_| Error::Configuration)?;
        if !config_file.starts_with(&workspace) {
            return Err(Error::Configuration);
        }
        let mut buffer = Vec::new();
        File::open(config_file)
            .and_then(|file| file.take(MAX_CONFIG + 1).read_to_end(&mut buffer))
            .map_err(|_| Error::Configuration)?;
        if buffer.len() as u64 > MAX_CONFIG {
            return Err(Error::Configuration);
        }
        let config: Configuration =
            serde_json::from_slice(&buffer).map_err(|_| Error::Configuration)?;
        let source_root = local_path(config.source_root.unwrap_or_else(|| "src".into()))?;
        let base_dir = local_path(config.generate_options.base_dir.unwrap_or_default())?;
        let projects = config
            .projects
            .into_iter()
            .map(|(name, project)| {
                if !valid_name(&name) || name.contains('/') {
                    return Err(Error::Configuration);
                }
                let source_root = local_path(project.source_root)?;
                Ok((
                    name,
                    Project {
                        source_root,
                        ..project
                    },
                ))
            })
            .collect::<Result<_, _>>()?;
        Ok(Self {
            root: workspace,
            selected,
            source_root,
            projects,
            base_dir,
            flat: config.generate_options.flat.unwrap_or_default(),
            default_collection: config
                .collection
                .as_deref()
                .is_none_or(|name| name == "@nestjs/schematics"),
        })
    }

    pub(crate) fn projects(&self) -> impl Iterator<Item = &str> {
        self.projects.keys().map(String::as_str)
    }

    pub(crate) fn default_project(&self) -> Option<&str> {
        self.projects
            .iter()
            .filter(|(_, project)| {
                self.selected
                    .starts_with(self.root.join(&project.source_root))
            })
            .max_by_key(|(_, project)| project.source_root.components().count())
            .map(|(name, _)| name.as_str())
            .or_else(|| self.configured_default_project())
    }

    pub(crate) fn configured_default_project(&self) -> Option<&str> {
        self.projects.iter().find_map(|(name, project)| {
            (project.source_root == self.source_root).then_some(name.as_str())
        })
    }

    pub(crate) fn has_project(&self, name: &str) -> bool {
        self.projects.contains_key(name)
    }

    pub(crate) fn destination(&self, schematic: Schematic, project: Option<&str>) -> PathBuf {
        if schematic.starts_at_root() {
            return self.root.clone();
        }
        let source = self.source_directory(project);
        if self.selected.starts_with(&source) {
            self.selected.clone()
        } else {
            source
        }
    }

    fn source_directory(&self, project: Option<&str>) -> PathBuf {
        let root = project
            .and_then(|name| self.projects.get(name))
            .map_or(&self.source_root, |project| &project.source_root);
        self.root.join(root).join(&self.base_dir)
    }

    pub(crate) fn module_search_start(
        &self,
        schematic: Schematic,
        name: &str,
        project: Option<&str>,
        options: &Options,
    ) -> Option<PathBuf> {
        let default_collection = options
            .collection
            .as_deref()
            .map_or(self.default_collection, |name| name == "@nestjs/schematics");
        if !schematic.registers_in_module() || options.skip_import || !default_collection {
            return None;
        }
        let source = self.source_directory(project);
        let destination = self.destination(schematic, project);
        let relative = destination.strip_prefix(&source).ok()?;
        let name = if valid_name(name) { name } else { "" };
        let flat = options.flat == Some(true)
            || project
                .and_then(|name| self.projects.get(name))
                .and_then(|project| project.generate_options.flat)
                .unwrap_or(self.flat);
        let mut path = relative.join(name);
        if flat && !name.is_empty() {
            path.pop();
        }
        let normalized: PathBuf = path
            .iter()
            .map(|segment| normalize_component(&segment.to_string_lossy()))
            .collect();
        Some(source.join(normalized))
    }

    pub(crate) fn command(
        &self,
        boundary: &Path,
        schematic: Schematic,
        name: &str,
        project: Option<&str>,
        options: &Options,
    ) -> Result<Command, Error> {
        if !valid_name(name)
            || name
                .split('/')
                .any(|segment| super::file_operations::validate_name(segment).is_err())
        {
            return Err(Error::Name);
        }
        if project.is_some_and(|name| !self.has_project(name)) {
            return Err(Error::Configuration);
        }
        let destination = self.destination(schematic, project);
        let source = self.source_directory(project);
        let nearest_existing = destination.join(name);
        let nearest_existing = nearest_existing
            .ancestors()
            .find(|directory| directory.symlink_metadata().is_ok())
            .ok_or(Error::Workspace)?;
        if !nearest_existing
            .canonicalize()
            .map_err(|_| Error::Workspace)?
            .starts_with(&self.root)
        {
            return Err(Error::Workspace);
        }
        let relative = destination
            .strip_prefix(&source)
            .unwrap_or_else(|_| Path::new(""));
        let parameter = relative.join(name);
        let parameter = parameter
            .components()
            .map(|component| component.as_os_str().to_str().ok_or(Error::Name))
            .collect::<Result<Vec<_>, _>>()?
            .join("/");
        let boundary = boundary.canonicalize().map_err(|_| Error::Workspace)?;
        let search = discovery::search_directories(std::env::var_os("PATH").as_deref());
        self.command_with_search(&boundary, schematic, parameter, project, options, &search)
    }

    fn command_with_search(
        &self,
        boundary: &Path,
        schematic: Schematic,
        name: String,
        project: Option<&str>,
        options: &Options,
        search: &[PathBuf],
    ) -> Result<Command, Error> {
        let cli = self
            .root
            .ancestors()
            .take_while(|dir| dir.starts_with(boundary))
            .find_map(|dir| {
                discovery::npm_entry(
                    dir,
                    "nest",
                    "@nestjs/cli",
                    &[],
                    search.iter().map(PathBuf::as_path),
                )
            })
            .ok_or(Error::MissingCli)?;
        let mut arguments = cli.arguments;
        arguments.extend(["generate".into(), schematic.argument().into(), name]);
        if let Some(project) = project.filter(|_| !schematic.starts_at_root()) {
            arguments.extend(["--project".into(), project.into()]);
        }
        arguments.extend(options.arguments().map(str::to_owned));
        Ok(Command {
            directory: self.root.clone(),
            program: cli.program,
            arguments,
        })
    }
}

fn normalize_component(value: &str) -> String {
    let mut normalized = String::new();
    let mut previous_word = false;
    for character in value.chars() {
        if previous_word && character.is_ascii_uppercase() {
            normalized.push('-');
        }
        normalized.extend(
            character
                .to_lowercase()
                .map(|c| if c.is_whitespace() { '-' } else { c }),
        );
        previous_word = character.is_ascii_lowercase() || character.is_ascii_digit();
    }
    normalized
}

pub(crate) fn closest_module(root: &Path, start: &Path) -> ModuleTarget {
    for directory in start.ancestors().take_while(|path| path.starts_with(root)) {
        if !directory
            .canonicalize()
            .is_ok_and(|path| path.starts_with(root))
        {
            continue;
        }
        let Ok(entries) = directory.read_dir() else {
            continue;
        };
        let mut modules = entries.flatten().filter(|entry| {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            (name.ends_with(".module.ts") || name.ends_with(".module.js"))
                && entry.file_type().is_ok_and(|kind| kind.is_file())
        });
        if let Some(module) = modules.next() {
            return if modules.next().is_some() {
                ModuleTarget::Ambiguous
            } else {
                ModuleTarget::Found(module.path())
            };
        }
    }
    ModuleTarget::Missing
}

fn local_path(path: PathBuf) -> Result<PathBuf, Error> {
    if path
        .components()
        .all(|part| matches!(part, Component::CurDir | Component::Normal(_)))
    {
        Ok(path
            .components()
            .filter_map(|part| match part {
                Component::Normal(name) => Some(name),
                _ => None,
            })
            .collect())
    } else {
        Err(Error::Configuration)
    }
}

#[cfg(test)]
mod tests;

//! Read Python project declarations and unambiguous local lockfile versions.

use super::{Kind, Model, Versions, locked, read, table, toml_versions};
use std::{collections::BTreeSet, path::Path};

pub(super) fn model(root: &Path, path: &Path) -> Option<Model> {
    let directory = path.parent()?;
    let mut versions = toml_versions(directory, &["uv.lock", "poetry.lock"]);
    if let Some(lock) = super::json(&directory.join("Pipfile.lock")) {
        for group in ["default", "develop"] {
            for (name, package) in lock[group].as_object().into_iter().flatten() {
                if let Some(version) = package["version"].as_str().and_then(exact_version) {
                    versions
                        .entry(normalize_name(name))
                        .or_default()
                        .insert(version.to_owned());
                }
            }
        }
    }
    let versions = versions
        .into_iter()
        .fold(Versions::new(), |mut all, (name, values)| {
            all.entry(normalize_name(&name)).or_default().extend(values);
            all
        });
    let marker = path.file_name()?.to_str()?;
    let mut declarations = Model::new(path, None, None);
    match marker {
        "pyproject.toml" => {
            let manifest = table(path)?;
            let project = manifest.get("project");
            let poetry = manifest.get("tool").and_then(|tool| tool.get("poetry"));
            let metadata = |key| {
                project
                    .and_then(|p| p.get(key))
                    .or_else(|| poetry.and_then(|p| p.get(key)))
                    .and_then(toml::Value::as_str)
            };
            declarations = Model::new(path, metadata("name"), metadata("version"));
            let mut add = |requirements: Option<&toml::Value>, kind| {
                for spec in requirements
                    .and_then(toml::Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(toml::Value::as_str)
                {
                    requirement(&mut declarations, &versions, spec, kind);
                }
            };
            add(project.and_then(|p| p.get("dependencies")), Kind::Normal);
            for groups in [
                project.and_then(|p| p.get("optional-dependencies")),
                manifest.get("dependency-groups"),
            ] {
                for list in groups
                    .and_then(toml::Value::as_table)
                    .into_iter()
                    .flat_map(|table| table.values())
                {
                    add(Some(list), Kind::Dev);
                }
            }
            add_table(
                &mut declarations,
                &versions,
                poetry.and_then(|p| p.get("dependencies")),
                Kind::Normal,
            );
            add_table(
                &mut declarations,
                &versions,
                poetry.and_then(|p| p.get("dev-dependencies")),
                Kind::Dev,
            );
            if let Some(groups) = poetry
                .and_then(|p| p.get("group"))
                .and_then(toml::Value::as_table)
            {
                for group in groups.values() {
                    add_table(
                        &mut declarations,
                        &versions,
                        group.get("dependencies"),
                        Kind::Dev,
                    );
                }
            }
        }
        "Pipfile" => {
            let manifest = table(path)?;
            add_table(
                &mut declarations,
                &versions,
                manifest.get("packages"),
                Kind::Normal,
            );
            add_table(
                &mut declarations,
                &versions,
                manifest.get("dev-packages"),
                Kind::Dev,
            );
        }
        _ => {
            read(path)?;
        }
    }
    if declarations.edges.is_empty() {
        let primary = if marker.starts_with("requirements") {
            Some(path.to_owned())
        } else {
            ["requirements.txt", "requirements.in"]
                .iter()
                .map(|name| directory.join(name))
                .find(|path| path.is_file())
        };
        let mut visited = BTreeSet::new();
        if let Some(path) = primary {
            let kind = if path
                .file_name()
                .is_some_and(|file| file == "requirements-dev.txt")
            {
                Kind::Dev
            } else {
                Kind::Normal
            };
            requirements(
                root,
                &path,
                &versions,
                &mut declarations,
                &mut visited,
                kind,
            );
        }
        requirements(
            root,
            &directory.join("requirements-dev.txt"),
            &versions,
            &mut declarations,
            &mut visited,
            Kind::Dev,
        );
    }
    Some(declarations)
}

fn add_table(model: &mut Model, versions: &Versions, table: Option<&toml::Value>, kind: Kind) {
    for (name, spec) in table.and_then(toml::Value::as_table).into_iter().flatten() {
        if name.eq_ignore_ascii_case("python") {
            continue;
        }
        let spec = spec
            .as_str()
            .or_else(|| spec.get("version").and_then(toml::Value::as_str))
            .unwrap_or("");
        add(model, versions, name, spec, kind);
    }
}

fn requirements(
    root: &Path,
    path: &Path,
    versions: &Versions,
    model: &mut Model,
    visited: &mut BTreeSet<std::path::PathBuf>,
    kind: Kind,
) {
    if visited.len() >= 16 {
        return;
    }
    let Some(path) = dunce::canonicalize(path)
        .ok()
        .filter(|path| path.starts_with(root))
    else {
        return;
    };
    if !visited.insert(path.clone()) {
        return;
    }
    let Some(contents) = read(&path) else {
        return;
    };
    for line in contents.lines() {
        let line = line.split_once(" #").map_or(line, |(spec, _)| spec).trim();
        let include = ["-r ", "--requirement ", "--requirement="]
            .iter()
            .find_map(|prefix| line.strip_prefix(prefix));
        if let Some(file) = include {
            if let Some(parent) = path.parent() {
                requirements(
                    root,
                    &parent.join(file.trim()),
                    versions,
                    model,
                    visited,
                    kind,
                );
            }
        } else {
            requirement(model, versions, line, kind);
        }
    }
}

fn requirement(model: &mut Model, versions: &Versions, spec: &str, kind: Kind) {
    let end = spec
        .find(|c: char| !c.is_ascii_alphanumeric() && !"-_.".contains(c))
        .unwrap_or(spec.len());
    let (name, tail) = spec.split_at(end);
    if name.starts_with(|c: char| c.is_ascii_alphanumeric())
        && (tail.is_empty() || tail.starts_with([' ', '[', '!', '=', '<', '>', '~', ';', '@']))
    {
        add(model, versions, name, tail.trim(), kind);
    }
}

fn add(model: &mut Model, versions: &Versions, name: &str, spec: &str, kind: Kind) {
    let key = normalize_name(name);
    let version = locked(versions, &key)
        .or_else(|| exact_version(spec))
        .unwrap_or("");
    model.add(&key, name, spec, version, kind);
}

fn normalize_name(name: &str) -> String {
    name.split(['-', '_', '.'])
        .filter(|part| !part.is_empty())
        .map(str::to_ascii_lowercase)
        .collect::<Vec<_>>()
        .join("-")
}

fn exact_version(spec: &str) -> Option<&str> {
    let value = spec.strip_prefix("==")?.split(';').next()?.trim();
    (!value.is_empty()
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b".+-!".contains(&byte)))
    .then_some(value)
}

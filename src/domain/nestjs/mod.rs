//! The generator choices and arguments supported by the NestJS integration.

use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ModuleTarget {
    Found(PathBuf),
    Ambiguous,
    Missing,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Schematic {
    App,
    Class,
    Configuration,
    #[default]
    Controller,
    Decorator,
    Filter,
    Gateway,
    Guard,
    Interceptor,
    Interface,
    Library,
    Middleware,
    Module,
    Pipe,
    Provider,
    Resolver,
    Resource,
    Service,
    SubApp,
}

impl Schematic {
    pub(crate) const ALL: [Self; 19] = [
        Self::App,
        Self::Class,
        Self::Configuration,
        Self::Controller,
        Self::Decorator,
        Self::Filter,
        Self::Gateway,
        Self::Guard,
        Self::Interceptor,
        Self::Interface,
        Self::Library,
        Self::Middleware,
        Self::Module,
        Self::Pipe,
        Self::Provider,
        Self::Resolver,
        Self::Resource,
        Self::Service,
        Self::SubApp,
    ];

    pub(crate) fn argument(self) -> &'static str {
        match self {
            Self::App | Self::SubApp => "app",
            Self::Class => "class",
            Self::Configuration => "configuration",
            Self::Controller => "controller",
            Self::Decorator => "decorator",
            Self::Filter => "filter",
            Self::Gateway => "gateway",
            Self::Guard => "guard",
            Self::Interceptor => "interceptor",
            Self::Interface => "interface",
            Self::Library => "library",
            Self::Middleware => "middleware",
            Self::Module => "module",
            Self::Pipe => "pipe",
            Self::Provider => "provider",
            Self::Resolver => "resolver",
            Self::Resource => "resource",
            Self::Service => "service",
        }
    }

    pub(crate) fn label_id(self) -> &'static str {
        match self {
            Self::SubApp => "sub-app",
            schematic => schematic.argument(),
        }
    }

    pub(crate) fn starts_at_root(self) -> bool {
        matches!(
            self,
            Self::App | Self::SubApp | Self::Library | Self::Configuration
        )
    }

    pub(crate) fn registers_in_module(self) -> bool {
        matches!(
            self,
            Self::Controller
                | Self::Gateway
                | Self::Module
                | Self::Provider
                | Self::Resolver
                | Self::Resource
                | Self::Service
        )
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Options {
    pub dry_run: bool,
    pub flat: Option<bool>,
    pub spec: Option<bool>,
    pub skip_import: bool,
    pub collection: Option<String>,
    pub spec_file_suffix: Option<String>,
    pub format: bool,
    pub non_interactive: bool,
    pub resource_type: Option<String>,
    pub crud: Option<bool>,
    pub library_prefix: Option<String>,
}

impl Options {
    pub(crate) fn arguments(&self) -> impl Iterator<Item = &str> {
        [
            self.dry_run.then_some("--dry-run"),
            self.flat
                .map(|flat| if flat { "--flat" } else { "--no-flat" }),
            self.spec
                .map(|spec| if spec { "--spec" } else { "--no-spec" }),
            self.skip_import.then_some("--skip-import"),
            self.format.then_some("--format"),
            self.non_interactive.then_some("--no-interactive"),
            self.crud
                .map(|crud| if crud { "--crud" } else { "--no-crud" }),
        ]
        .into_iter()
        .flatten()
        .chain(
            self.collection
                .as_deref()
                .into_iter()
                .flat_map(|value| ["--collection", value]),
        )
        .chain(
            self.resource_type
                .as_deref()
                .into_iter()
                .flat_map(|value| ["--type", value]),
        )
        .chain(
            self.library_prefix
                .as_deref()
                .into_iter()
                .flat_map(|value| ["--prefix", value]),
        )
        .chain(
            self.spec_file_suffix
                .as_deref()
                .into_iter()
                .flat_map(|value| ["--spec-file-suffix", value]),
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Flag {
    DryRun,
    Project,
    Flat,
    NoFlat,
    Spec,
    NoSpec,
    SkipImport,
    Collection,
    SpecFileSuffix,
}

impl Flag {
    const ALL: [Self; 9] = [
        Self::DryRun,
        Self::Project,
        Self::Flat,
        Self::NoFlat,
        Self::Spec,
        Self::NoSpec,
        Self::SkipImport,
        Self::Collection,
        Self::SpecFileSuffix,
    ];

    pub(crate) fn argument(self) -> &'static str {
        match self {
            Self::DryRun => "--dry-run",
            Self::Project => "--project",
            Self::Flat => "--flat",
            Self::NoFlat => "--no-flat",
            Self::Spec => "--spec",
            Self::NoSpec => "--no-spec",
            Self::SkipImport => "--skip-import",
            Self::Collection => "--collection",
            Self::SpecFileSuffix => "--spec-file-suffix",
        }
    }

    pub(crate) fn suggestions(input: &str, allow_project: bool) -> impl Iterator<Item = Self> {
        let (_, prefix) = flag_prefix(input);
        let prefix = prefix.to_ascii_lowercase();
        Self::ALL.into_iter().filter(move |flag| {
            (allow_project || *flag != Self::Project)
                && prefix.starts_with('-')
                && flag.argument().starts_with(&prefix)
        })
    }

    pub(crate) fn complete(self, input: &str) -> String {
        let (before, _) = flag_prefix(input);
        format!("{before}{} ", self.argument())
    }
}

fn flag_prefix(input: &str) -> (&str, &str) {
    let prefix = input.rsplit(char::is_whitespace).next().unwrap_or_default();
    input.split_at(input.len() - prefix.len())
}

pub(crate) fn parse_flags(input: &str) -> Option<(Options, Option<String>)> {
    let mut options = Options::default();
    let mut project = None;
    let mut arguments = shell_words::split(input).ok()?.into_iter().peekable();
    while let Some(argument) = arguments.next() {
        let (flag, inline) = argument
            .split_once('=')
            .map_or((argument.as_str(), None), |(name, value)| {
                (name, Some(value))
            });
        match (flag, inline) {
            ("-d" | "--dry-run", None) => options.dry_run = true,
            ("--flat", None) => options.flat = Some(true),
            ("--no-flat", None) => options.flat = Some(false),
            ("--spec", None) => options.spec = Some(true),
            ("--no-spec", None) => options.spec = Some(false),
            ("--skip-import", None) => options.skip_import = true,
            ("--format", None) => options.format = true,
            ("--no-interactive", None) => options.non_interactive = true,
            ("--no-crud", None) => options.crud = Some(false),
            ("--crud", value) => {
                let value = value
                    .map(str::to_owned)
                    .or_else(|| arguments.next_if(|next| !next.starts_with('-')));
                options.crud = match value.as_deref() {
                    None | Some("true") => Some(true),
                    Some("false") => Some(false),
                    _ => return None,
                };
            }
            ("-p" | "--project", value) => {
                project = Some(read_flag_name(value, &mut arguments)?);
            }
            ("-c" | "--collection", value) => {
                let collection = read_flag_value(value, &mut arguments)?;
                let is_package = if let Some(scoped) = collection.strip_prefix('@') {
                    scoped
                        .split_once('/')
                        .is_some_and(|(scope, name)| is_name(scope) && is_name(name))
                } else {
                    is_name(&collection)
                };
                if !is_package {
                    return None;
                }
                options.collection = Some(collection);
            }
            ("--spec-file-suffix", value) => {
                options.spec_file_suffix = Some(read_flag_name(value, &mut arguments)?);
            }
            ("--type", value) => {
                options.resource_type = Some(read_flag_name(value, &mut arguments)?);
            }
            ("--prefix", value) => {
                let prefix = read_flag_value(value, &mut arguments)?;
                if !valid_name(prefix.strip_prefix('@').unwrap_or(&prefix)) {
                    return None;
                }
                options.library_prefix = Some(prefix);
            }
            _ => return None,
        }
    }
    Some((options, project))
}

fn is_name(name: &str) -> bool {
    valid_name(name) && !name.contains('/')
}

fn read_flag_name(
    value: Option<&str>,
    arguments: &mut impl Iterator<Item = String>,
) -> Option<String> {
    read_flag_value(value, arguments).filter(|value| is_name(value))
}

fn read_flag_value(
    value: Option<&str>,
    arguments: &mut impl Iterator<Item = String>,
) -> Option<String> {
    let value = value.map(str::to_owned).or_else(|| arguments.next())?;
    (!value.is_empty() && !value.starts_with('-') && !value.contains('\0')).then_some(value)
}

pub(crate) fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 200
        && name.split('/').all(|segment| {
            segment
                .as_bytes()
                .first()
                .is_some_and(u8::is_ascii_alphanumeric)
                && segment
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
                && !segment.ends_with('.')
        })
}

#[cfg(test)]
mod tests;

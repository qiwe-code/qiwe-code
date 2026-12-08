//! The generator choices and arguments supported by the NestJS integration.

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

    pub(crate) fn starts_at_root(self) -> bool {
        matches!(
            self,
            Self::App | Self::SubApp | Self::Library | Self::Configuration
        )
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Options {
    pub dry_run: bool,
    pub flat: Option<bool>,
    pub spec: Option<bool>,
    pub skip_import: bool,
}

impl Options {
    pub(crate) fn arguments(&self) -> impl Iterator<Item = &'static str> {
        [
            self.dry_run.then_some("--dry-run"),
            self.flat
                .map(|flat| if flat { "--flat" } else { "--no-flat" }),
            self.spec
                .map(|spec| if spec { "--spec" } else { "--no-spec" }),
            self.skip_import.then_some("--skip-import"),
        ]
        .into_iter()
        .flatten()
    }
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

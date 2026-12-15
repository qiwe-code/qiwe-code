use super::*;
use crate::ui::theme::iced;
use crate::{
    app::Navigation,
    domain::workspace::FileEntry,
    i18n::{I18n, Key, Language},
};
use std::rc::Rc;

fn app() -> App {
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.loaded = true;
    app.navigation = Navigation::Files;
    app.workspace
        .create_space("Work".to_owned(), vec![PathBuf::from("/project")]);
    let _ = app.load_file_tree();
    app
}

fn directory(app: &mut App, path: &str, entries: Vec<FileEntry>) {
    let _ = app.update_files(Event::Index(
        app.files.epoch,
        project_index::Event::Directory(path.into(), Ok(entries)),
    ));
}

fn entry(path: &str, directory: bool) -> FileEntry {
    let path = PathBuf::from(path);
    FileEntry {
        name: path.file_name().unwrap().to_string_lossy().into_owned(),
        path,
        directory,
    }
}

#[test]
fn project_arrows_move_between_parent_children_and_visible_siblings() {
    use iced::keyboard::key::Named;
    use std::path::Path;
    for preview in [false, true] {
        let mut app = app();
        app.workspace.preferences.preview_tab = preview;
        directory(
            &mut app,
            "/project",
            vec![entry("/project/src", true), entry("/project/end.rs", false)],
        );
        directory(
            &mut app,
            "/project/src",
            vec![
                entry("/project/src/a.rs", false),
                entry("/project/src/b.rs", false),
            ],
        );
        app.expanded.insert("/project/src".into());
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
        ui.click("end.rs").unwrap();
        for key in [
            Named::ArrowUp,
            Named::ArrowLeft,
            Named::ArrowRight,
            Named::Enter,
            Named::ArrowDown,
            Named::Enter,
            Named::ArrowLeft,
            Named::ArrowLeft,
        ] {
            ui.tap_key(key);
        }
        let messages = ui.into_messages().collect::<Vec<_>>();
        assert!(
            matches!(messages.as_slice(), [
            _, Message::OpenFile(first), Message::OpenFile(second), Message::ToggleFolder(parent)
        ] if first == Path::new("/project/src/a.rs") && second == Path::new("/project/src/b.rs") && parent == Path::new("/project/src")),
            "{messages:?}"
        );
    }
}

#[tokio::test]
async fn nestjs_file_menu_opens_the_generator_with_localized_flags_and_module() {
    use crate::infrastructure::language_server::routing::Installed;
    use iced::{futures::StreamExt, mouse, widget::Id};
    use iced_test::runtime::{Action, task};
    use std::{fs, sync::Arc};

    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path().canonicalize().unwrap();
    let config = root.join("nest-cli.json");
    fs::write(&config, "{}").unwrap();
    fs::create_dir(root.join("src")).unwrap();
    fs::write(root.join("src/app.module.ts"), "").unwrap();
    let profile = crate::domain::language::pack::parse(
        br#"{"schema":1,"id":"nestjs","version":"1.0.0","routes":[{"languages":{"ts":"typescript"},"server":{"program":"nest-adapter"}}]}"#,
    )
    .unwrap();
    for language in [Language::English, Language::Russian, Language::Spanish] {
        let mut app = App::new(Rc::new(I18n::new(language)));
        app.loaded = true;
        app.navigation = Navigation::Files;
        app.workspace
            .create_space("Nest".into(), vec![root.clone()]);
        app.workspace.preferences.interface_animations = false;
        let checkboxes = language != Language::English;
        let _ = app.update(Message::SetNestjsGeneratorCheckboxes(checkboxes));
        app.sync_panels();
        app.editor.packs = Arc::new(vec![Installed {
            profile: profile.clone(),
            enabled: true,
            executable: PathBuf::new(),
        }]);
        app.tree
            .insert(root.clone(), vec![entry(config.to_str().unwrap(), false)]);
        assert!(app.nestjs_icons_for(&root.join("src/app.module.ts")));
        let _ = app.update(Message::SetNestjsFileIcons(false));
        assert!(!app.nestjs_icons_for(&root.join("src/app.module.ts")));
        let settings = iced::Settings {
            default_font: crate::ui::theme::font(),
            ..Default::default()
        };
        let mut ui = iced_test::Simulator::with_size(settings.clone(), (1080., 720.), app.view());
        let bounds = ui
            .find(Id::from(format!("file-tree-{}", config.display())))
            .unwrap()
            .visible_bounds()
            .unwrap();
        ui.point_at(bounds.center());
        ui.simulate([iced::Event::Mouse(mouse::Event::ButtonPressed(
            mouse::Button::Right,
        ))]);
        let clicks = ui.into_messages().collect::<Vec<_>>();
        let [click @ Message::Files(Event::OpenMenu(path, point))] = clicks.as_slice() else {
            panic!("right-click on a file must open its menu");
        };
        assert_eq!(path, &config);
        let point = *point;
        let mut locate = task::into_stream(app.update(click.clone())).unwrap();
        let Some(Action::Output(located)) = locate.next().await else {
            panic!("file menu must discover the Nest project");
        };
        let _ = app.update(located);
        let mut ui = iced_test::Simulator::with_size(settings.clone(), (1080., 720.), app.view());
        let menu = ui
            .find(Submenu::New.id())
            .unwrap()
            .visible_bounds()
            .unwrap();
        drop(ui);
        let _ = app.update(Message::Files(Event::Options(Submenu::New)));
        let _ = app.update(Message::Files(Event::OptionsAnchor(
            Submenu::New,
            config.clone(),
            point,
            Some(menu),
        )));
        let service = app.i18n.text(Key::NestNewService);
        let mut ui = iced_test::Simulator::with_size(settings.clone(), (1080., 720.), app.view());
        ui.click(service).unwrap();
        let open = ui
            .into_messages()
            .find(|msg| matches!(msg, Message::Files(Event::Nestjs(_))))
            .unwrap();
        let mut load = task::into_stream(app.update(open)).unwrap();
        while let Some(action) = load.next().await {
            if let Action::Output(located) = action {
                let _ = app.update(located);
            }
        }
        let flags = app.i18n.text(Key::NestFlags);
        let mut args = crate::i18n::FluentArgs::new();
        args.set(
            "path",
            PathBuf::from("src")
                .join("app.module.ts")
                .to_string_lossy()
                .into_owned(),
        );
        let module = app.i18n.format(Key::NestNearestModule, &args);
        let mut ui = iced_test::Simulator::with_size(settings.clone(), (1080., 720.), app.view());
        assert!(ui.find(flags).is_ok());
        assert!(ui.find(module).is_ok());
        let omit_tests = app.i18n.text(Key::NestNoSpec);
        assert_eq!(ui.find(omit_tests.clone()).is_ok(), checkboxes);
        drop(ui);
        let _ = app.update(nestjs::message(nestjs::Event::Flags("--dr".into())));
        let mut ui = iced_test::Simulator::with_size(settings.clone(), (1080., 720.), app.view());
        ui.click("--dry-run").unwrap();
        for msg in ui.into_messages() {
            let _ = app.update(msg);
        }
        assert_eq!(app.files.nestjs.draft.as_ref().unwrap().flags, "--dry-run ");
        let mut ui = iced_test::Simulator::with_size(settings, (1080., 720.), app.view());
        assert!(ui.find(app.i18n.text(Key::NestPreview)).is_ok());
        if checkboxes {
            ui.click(omit_tests).unwrap();
            for msg in ui.into_messages() {
                let _ = app.update(msg);
            }
            assert_eq!(
                app.files.nestjs.draft.as_ref().unwrap().flags,
                "--dry-run --no-spec"
            );
        }
    }
}

#[tokio::test]
async fn keyboard_compact_nestjs_form_navigates_choices_suggestions_and_preview() {
    use crate::{
        app::tabs::tests::WorkspaceKeyboard,
        domain::nestjs::{Flag, Schematic},
        infrastructure::{language_server::routing::Installed, nestjs::Workspace},
    };
    use iced::{keyboard::key::Named::*, widget::Id};
    use nestjs::Event as Generator;
    use std::{fs, sync::Arc};

    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path().canonicalize().unwrap();
    let config = root.join("nest-cli.json");
    fs::write(&config, r#"{"sourceRoot":"admin/src","projects":{"admin":{"sourceRoot":"admin/src"},"api":{"sourceRoot":"api/src"}}}"#).unwrap();
    let mut keyboard = WorkspaceKeyboard::new().await;
    for language in [Language::English, Language::Russian, Language::Spanish] {
        let mut app = app();
        app.save_blocked = true;
        app.i18n = Rc::new(I18n::new(language));
        app.workspace.preferences.interface_animations = false;
        app.workspace.preferences.nestjs_generator_checkboxes = true;
        app.workspace.spaces[0].projects[0].directory = root.clone();
        app.tree
            .insert(root.clone(), vec![entry(config.to_str().unwrap(), false)]);
        app.editor.packs = Arc::new(vec![Installed {
            profile: crate::domain::language::pack::parse(
                br#"{"schema":1,"id":"nestjs","version":"1.0.0","routes":[{"languages":{"ts":"typescript"},"server":{"program":"nest-adapter"}}]}"#,
            ).unwrap(),
            enabled: true,
            executable: PathBuf::new(),
        }]);
        let _ = app.update_files(Event::OpenMenu(config.clone(), iced::Point::ORIGIN));
        app.files.nestjs.workspace = Some(Workspace::discover(&root, &config).unwrap());
        let task = app.update_nestjs(Generator::Open(Schematic::Controller));
        keyboard.expect_focus(&app, task, nestjs::NAME_INPUT).await;
        let _ = app.update_nestjs(Generator::Name("invoice".into()));
        let _ = app.update_nestjs(Generator::Flags("--".into()));
        fn view(app: &App) -> iced_test::Simulator<'_, Message, iced::Theme> {
            iced_test::Simulator::with_size(iced::Settings::default(), (540., 360.), app.view())
        }
        let mut ui = view(&app);
        for key in [Tab, ArrowRight, Tab, ArrowRight, Tab, Tab, Tab, End, Enter] {
            ui.tap_key(key);
        }
        let bounds = ui
            .find("--spec-file-suffix")
            .unwrap()
            .visible_bounds()
            .unwrap();
        assert!(
            bounds.height > 0. && bounds.y + bounds.height <= 360.,
            "{bounds:?}"
        );
        let events = ui.into_messages().collect::<Vec<_>>();
        assert!(
            matches!(events.as_slice(), [
            Message::Files(Event::Nestjs(Generator::Schematic(Schematic::Decorator))),
            Message::Files(Event::Nestjs(Generator::Project(Some(project)))),
            Message::Files(Event::Nestjs(Generator::CompleteFlag(Flag::SpecFileSuffix))),
        ] if project == "api"),
            "{events:?}"
        );
        for event in events {
            let _ = app.update(event);
        }
        assert_eq!(
            app.files.nestjs.draft.as_ref().unwrap().flags,
            "--spec-file-suffix "
        );
        let task = app.update_nestjs(Generator::Run);
        keyboard.expect_focus(&app, task, nestjs::FLAGS_INPUT).await;
        let mut ui = view(&app);
        assert!(
            ui.find(app.i18n.text(Key::NestInvalidFlags))
                .unwrap()
                .visible_bounds()
                .is_some()
        );
        drop(ui);
        let _ = app.update_nestjs(Generator::Flags("--dry-run ".into()));
        let mut ui = view(&app);
        for _ in 0..4 {
            ui.tap_key(Tab);
        }
        assert!(
            ui.find(Id::new(nestjs::FLAGS_INPUT))
                .unwrap()
                .visible_bounds()
                .is_some()
        );
        for _ in 0..6 {
            ui.tap_key(Tab);
            ui.tap_key(Space);
        }
        for key in [Tab, Tab, Enter, Escape] {
            ui.tap_key(key);
        }
        assert!(
            ui.find(app.i18n.text(Key::NestPreview))
                .unwrap()
                .visible_bounds()
                .is_some()
        );
        let events = ui.into_messages().collect::<Vec<_>>();
        assert!(
            matches!(
                events.as_slice(),
                [
                    Message::Files(Event::Nestjs(Generator::Flat(Some(true)))),
                    Message::Files(Event::Nestjs(Generator::Flat(Some(false)))),
                    Message::Files(Event::Nestjs(Generator::DryRun(false))),
                    Message::Files(Event::Nestjs(Generator::Spec(Some(true)))),
                    Message::Files(Event::Nestjs(Generator::Spec(Some(false)))),
                    Message::Files(Event::Nestjs(Generator::SkipImport(true))),
                    Message::Files(Event::Nestjs(Generator::Run)),
                    Message::Files(Event::Nestjs(Generator::Close)),
                ]
            ),
            "{events:?}"
        );
        // Dispatch only cancellation. The test never starts the generator.
        let task = app.update(events.last().unwrap().clone());
        keyboard
            .expect_focus(&app, task, format!("project:{}", config.display()))
            .await;
    }
}

#[cfg(unix)]
#[tokio::test]
#[ignore = "requires Node and IWE_TEST_NEST_NODE_MODULES with the installed Nest CLI"]
async fn nestjs_generator_runs_the_project_cli_in_the_integrated_terminal() {
    use crate::{
        app::modules::Event as ModuleEvent,
        domain::nestjs::Schematic,
        infrastructure::language_server::routing::Installed,
        modules::terminal::{Event as TerminalEvent, Program, Status},
    };
    use iced::{
        advanced::subscription::into_recipes,
        futures::{StreamExt, stream},
    };
    use iced_test::runtime::{Action, task};
    use std::{fs, os::unix::fs::symlink, sync::Arc, time::Duration};

    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path().canonicalize().unwrap();
    let selected = root.join("apps/api/src/billing");
    fs::create_dir_all(&selected).unwrap();
    let dependencies = std::env::var_os("IWE_TEST_NEST_NODE_MODULES").unwrap();
    symlink(dependencies, root.join("node_modules")).unwrap();
    fs::write(
        root.join("nest-cli.json"),
        r#"{"collection":"@nestjs/schematics","sourceRoot":"apps/api/src","monorepo":true,"root":"apps/api","projects":{"api":{"type":"application","root":"apps/api","sourceRoot":"apps/api/src"}}}"#,
    ).unwrap();
    fs::write(root.join("tsconfig.json"), r#"{"compilerOptions":{}}"#).unwrap();
    fs::write(
        root.join("package.json"),
        r#"{"name":"nest-fixture","dependencies":{"@nestjs/core":"11.0.0"}}"#,
    )
    .unwrap();
    let module = root.join("apps/api/src/app.module.ts");
    let original =
        "import { Module } from '@nestjs/common';\n@Module({})\nexport class AppModule {}\n";
    fs::write(&module, original).unwrap();
    let generated = selected.join("payments.controller.ts");

    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.loaded = true;
    app.save_blocked = true;
    app.workspace
        .create_space("Nest".into(), vec![root.clone()]);
    app.editor.packs = Arc::new(vec![Installed {
        profile: crate::domain::language::pack::parse(
            br#"{"schema":1,"id":"nestjs","version":"1.0.0","routes":[{"languages":{"ts":"typescript"},"server":{"program":"nest-adapter"}}]}"#,
        ).unwrap(),
        enabled: true,
        executable: PathBuf::new(),
    }]);
    for (schematic, name, flags, answer) in [
        (
            Schematic::Controller,
            "payments",
            "--flat --no-spec --dry-run",
            None,
        ),
        (Schematic::Controller, "payments", "--flat --no-spec", None),
        (
            Schematic::Library,
            "billing-tools",
            "--dry-run",
            Some(b"@app\r".as_slice()),
        ),
    ] {
        let locate = app.update(Message::Files(Event::OpenMenu(
            selected.clone(),
            iced::Point::ORIGIN,
        )));
        run_outputs(&mut app, locate).await;
        let _ = app.update(nestjs::message(nestjs::Event::Open(schematic)));
        let _ = app.update(nestjs::message(nestjs::Event::Name(name.into())));
        let _ = app.update(nestjs::message(nestjs::Event::Flags(flags.into())));
        let run = app.update(nestjs::message(nestjs::Event::Run));
        run_outputs(&mut app, run).await;
        assert!(app.modules.terminal.open);
        let tab = app.modules.terminal.active_tab().unwrap();
        assert_eq!(tab.program, Some(Program::Nestjs));
        let request = tab.request;
        let mut events = into_recipes(tab.subscription())
            .pop()
            .expect("Nest CLI terminal session")
            .stream(Box::pin(stream::pending()));
        let mut answered = false;
        tokio::time::timeout(Duration::from_secs(15), async {
            while let Some(event) = events.next().await {
                let _ = app.update(Message::Module(ModuleEvent::Terminal(event)));
                let tab = app.modules.terminal.active_tab().unwrap();
                if let Some(answer) = answer
                    && !answered
                    && tab.parser.screen().contents().contains("prefix would you")
                {
                    answered = true;
                    let _ = app.update(Message::Module(ModuleEvent::Terminal(
                        TerminalEvent::Input(request, answer.to_vec()),
                    )));
                }
            }
        })
        .await
        .expect("Nest CLI terminal finishes");
        let tab = app.modules.terminal.active_tab().unwrap();
        assert_eq!(tab.status, Status::Exited);
        let output = tab.parser.screen().contents();
        if flags.contains("--dry-run") {
            assert!(output.contains("Dry run enabled"), "{output}");
            if schematic == Schematic::Controller {
                assert!(!generated.exists());
                assert_eq!(fs::read_to_string(&module).unwrap(), original);
            } else {
                assert!(answered);
                assert!(!root.join("libs/billing-tools").exists());
            }
        } else {
            assert!(generated.is_file(), "{output}");
            assert!(!selected.join("payments.controller.spec.ts").exists());
            assert!(
                fs::read_to_string(&module)
                    .unwrap()
                    .contains("PaymentsController")
            );
        }
    }

    async fn run_outputs(app: &mut App, task: Task<Message>) {
        tokio::time::timeout(Duration::from_secs(15), async {
            let mut pending = task::into_stream(task).into_iter().collect::<Vec<_>>();
            while let Some(mut stream) = pending.pop() {
                while let Some(action) = stream.next().await {
                    if let Action::Output(message) = action {
                        pending.extend(task::into_stream(app.update(message)));
                    }
                }
            }
        })
        .await
        .expect("Nest CLI action finishes");
    }
}

#[test]
fn project_contents_stay_visible_without_a_collapsible_root() {
    use iced::widget::Id;
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::Russian, "ru"),
        (Language::Spanish, "es"),
    ] {
        let mut app = app();
        app.i18n = Rc::new(I18n::new(language));
        directory(
            &mut app,
            "/project",
            vec![
                entry("/project/src", true),
                entry("/project/README.md", false),
            ],
        );
        directory(
            &mut app,
            "/project/src",
            vec![entry("/project/src/main.rs", false)],
        );
        app.expanded.remove(&PathBuf::from("/project"));
        let settings = || iced::Settings {
            default_font: crate::ui::theme::font(),
            ..Default::default()
        };
        let mut ui = iced_test::Simulator::with_size(settings(), (1080., 720.), app.view());
        assert!(ui.find(Id::new("file-tree-/project")).is_err());
        assert!(ui.find(Id::new("space-project-0-0")).is_ok());
        let space = ui.find("Work").unwrap().visible_bounds().unwrap();
        let separator = ui.find("•").unwrap().visible_bounds().unwrap();
        let project = ui.find("project").unwrap().visible_bounds().unwrap();
        let space_gap = separator.x - (space.x + space.width);
        let project_gap = project.x - (separator.x + separator.width);
        assert!(space_gap > 0. && project_gap > 0.);
        assert!((space_gap - project_gap).abs() < 0.5);
        assert!((space.center_y() - project.center_y()).abs() < 1.);
        let source = ui.find("src").unwrap().visible_bounds().unwrap();
        let readme = ui.find("README.md").unwrap().visible_bounds().unwrap();
        assert_eq!(source.x, readme.x);
        assert!(ui.find("main.rs").is_err());
        ui.click(Id::new("file-tree-/project/src")).unwrap();
        for message in ui.into_messages() {
            let _ = app.update(message);
        }
        let mut ui = iced_test::Simulator::with_size(settings(), (1080., 720.), app.view());
        let child = ui.find("main.rs").unwrap().visible_bounds().unwrap();
        assert_eq!(child.x - source.x, 20.);
        if let Some(output) = crate::infrastructure::paths::render_dir().map(PathBuf::from) {
            ui.snapshot(&iced::Theme::Dark)
                .unwrap()
                .matches_image(output.join(format!("project-contents-{suffix}")))
                .unwrap();
        }
        ui.click(Id::new("file-tree-/project/src/main.rs")).unwrap();
        for message in ui.into_messages() {
            let _ = app.update(message);
        }
        assert_eq!(
            app.preview().path,
            Some(PathBuf::from("/project/src/main.rs"))
        );
        let mut ui = iced_test::Simulator::with_size(settings(), (1080., 720.), app.view());
        ui.click(Id::new("file-tree-/project/src")).unwrap();
        for message in ui.into_messages() {
            let _ = app.update(message);
        }
        let mut ui = iced_test::Simulator::with_size(settings(), (1080., 720.), app.view());
        assert!(ui.find(Id::new("file-tree-/project/src/main.rs")).is_err());
        assert!(ui.find("README.md").is_ok());
        assert_eq!(
            app.preview().path,
            Some(PathBuf::from("/project/src/main.rs"))
        );
    }
}

#[test]
fn cached_folders_stay_visible_across_refresh_and_project_switches() {
    let mut app = app();
    directory(&mut app, "/project", vec![entry("/project/src", true)]);
    directory(
        &mut app,
        "/project/src",
        vec![entry("/project/src/main.rs", false)],
    );
    let _ = app.toggle_folder("/project/src".into());
    assert!(!app.files.loading.contains(&PathBuf::from("/project/src")));
    let epoch = app.files.epoch;
    let _ = app.load_file_tree();
    assert_eq!(app.files.epoch, epoch);
    assert_eq!(app.tree[&PathBuf::from("/project/src")][0].name, "main.rs");
    app.workspace.add_project(0, "/other".into());
    let _ = app.load_file_tree();
    assert!(app.tree.is_empty());
    let _ = app.update_files(Event::Index(
        epoch,
        project_index::Event::Directory("/project".into(), Ok(vec![])),
    ));
    assert!(app.tree.is_empty());
    app.workspace.select_project(0, 0);
    let _ = app.load_file_tree();
    assert!(app.expanded.contains(&PathBuf::from("/project/src")));
    assert_eq!(app.tree[&PathBuf::from("/project/src")][0].name, "main.rs");
}

#[test]
fn loading_appears_only_for_slow_uncached_reads_and_errors_preserve_cache() {
    let mut app = app();
    let path = PathBuf::from("/project");
    let request = app.files.pending[&path];
    assert!(app.files.loading.is_empty());
    let _ = app.update_files(Event::Slow(app.files.epoch, path.clone(), request));
    assert!(app.files.loading.contains(&path));
    let cached = project_index::Tree::from([(path.clone(), vec![entry("/project/src", true)])]);
    let _ = app.update_files(Event::Index(
        app.files.epoch,
        project_index::Event::Cached(cached),
    ));
    assert!(app.files.loading.is_empty());
    let _ = app.update_files(Event::Slow(app.files.epoch, path.clone(), request));
    assert!(app.files.loading.is_empty());
    let _ = app.update_files(Event::Index(
        app.files.epoch,
        project_index::Event::Directory(path.clone(), Err(Failure::Read)),
    ));
    assert_eq!(app.files.errors[&path], Failure::Read);
    assert_eq!(app.tree[&path][0].name, "src");
    let mut ui =
        iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
    ui.click(app.i18n.text(Key::Retry)).unwrap();
    assert!(matches!(
        ui.into_messages().collect::<Vec<_>>().as_slice(),
        [Message::Files(Event::Retry(directory))] if directory == &path
    ));
    directory(&mut app, "/project", vec![]);
    assert!(app.files.errors.is_empty());
    assert!(app.tree[&path].is_empty());
}

#[test]
fn removed_directories_drop_descendants_and_cancel_loading_indicators() {
    let mut app = app();
    directory(&mut app, "/project", vec![entry("/project/src", true)]);
    let _ = app.toggle_folder("/project/src".into());
    let pending = app.files.pending[&PathBuf::from("/project/src")];
    directory(&mut app, "/project", vec![]);
    let _ = app.update_files(Event::Slow(app.files.epoch, "/project/src".into(), pending));
    assert!(!app.expanded.contains(&PathBuf::from("/project/src")));
    assert!(app.files.loading.is_empty());
}

#[test]
fn oldest_cached_project_is_restored_before_cache_eviction() {
    let mut app = app();
    directory(
        &mut app,
        "/project",
        vec![entry("/project/remember.rs", false)],
    );
    for index in 1..=4 {
        app.workspace
            .add_project(0, format!("/project-{index}").into());
        let _ = app.load_file_tree();
    }
    assert_eq!(app.files.cache.len(), 4);
    app.workspace.select_project(0, 0);
    let _ = app.load_file_tree();
    assert_eq!(app.tree[&PathBuf::from("/project")][0].name, "remember.rs");
    assert_eq!(app.files.cache.len(), 4);
}

#[test]
fn cached_tree_has_no_loading_label_in_any_language() {
    for language in [Language::English, Language::Russian, Language::Spanish] {
        let mut app = app();
        app.i18n = Rc::new(I18n::new(language));
        directory(&mut app, "/project", vec![entry("/project/src", true)]);
        directory(
            &mut app,
            "/project/src",
            vec![entry("/project/src/main.rs", false)],
        );
        let _ = app.toggle_folder("/project/src".into());
        let mut ui = iced_test::Simulator::with_size(
            iced::Settings {
                default_font: crate::ui::theme::font(),
                ..Default::default()
            },
            (1080., 720.),
            app.view(),
        );
        assert!(ui.find("main.rs").is_ok());
        assert!(ui.find(app.i18n.text(Key::Loading)).is_err());
        if let Some(output) = crate::infrastructure::paths::render_dir().map(PathBuf::from) {
            let suffix = match language {
                Language::English => "en",
                Language::Russian => "ru",
                Language::Spanish => "es",
            };
            ui.snapshot(&iced::Theme::Dark)
                .unwrap()
                .matches_image(output.join(format!("cached-tree-{suffix}")))
                .unwrap();
        }
    }
}

#[test]
fn file_tree_centers_names_inside_each_row() {
    let mut app = app();
    directory(
        &mut app,
        "/project",
        vec![
            entry("/project/public", true),
            entry("/project/reports", true),
            entry("/project/main.rs", false),
        ],
    );
    app.files.selected_path = Some(PathBuf::from("/project/reports"));
    app.changes.status = crate::domain::changes::Worktree::new(
        std::path::Path::new("/project"),
        std::collections::BTreeMap::from([(
            PathBuf::from("/project/reports/index.rs"),
            crate::domain::changes::FileChange {
                status: crate::domain::changes::FileStatus::Modified,
                original: None,
            },
        )]),
    )
    .into();
    let mut ui = iced_test::Simulator::with_size(
        iced::Settings {
            default_font: crate::ui::theme::font(),
            ..Default::default()
        },
        (1080., 720.),
        app.view(),
    );
    for name in ["public", "reports", "main.rs"] {
        let label = ui.find(name).unwrap().visible_bounds().unwrap();
        let row = ui
            .find(iced::widget::Id::from(format!("file-tree-/project/{name}")))
            .unwrap()
            .visible_bounds()
            .unwrap();
        assert!((row.height - 24.).abs() < 0.001);
        assert!((label.center_y() - row.center_y()).abs() < 0.1);
    }
    if let Some(output) = crate::infrastructure::paths::render_dir().map(PathBuf::from) {
        ui.snapshot(&iced::Theme::Dark)
            .unwrap()
            .matches_image(output.join("tree-centered"))
            .unwrap();
    }
}

#[test]
fn file_tree_highlights_files_on_hover_with_or_without_preview_tabs() {
    use iced::{Event as UiEvent, Point, mouse};

    let mut app = app();
    directory(&mut app, "/project", vec![entry("/project/main.rs", false)]);
    let snapshot = tempfile::tempdir().unwrap();
    for preview_tab in [false, true] {
        app.workspace.preferences.preview_tab = preview_tab;
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
        let row = ui
            .find(iced::widget::Id::new("file-tree-/project/main.rs"))
            .unwrap()
            .visible_bounds()
            .unwrap();
        let idle = snapshot.path().join(format!("idle-{preview_tab}"));
        let outside_row = Point::new(row.center_x(), row.y + row.height + 2.);
        let inside_row = Point::new(row.x + row.width - 8., row.center_y());
        let mut move_to = |position| {
            ui.point_at(position);
            ui.simulate([UiEvent::Mouse(mouse::Event::CursorMoved { position })]);
            ui.snapshot(&iced::Theme::Dark)
                .unwrap()
                .matches_hash(&idle)
                .unwrap()
        };
        assert!(move_to(outside_row));
        assert!(!move_to(inside_row), "preview_tab={preview_tab}");
        assert!(move_to(outside_row));
    }
}

#[test]
fn compact_tree_keeps_full_filenames_and_folder_selection() {
    let mut app = app();
    let long_name = "a_very_long_component_filename_that_must_remain_complete.tsx";
    directory(&mut app, "/project", vec![entry("/project/src", true)]);
    directory(
        &mut app,
        "/project/src",
        vec![
            entry(&format!("/project/src/{long_name}"), false),
            entry("/project/src/next.py", false),
        ],
    );
    let _ = app.toggle_folder("/project/src".into());
    let mut ui =
        iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
    let first = ui.find(long_name).unwrap().visible_bounds().unwrap();
    let second = ui.find("next.py").unwrap().visible_bounds().unwrap();
    assert!((second.y - first.y - 24.).abs() < 0.1);
    ui.click("next.py").unwrap();
    for message in ui.into_messages() {
        let _ = app.update(message);
    }
    assert_eq!(
        app.files.selected_path,
        Some(PathBuf::from("/project/src/next.py"))
    );
    let _ = app.toggle_folder("/project/src".into());
    assert_eq!(app.files.selected_path, Some(PathBuf::from("/project/src")));
    let mut ui =
        iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
    assert!(ui.find(long_name).is_err());
}

#[test]
fn collapsing_a_folder_keeps_descendants_collapsed_when_reopened() {
    let mut app = app();
    directory(
        &mut app,
        "/project",
        vec![
            entry("/project/src", true),
            entry("/project/src-other", true),
        ],
    );
    directory(
        &mut app,
        "/project/src",
        vec![entry("/project/src/nested", true)],
    );
    directory(
        &mut app,
        "/project/src/nested",
        vec![entry("/project/src/nested/deep", true)],
    );
    for path in [
        "/project/src",
        "/project/src/nested",
        "/project/src/nested/deep",
        "/project/src-other",
    ] {
        let _ = app.toggle_folder(path.into());
    }
    let deep = PathBuf::from("/project/src/nested/deep");
    let request = app.files.pending[&deep];
    let _ = app.update_files(Event::Slow(app.files.epoch, deep.clone(), request));
    assert!(app.files.loading.contains(&deep));

    let _ = app.toggle_folder("/project/src".into());
    assert!(
        !app.expanded
            .iter()
            .any(|path| path.starts_with("/project/src"))
    );
    assert!(app.expanded.contains(&PathBuf::from("/project/src-other")));
    assert!(app.files.loading.is_empty());
    assert!(app.tree.contains_key(&PathBuf::from("/project/src/nested")));

    let _ = app.update_files(Event::Slow(app.files.epoch, deep, request));
    assert!(app.files.loading.is_empty());
    let _ = app.toggle_folder("/project/src".into());
    assert!(app.expanded.contains(&PathBuf::from("/project/src")));
    assert!(!app.expanded.contains(&PathBuf::from("/project/src/nested")));
    assert!(
        !app.expanded
            .contains(&PathBuf::from("/project/src/nested/deep"))
    );
    assert!(app.expanded.contains(&PathBuf::from("/project/src-other")));
}

#[test]
fn switching_file_menu_rows_rejects_stale_submenu_events() {
    let mut app = app();
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().to_path_buf();
    app.workspace
        .create_space("Menus".into(), vec![path.clone()]);
    let point = iced::Point::new(80., 100.);
    let _ = app.update_files(Event::OpenMenu(path.clone(), point));
    for kind in [Submenu::New, Submenu::CopyPath] {
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
        let bounds = ui.find(kind.id()).unwrap().visible_bounds().unwrap();
        let position = bounds.center();
        ui.point_at(position);
        ui.simulate([iced::Event::Mouse(iced::mouse::Event::CursorMoved {
            position,
        })]);
        for message in ui.into_messages() {
            let _ = app.update(message);
        }
        let _ = app.update_files(Event::OptionsAnchor(
            kind,
            path.clone(),
            point,
            Some(bounds),
        ));
        assert_eq!(
            app.files.menu.as_ref().unwrap().submenu,
            Some((kind, Some(bounds)))
        );
    }
    let _ = app.update_files(Event::CloseOptions(Submenu::New));
    assert!(matches!(
        app.files.menu.as_ref().unwrap().submenu,
        Some((Submenu::CopyPath, _))
    ));
    let mut ui =
        iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
    let position = ui
        .find(app.i18n.text(Key::FileReveal).as_str())
        .unwrap()
        .visible_bounds()
        .unwrap()
        .center();
    ui.point_at(position);
    ui.simulate([iced::Event::Mouse(iced::mouse::Event::CursorMoved {
        position,
    })]);
    for message in ui.into_messages() {
        let _ = app.update(message);
    }
    assert!(app.files.menu.as_ref().unwrap().submenu.is_none());
}

#[test]
fn root_and_file_menus_expose_only_applicable_commands() {
    use iced::Event as UiEvent;
    use iced::mouse;
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    let file = root.join("example.rs");
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.loaded = true;
    app.navigation = Navigation::Files;
    app.workspace.create_space("Work".into(), vec![root.into()]);
    let _ = app.load_file_tree();
    directory(
        &mut app,
        root.to_str().unwrap(),
        vec![entry(file.to_str().unwrap(), false)],
    );
    for (id, expected) in [
        (format!("file-tree-{}", file.display()), file.as_path()),
        ("project-files-browser".into(), root),
    ] {
        let settings = iced::Settings::default();
        let mut ui = iced_test::Simulator::with_size(settings, (1080., 720.), app.view());
        let bounds = ui
            .find(iced::widget::Id::from(id))
            .unwrap()
            .visible_bounds()
            .unwrap();
        ui.point_at(bounds.center());
        ui.simulate([UiEvent::Mouse(mouse::Event::ButtonPressed(
            mouse::Button::Right,
        ))]);
        let messages = ui.into_messages().collect::<Vec<_>>();
        assert!(
            matches!(messages.as_slice(), [Message::Files(Event::OpenMenu(path, _))] if path == expected),
            "{messages:?}"
        );
    }
    for language in [Language::English, Language::Russian, Language::Spanish] {
        app.i18n = Rc::new(I18n::new(language));
        let _ = app.update_files(Event::OpenMenu(root.into(), iced::Point::new(300., 200.)));
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
        assert!(ui.find(app.i18n.text(Key::FileNew).as_str()).is_ok());
        assert!(ui.find(app.i18n.text(Key::CopyPathMenu).as_str()).is_ok());
        assert!(
            ui.find(app.i18n.text(Key::FileOpenTerminal).as_str())
                .is_ok()
        );
        assert!(ui.find(app.i18n.text(Key::FileTrash).as_str()).is_err());
    }
}

#[tokio::test]
async fn typed_creation_suggests_project_types_and_adds_the_default_extension() {
    use iced::futures::StreamExt;
    use iced_test::runtime::task;
    use operations::{Command, Event as FileEvent, FileKind};

    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    let marker = root.join("pyproject.toml");
    std::fs::write(&marker, "").unwrap();
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.loaded = true;
    app.workspace.create_space("Work".into(), vec![root.into()]);
    let _ = app.load_file_tree();
    assert!(app.new_file_kinds(root).contains(&FileKind::Html));
    directory(
        &mut app,
        root.to_str().unwrap(),
        vec![entry(marker.to_str().unwrap(), false)],
    );
    assert_eq!(app.new_file_kinds(root), [FileKind::Python]);

    let _ = app.update_files(Event::OpenMenu(root.into(), iced::Point::ORIGIN));
    let _ = app.update_files(Event::Operation(FileEvent::Command(
        Command::CreateTypedFile(FileKind::Python),
    )));
    assert_eq!(app.files.operations.draft.as_ref().unwrap().name, "main.py");
    let _ = app.update_files(Event::Operation(FileEvent::Name("report".into())));
    let confirm = app.update_files(Event::Operation(FileEvent::Confirm));
    let mut actions = task::into_stream(confirm).unwrap();
    while actions.next().await.is_some() {}
    assert!(root.join("report.py").is_file());
}

#[tokio::test]
async fn tree_terminals_start_shells_in_the_chosen_directory_and_plus_uses_the_root() {
    use crate::{app::modules, modules::terminal};
    use iced::futures::StreamExt;
    use iced_test::runtime::{Action, task};

    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path();
    let folder = root.join("папка с 'кавычками'");
    let file = folder.join("data.txt");
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(&file, "").unwrap();
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.loaded = true;
    app.workspace.create_space("Work".into(), vec![root.into()]);
    app.workspace.preferences.show_git = false;
    app.workspace.preferences.show_pipelines = false;
    let _ = app.load_file_tree();
    directory(
        &mut app,
        root.to_str().unwrap(),
        vec![entry(folder.to_str().unwrap(), true)],
    );
    directory(
        &mut app,
        folder.to_str().unwrap(),
        vec![entry(file.to_str().unwrap(), false)],
    );

    for (index, selected) in [Some(&folder), Some(&file), None].into_iter().enumerate() {
        let start = match selected {
            Some(path) => {
                let _ = app.update_files(Event::OpenMenu(path.clone(), iced::Point::ORIGIN));
                app.update_files(Event::Operation(operations::Event::Command(
                    operations::Command::OpenTerminal,
                )))
            }
            None => app.update_module(modules::Event::Terminal(terminal::Event::Start)),
        };
        assert!(app.files.menu.is_none());
        assert!(app.modules.terminal.open);
        assert_eq!(app.modules.terminal.tabs.len(), index + 1);
        let mut actions = task::into_stream(start).unwrap();
        while let Some(action) = actions.next().await {
            if let Action::Output(
                message @ Message::Module(modules::Event::Terminal(terminal::Event::Started(..))),
            ) = action
            {
                let _ = app.update(message);
                break;
            }
        }
        let tab = app.modules.terminal.active_tab().unwrap();
        assert!(tab.running());
        let marker = format!("terminal-cwd-{index}");
        let input = format!("echo ready > {marker}\r");
        let _ = app.update_module(modules::Event::Terminal(terminal::Event::Input(
            tab.request,
            input.into_bytes(),
        )));
        let expected = if selected.is_some() { &folder } else { root };
        tokio::time::timeout(std::time::Duration::from_secs(10), async {
            while !expected.join(&marker).is_file() {
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("the shell should create its marker in its startup directory");
    }
}

#[test]
fn audit_directory_updates_at_index_limit() {
    if std::env::var_os("IWE_PROFILE_WORKSPACE").is_none() {
        return;
    }
    for _ in 0..3 {
        let mut app = app();
        let start = std::time::Instant::now();
        for i in 0..4095 {
            directory(&mut app, &format!("/project/dir-{i}"), Vec::new());
        }
        eprintln!("directory updates {:?}", start.elapsed());
        assert_eq!(app.tree.len(), 4095);
    }
}

#[test]
fn refreshing_one_subtree_prunes_removed_children_and_preserves_similar_siblings() {
    let mut app = app();
    for folder in [
        "/project/sub/keep",
        "/project/sub/old/deep",
        "/project/sub-old",
    ] {
        directory(&mut app, folder, Vec::new());
        app.expanded.insert(folder.into());
    }
    app.files.selected_path = Some("/project/sub/old/deep/file".into());
    directory(
        &mut app,
        "/project/sub",
        vec![entry("/project/sub/keep", true)],
    );
    assert!(
        app.tree
            .contains_key(std::path::Path::new("/project/sub-old"))
    );
    assert!(
        app.tree
            .contains_key(std::path::Path::new("/project/sub/keep"))
    );
    assert!(
        !app.tree
            .contains_key(std::path::Path::new("/project/sub/old/deep"))
    );
    assert!(
        !app.expanded
            .contains(std::path::Path::new("/project/sub/old/deep"))
    );
    assert!(app.files.selected_path.is_none());
}

#[test]
fn keyboard_compact_project_dialog_reveals_the_name_and_validation_after_a_long_path() {
    use iced::{keyboard::key::Named::*, widget::Id};
    use operations::{Command, Event as Operation};
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path().canonicalize().unwrap();
    let file = root.join("long-directory/".repeat(60)).join("file.txt");
    for language in [Language::English, Language::Russian, Language::Spanish] {
        let mut app = app();
        app.i18n = Rc::new(I18n::new(language));
        app.workspace.spaces[0].projects[0].directory = root.clone();
        let _ = app.update_files(Event::OpenMenu(file.clone(), iced::Point::ORIGIN));
        let _ = app.update_files(Event::Operation(Operation::Command(Command::CreateFile)));
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), (540., 360.), app.view());
        for key in [Tab, Tab, Tab, Enter] {
            ui.tap_key(key);
        }
        let events = ui.into_messages().collect::<Vec<_>>();
        assert!(
            matches!(
                events.as_slice(),
                [Message::Files(Event::Operation(Operation::Confirm))]
            ),
            "{events:?}"
        );
        let _ = app.update(events.into_iter().next().unwrap());
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), (540., 360.), app.view());
        ui.tap_key(Tab);
        for id in [
            operations::NAME_INPUT,
            "file-operation-cancel",
            "file-operation-confirm",
        ] {
            let bounds = ui.find(Id::new(id)).unwrap().visible_bounds().unwrap();
            assert!(
                bounds.height >= 30. && bounds.y + bounds.height <= 360.,
                "{id}: {bounds:?}"
            );
        }
        assert!(
            ui.find(app.i18n.text(Key::FileInvalidName))
                .unwrap()
                .visible_bounds()
                .is_some()
        );
        ui.tap_key(Escape);
        assert!(matches!(
            ui.into_messages().next(),
            Some(Message::DismissDialog)
        ));
    }
}

#[test]
fn keyboard_compact_project_menu_opens_and_dismisses_a_nested_command() {
    use iced::keyboard::key::Named::*;
    use operations::{Command, Event as Operation};
    let fixture = tempfile::tempdir().unwrap();
    let path = fixture.path().canonicalize().unwrap();
    let point = iced::Point::new(526., 348.);
    for language in [Language::English, Language::Russian, Language::Spanish] {
        let mut app = app();
        app.i18n = Rc::new(I18n::new(language));
        app.workspace.spaces[0].projects[0].directory = path.clone();
        let _ = app.update_files(Event::OpenMenu(path.clone(), point));
        fn view(app: &App) -> iced_test::Simulator<'_, Message, iced::Theme> {
            iced_test::Simulator::with_size(iced::Settings::default(), (540., 360.), app.view())
        }
        let mut ui = view(&app);
        ui.tap_key(Home);
        ui.tap_key(ArrowRight);
        let anchor = ui
            .find(Submenu::New.id())
            .unwrap()
            .visible_bounds()
            .unwrap();
        let events = ui.into_messages().collect::<Vec<_>>();
        assert!(
            matches!(
                events.as_slice(),
                [Message::Files(Event::Options(Submenu::New))]
            ),
            "{events:?}"
        );
        let _ = app.update(events.into_iter().next().unwrap());
        let _ = app.update_files(Event::OptionsAnchor(
            Submenu::New,
            path.clone(),
            point,
            Some(anchor),
        ));
        for close in [ArrowLeft, Escape] {
            let mut ui = view(&app);
            ui.tap_key(Home);
            ui.tap_key(close);
            let events = ui.into_messages().collect::<Vec<_>>();
            assert!(
                matches!(
                    events.as_slice(),
                    [Message::Files(Event::CloseOptions(Submenu::New))]
                ),
                "{events:?}"
            );
        }
        let mut ui = view(&app);
        ui.tap_key(Home);
        ui.tap_key(ArrowDown);
        let bounds = ui
            .find(app.i18n.text(Key::FileNewFolder))
            .unwrap()
            .visible_bounds()
            .unwrap();
        assert!(
            bounds.x >= 0.
                && bounds.y >= 0.
                && bounds.x + bounds.width <= 540.
                && bounds.y + bounds.height <= 360.,
            "{bounds:?}"
        );
        ui.tap_key(Enter);
        let events = ui.into_messages().collect::<Vec<_>>();
        assert!(
            matches!(
                events.as_slice(),
                [Message::Files(Event::Operation(Operation::Command(
                    Command::CreateFolder
                )))]
            ),
            "{events:?}"
        );
    }
}

#[test]
fn keyboard_project_header_and_retry_remain_available_without_file_rows() {
    use iced::keyboard::key::Named::*;
    let mut app = app();
    app.workspace.preferences.show_spaces_sidebar = false;
    let root = PathBuf::from("/project");
    app.files.errors.insert(root.clone(), Failure::Read);
    let mut ui =
        iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
    for key in [F6, Enter, Tab, Space] {
        ui.tap_key(key);
    }
    let events = ui.into_messages().collect::<Vec<_>>();
    assert!(
        matches!(events.as_slice(), [
        Message::Files(Event::Retry(path)),
        Message::Files(Event::BehaviorMenu(Some(_)))
    ] if path == &root),
        "{events:?}"
    );
    app.files.errors.clear();
    let mut ui =
        iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
    ui.tap_key(F6);
    ui.tap_key(Enter);
    assert!(matches!(
        ui.into_messages().next(),
        Some(Message::Files(Event::BehaviorMenu(Some(_))))
    ));
}

#[tokio::test]
async fn keyboard_project_rename_returns_to_the_source_or_the_indexed_destination() {
    use crate::{
        app::tabs::tests::WorkspaceKeyboard,
        infrastructure::file_operations::{Operation, Request},
    };
    use iced::keyboard::{Modifiers, key::Named::*};
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path().canonicalize().unwrap();
    let parent = root.join("src");
    let old = parent.join("old.txt");
    let new = parent.join("new.txt");
    let mut app = app();
    app.save_blocked = true;
    app.workspace.preferences.show_spaces_sidebar = false;
    app.workspace.spaces[0].projects[0].directory = root.clone();
    let _ = app.load_file_tree();
    app.expanded.insert(parent.clone());
    app.tree
        .insert(root, vec![entry(parent.to_str().unwrap(), true)]);
    app.tree
        .insert(parent.clone(), vec![entry(old.to_str().unwrap(), false)]);
    let mut ui = WorkspaceKeyboard::new().await;
    let key = |key| WorkspaceKeyboard::key(key, Modifiers::NONE);
    let menu = WorkspaceKeyboard::key(F10, Modifiers::SHIFT);
    let _ = ui.keys(&app, &[key(F6), key(ArrowRight)]);
    for cancel in [true, false] {
        let events = ui.keys(&app, std::slice::from_ref(&menu));
        assert!(
            matches!(events.as_slice(), [Message::Files(Event::OpenMenu(path, _))] if path == &old),
            "{events:?}"
        );
        let _ = app.update(events.into_iter().next().unwrap());
        let events = ui.keys(
            &app,
            &[
                key(Home),
                key(ArrowDown),
                key(ArrowDown),
                key(ArrowDown),
                key(ArrowDown),
                key(Enter),
            ],
        );
        assert!(
            matches!(
                events.as_slice(),
                [Message::Files(Event::Operation(
                    operations::Event::Command(operations::Command::Rename)
                ))]
            ),
            "{events:?}"
        );
        let task = app.update(events.into_iter().next().unwrap());
        ui.expect_focus(&app, task, operations::NAME_INPUT).await;
        if cancel {
            let events = ui.keys(&app, &[key(Escape)]);
            assert!(
                matches!(events.as_slice(), [Message::DismissDialog]),
                "{events:?}"
            );
            let task = app.update(Message::DismissDialog);
            ui.expect_focus(&app, task, format!("project:{}", old.display()))
                .await;
        }
    }
    let request = Request {
        operation: Operation::Move,
        source: Some(old),
        destination: Some(new.clone()),
    };
    // Supply the worker result and the subsequent directory refresh separately.
    let _ = app.update_files(Event::Operation(operations::Event::Done(request, Ok(()))));
    let mut entries = (0..80)
        .map(|index| {
            entry(
                parent
                    .join(format!("file-{index:02}.txt"))
                    .to_str()
                    .unwrap(),
                false,
            )
        })
        .collect::<Vec<_>>();
    entries.push(entry(new.to_str().unwrap(), false));
    let task = app.update_files(Event::Index(
        app.files.epoch,
        project_index::Event::Directory(parent, Ok(entries)),
    ));
    ui.expect_focus(&app, task, format!("project:{}", new.display()))
        .await;
    let menu = ui.keys(&app, &[menu]);
    assert!(
        matches!(menu.as_slice(), [Message::Files(Event::OpenMenu(path, point))]
        if path == &new && (0.0..720.0).contains(&point.y)),
        "{menu:?}"
    );
    let events = ui.keys(&app, &[key(Enter)]);
    assert!(
        matches!(events.as_slice(), [Message::OpenFile(path)] if path == &new),
        "{events:?}"
    );
}

#[test]
fn revealing_an_open_file_expands_uncached_parents_and_selects_the_file() {
    let mut app = app();
    let path = PathBuf::from("/project/src/deep/file.rs");
    let _ = app.open_file(path.clone());
    let _ = app.update_files(Event::RevealOpened);
    assert!(app.expanded.contains(&PathBuf::from("/project/src/deep")));
    assert_eq!(app.files.selected_path, Some(path.clone()));
    directory(&mut app, "/project", vec![entry("/project/src", true)]);
    directory(
        &mut app,
        "/project/src",
        vec![entry("/project/src/deep", true)],
    );
    assert!(app.files.reveal.is_some());
    directory(
        &mut app,
        "/project/src/deep",
        vec![entry("/project/src/deep/file.rs", false)],
    );
    assert!(app.files.reveal.is_none());
}

#[tokio::test]
async fn keyboard_project_locate_waits_for_the_file_without_stealing_editor_focus() {
    use crate::{app::tabs::tests::WorkspaceKeyboard, ui::code::Document};
    use iced::keyboard::{Modifiers, key::Named::*};
    let key = |key| WorkspaceKeyboard::key(key, Modifiers::NONE);
    for leave in [false, true] {
        let mut app = app();
        app.save_blocked = true;
        app.workspace.preferences.show_spaces_sidebar = false;
        let path = PathBuf::from("/project/src/main.txt");
        directory(&mut app, "/project", vec![entry("/project/src", true)]);
        let _ = app.open_file(path.clone());
        let tab = app.preview().id;
        let _ = app.finish_preview(tab, Ok(Document::plain("text".into())));
        let mut ui = WorkspaceKeyboard::new().await;
        let events = ui.keys(&app, &[key(F6), key(Tab), key(Enter)]);
        assert!(
            matches!(events.as_slice(), [Message::Files(Event::RevealOpened)]),
            "{events:?}"
        );
        let _ = app.update_files(Event::RevealOpened);
        let editor = format!("text-editor-{tab}");
        if leave {
            ui.expect_focus(
                &app,
                iced::widget::operation::focus(editor.clone()),
                editor.clone(),
            )
            .await;
        }
        let task = app.update_files(Event::Index(
            app.files.epoch,
            project_index::Event::Directory(
                "/project/src".into(),
                Ok(vec![entry("/project/src/main.txt", false)]),
            ),
        ));
        let expected = if leave {
            editor
        } else {
            format!("project:{}", path.display())
        };
        ui.expect_focus(&app, task, expected).await;
    }
}

#[test]
fn trash_confirmation_remembers_only_an_accepted_choice_and_can_be_restored() {
    use crate::domain::{confirmation::Kind, workspace::Preferences};
    use iced::widget::Id;
    use operations::{Command, Event as Operation, message};

    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path().canonicalize().unwrap();
    let file = root.join("sample.txt");
    std::fs::write(&file, "sample").unwrap();
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.loaded = true;
    app.navigation = Navigation::Files;
    app.workspace.create_space("Work".into(), vec![root]);
    app.workspace.preferences.interface_animations = false;
    let open = |app: &mut App| {
        let _ = app.update(Message::Files(Event::OpenMenu(
            file.clone(),
            iced::Point::ORIGIN,
        )));
        // Do not poll the operation task. The test must keep the fixture out of the system Trash.
        let _ = app.update(message(Operation::Command(Command::Trash)));
    };
    fn click(app: &mut App, target: Id) {
        let settings = iced::Settings {
            default_font: crate::ui::theme::font(),
            ..Default::default()
        };
        let mut ui = iced_test::Simulator::with_size(settings, (1280., 900.), app.view());
        ui.click(target).unwrap();
        for message in ui.into_messages() {
            let _ = app.update(message);
        }
    }

    let remember = Id::new("remember-confirmation");
    open(&mut app);
    click(&mut app, remember.clone());
    assert!(app.confirmation(Kind::FileTrash).checked);
    click(&mut app, Id::new("file-operation-cancel"));
    assert!(app.workspace.preferences.confirmations.is_empty());
    assert!(!app.confirmation(Kind::FileTrash).checked);

    open(&mut app);
    click(&mut app, remember);
    click(&mut app, Id::new("file-operation-confirm"));
    assert!(app.files.operations.busy);
    assert!(file.exists());
    assert_eq!(
        app.workspace
            .preferences
            .confirmations
            .skipped
            .iter()
            .copied()
            .collect::<Vec<_>>(),
        [Kind::FileTrash]
    );

    let encoded = serde_json::to_string(&app.workspace.preferences).unwrap();
    let mut reopened = App::new(Rc::clone(&app.i18n));
    reopened.loaded = true;
    reopened.navigation = Navigation::Files;
    reopened.workspace = app.workspace.clone();
    reopened.workspace.preferences = serde_json::from_str::<Preferences>(&encoded).unwrap();
    open(&mut reopened);
    assert!(reopened.files.operations.busy);
    assert!(file.exists());
    let mut ui =
        iced_test::Simulator::with_size(iced::Settings::default(), (1280., 900.), reopened.view());
    assert!(ui.find(Id::new("remember-confirmation")).is_err());

    let mut reset = App::new(Rc::clone(&app.i18n));
    reset.loaded = true;
    reset.workspace = app.workspace;
    reset.navigation = Navigation::Settings;
    click(&mut reset, Id::new("settings-restore-confirmations"));
    assert!(reset.workspace.preferences.confirmations.is_empty());
    reset.navigation = Navigation::Files;
    open(&mut reset);
    assert!(reset.files.operations.draft.is_some());
    assert!(!reset.files.operations.busy);
    for language in [Language::English, Language::Russian, Language::Spanish] {
        reset.i18n = Rc::new(I18n::new(language));
        let settings = iced::Settings {
            default_font: crate::ui::theme::font(),
            ..Default::default()
        };
        let mut ui = iced_test::Simulator::with_size(settings, (650., 425.), reset.view());
        let label = ui
            .find(reset.i18n.text(Key::RememberConfirmation))
            .unwrap()
            .visible_bounds()
            .unwrap();
        let action = ui
            .find(Id::new("file-operation-confirm"))
            .unwrap()
            .visible_bounds()
            .unwrap();
        assert!(label.y + label.height <= action.y);
    }
}

#[path = "support/fixtures.rs"]
mod fixtures;
use dcm::{
    app::{AppState, Msg, tree::TreeSel, update},
    docker::*,
    i18n::Lang,
    input::{edit::Edit, keymap::Action},
    ui::{self, hitmap::HitMap},
};
use ratatui::{Terminal, backend::TestBackend};
fn render(s: &AppState, w: u16, h: u16) -> String {
    let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
    term.draw(|f| ui::draw(f, s, &mut HitMap::default()))
        .unwrap();
    term.backend().to_string()
}
#[test]
fn snapshots() {
    for lang in [Lang::En, Lang::Ko] {
        for (w, h) in [(80, 24), (120, 30)] {
            let mut s = fixtures::state(lang);
            for (i, name) in ["project", "container"].into_iter().enumerate() {
                s.tree.select(i);
                insta::assert_snapshot!(format!("{name}_{lang:?}_{w}"), render(&s, w, h));
            }
            update(&mut s, Msg::Action(Action::Op(dcm::jobs::Op::Kill)));
            insta::assert_snapshot!(format!("confirm_{lang:?}_{w}"), render(&s, w, h));
            s.modal = None;
            update(&mut s, Msg::Action(Action::Logs));
            s.logs.width = 58;
            s.logs.height = 6;
            let session = s.logs.session;
            update(
                &mut s,
                Msg::Log(logs::LogMsg::Lines(
                    session,
                    vec![
                        logs::LogLine::parse("out 1", LogStream::Stdout),
                        logs::LogLine::parse("err 1", LogStream::Stderr),
                    ],
                )),
            );
            insta::assert_snapshot!(format!("logs_{lang:?}_{w}"), render(&s, w, h));
            s.logs.edit = Some(Edit::new("err".into()));
            insta::assert_snapshot!(format!("search_{lang:?}_{w}"), render(&s, w, h));
        }
        insta::assert_snapshot!(
            format!("small_{lang:?}"),
            render(&fixtures::state(lang), 79, 24)
        );
    }
}
#[test]
fn tree() {
    let mut s = fixtures::state(Lang::En);
    assert_eq!(s.tree.rows.len(), 4);
    update(&mut s, Msg::Action(Action::Collapse));
    assert_eq!(s.tree.rows.len(), 3);
    update(&mut s, Msg::Action(Action::Expand));
    update(&mut s, Msg::Action(Action::Expand));
    assert_eq!(s.tree.selected, Some(TreeSel::Container("web01".into())));
    s.tree.filter = Edit::new("WEB".into());
    s.tree.rebuild(&s.config, 0);
    assert_eq!(s.tree.rows.len(), 2);
    update(&mut s, Msg::Action(Action::Back));
    assert_eq!(s.tree.rows.len(), 4);
    let items = vec![s.tree.items["standalone"].clone()];
    let projects = group::group(&items, &s.tree.projects, &group::Local);
    s.tree.refresh(items, projects, &s.config);
    assert_eq!(
        s.tree.selected,
        Some(TreeSel::Project(ProjectKey::Compose("demo".into())))
    );
    assert!(s.tree.projects[0].ghost);
}
#[test]
fn controls() {
    use dcm::{
        app::{Effect, operations::Modal},
        jobs::Op,
    };
    use ratatui::crossterm::event::{Event, KeyCode, KeyEvent};
    let mut s = fixtures::state(Lang::En);
    s.ops.docker = true;
    s.ops.compose = Some("5".into());
    s.tree.projects[0].files_ok = true;
    update(&mut s, Msg::Action(Action::Op(Op::Down)));
    assert!(matches!(s.modal, Some(Modal::Confirm { cancel: true, .. })));
    let key = |code| Msg::Input(Event::Key(KeyEvent::from(code)));
    assert!(update(&mut s, key(KeyCode::Enter)).is_empty());
    s.tree.select(1);
    update(&mut s, Msg::Action(Action::Op(Op::Kill)));
    assert!(matches!(s.modal, Some(Modal::Confirm { cancel: true, .. })));
    update(&mut s, key(KeyCode::Esc));
    update(&mut s, Msg::Action(Action::Op(Op::Stop)));
    assert!(matches!(
        s.modal,
        Some(Modal::Confirm { cancel: false, .. })
    ));
    assert!(matches!(
        update(&mut s, key(KeyCode::Enter)).as_slice(),
        [Effect::Job(..)]
    ));
    s.tree.select(0);
    assert!(s.request(Op::Restart).is_err());
    s.ops.jobs.clear();
    update(&mut s, Msg::Action(Action::Op(Op::Pull)));
    update(&mut s, key(KeyCode::Char('y')));
    s.tree.select(1);
    assert!(s.request(Op::Stop).is_err());
    update(&mut s, Msg::Action(Action::Quit));
    assert!(matches!(
        s.modal,
        Some(Modal::Confirm { request: None, .. })
    ));
}

#[test]
fn log_sessions() {
    let mut s = fixtures::state(Lang::En);
    s.tree.select(1);
    update(&mut s, Msg::Action(Action::Logs));
    let stale = s.logs.session;
    update(&mut s, Msg::Action(Action::Focus));
    update(&mut s, Msg::Action(Action::Last));
    assert!(s.logs.session > stale);
    update(
        &mut s,
        Msg::Log(logs::LogMsg::Lines(
            stale,
            vec![logs::LogLine::parse("old", LogStream::Stdout)],
        )),
    );
    assert!(s.logs.buf.lines.is_empty());
}
#[test]
fn settings_layouts() {
    for lang in [Lang::En, Lang::Ko] {
        for (w, h) in [(80, 24), (100, 30), (120, 30), (140, 40)] {
            let mut s = fixtures::state(lang);
            if w == 100 || w == 140 {
                insta::assert_snapshot!(format!("wide_{lang:?}_{w}"), render(&s, w, h))
            }
            update(&mut s, Msg::Action(Action::Settings));
            insta::assert_snapshot!(format!("settings_{lang:?}_{w}"), render(&s, w, h));
            s.no_color = true;
            let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
            term.draw(|f| ui::draw(f, &s, &mut HitMap::default()))
                .unwrap();
            assert!(
                term.backend()
                    .buffer()
                    .content
                    .iter()
                    .all(|c| c.fg == ratatui::style::Color::Reset
                        && c.bg == ratatui::style::Color::Reset)
            );
        }
    }
}

#[test]
fn scrolled_mouse_selection() {
    use dcm::input::mouse::Gesture;
    use ratatui::layout::Position;
    let mut s = fixtures::state(Lang::Ko);
    let base = s.tree.items["standalone"].clone();
    let items = (0..22)
        .map(|i| ContainerInfo {
            id: format!("{i:02}"),
            name: format!("한글-{i:02}"),
            ..base.clone()
        })
        .collect::<Vec<_>>();
    let projects = group::group(&items, &[], &group::Local);
    s.tree.refresh(items, projects, &s.config);
    s.tree.select(22);
    let mut hits = HitMap::default();
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    terminal.draw(|f| ui::draw(f, &s, &mut hits)).unwrap();
    let hit = hits.hit(Position::new(7, 3)).unwrap();
    let wanted = s.tree.rows[s.tree.offset].clone();
    s.tree.rows.swap(0, s.tree.offset);
    update(&mut s, Msg::Mouse(Gesture::Click(hit, false)));
    assert_eq!(s.tree.selected, Some(wanted));
}

#[test]
fn phase_two_controls() {
    use dcm::{
        app::{Effect, operations::Modal},
        docker::resources::*,
        jobs::Op,
    };
    use ratatui::crossterm::event::{Event, KeyCode::*, KeyEvent};
    let key = |code| Msg::Input(Event::Key(KeyEvent::from(code)));
    for lang in [Lang::En, Lang::Ko] {
        let mut s = fixtures::state(lang);
        s.ops.docker = true;
        s.ops.compose = Some("5".into());
        s.tree.projects[0].files_ok = true;
        s.tree.projects[0].config_files = vec!["/demo/compose.yml".into()];
        assert!(matches!(
            update(&mut s, key(F(3))).as_slice(),
            [Effect::Editor(_)]
        ));
        let req = s.request(Op::Up).unwrap();
        update(
            &mut s,
            Msg::Edited(
                req.clone(),
                Ok(dcm::stacks::EditOutcome {
                    editor_ok: false,
                    before: None,
                    after: None,
                    check: Ok(()),
                }),
            ),
        );
        assert!(s.modal.is_none());
        update(
            &mut s,
            Msg::Edited(
                req,
                Ok(dcm::stacks::EditOutcome {
                    editor_ok: true,
                    before: Some("a\n".into()),
                    after: Some("b\n".into()),
                    check: Ok(()),
                }),
            ),
        );
        assert!(matches!(s.modal, Some(Modal::Deploy { .. })));
        update(&mut s, key(Esc));
        assert!(matches!(
            update(&mut s, key(F(5))).as_slice(),
            [Effect::Resource(Kind::Images, Task::List)]
        ));
        let row = Row {
            name: "web:1".into(),
            id: "fake-id".into(),
            ..Default::default()
        };
        update(&mut s, Msg::Resources(Ok(ResultData::Rows(vec![row]))));
        assert!(render(&s, 80, 24).contains("web:1"));
        assert!(update(&mut s, key(Char('P'))).is_empty());
        assert!(update(&mut s, key(Esc)).is_empty());
        assert!(update(&mut s, key(Char('d'))).is_empty());
        assert!(
            matches!(update(&mut s,key(Char('y'))).as_slice(),[Effect::Resource(Kind::Images,Task::Delete(id))] if id=="fake-id")
        );
        update(&mut s, Msg::Resources(Ok(ResultData::Rows(vec![]))));
        update(&mut s, key(Esc));
        update(&mut s, Msg::Action(Action::Logs));
        assert_eq!(s.logs.sources.len(), 1);
        update(&mut s, key(F(9)));
        for ch in "10 20".chars() {
            update(&mut s, key(Char(ch)));
        }
        assert!(
            matches!(update(&mut s,key(Enter)).as_slice(),[Effect::Log(Some(open))] if open.since==Some(10)&&open.until==Some(20)&&open.tail.is_none())
        );
        s.tree.select(1);
        let req = s.request(Op::Recreate).unwrap();
        assert_eq!(req.service.as_deref(), Some("web"));
        assert_eq!(req.name, "demo");
        assert!(s.request(Op::Build).is_err());
        update(&mut s, key(F(10)));
        for ch in "ls /tmp".chars() {
            update(&mut s, key(Char(ch)));
        }
        assert!(
            update(&mut s, key(Enter)).iter().any(
                |fx| matches!(fx,Effect::Shell(id,_,args) if id=="web01"&&args==&["ls","/tmp"])
            )
        );
    }
}

#[test]
fn remote_menu_without_function_keys() {
    use dcm::{
        app::{Effect, operations::Modal, tools::MENU},
        docker::resources::*,
        input::mouse::Gesture,
        ui::hitmap::HitTarget,
    };
    use ratatui::{
        crossterm::event::{Event, KeyCode::*, KeyEvent},
        layout::Position,
    };
    let press = |code| Msg::Input(Event::Key(KeyEvent::from(code)));
    let key = |c| press(Char(c));
    let mut numbers = MENU.map(|(_, n, _)| n);
    numbers.sort();
    assert_eq!(numbers, [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15]);
    for (letter, _, _) in MENU {
        assert_eq!(MENU.iter().filter(|(c, _, _)| *c == letter).count(), 1);
    }
    for lang in [Lang::En, Lang::Ko] {
        let mut s = fixtures::state(lang);
        let mut term = Terminal::new(TestBackend::new(80, 24)).unwrap();
        let mut hits = HitMap::default();
        term.draw(|f| ui::draw(f, &s, &mut hits)).unwrap();
        let menu = (0..80)
            .find_map(|x| {
                hits.hit(Position::new(x, 23))
                    .filter(|t| *t == HitTarget::Footer(Action::Menu))
            })
            .unwrap();
        update(&mut s, Msg::Mouse(Gesture::Click(menu, false)));
        assert_eq!(s.tools.launcher, Some(0));
        insta::assert_snapshot!(format!("menu_{lang:?}"), render(&s, 80, 24));
        term.draw(|f| ui::draw(f, &s, &mut hits)).unwrap();
        let item = hits.hit(Position::new(30, 3)).unwrap();
        assert_eq!(item, HitTarget::MenuItem(0));
        assert!(matches!(
            update(&mut s, Msg::Mouse(Gesture::Click(item, false))).as_slice(),
            [Effect::Resource(Kind::Images, Task::List)]
        ));
        for (c, kind) in [
            ('2', Kind::Volumes),
            ('3', Kind::Networks),
            ('1', Kind::Images),
        ] {
            update(&mut s, Msg::Resources(Ok(ResultData::Rows(vec![]))));
            assert!(
                matches!(update(&mut s,key(c)).as_slice(),[Effect::Resource(k,Task::List)] if *k==kind)
            );
        }
        update(&mut s, Msg::Resources(Ok(ResultData::Rows(vec![]))));
        update(&mut s, key('m'));
        update(&mut s, key('j'));
        assert!(matches!(
            update(&mut s, press(Enter)).as_slice(),
            [Effect::Resource(Kind::Volumes, Task::List)]
        ));
        update(&mut s, Msg::Resources(Ok(ResultData::Rows(vec![]))));
        update(&mut s, key('q'));
        assert!(!s.tools.open());
        for (c, kind) in [
            ('i', Kind::Images),
            ('v', Kind::Volumes),
            ('n', Kind::Networks),
        ] {
            update(&mut s, key('m'));
            assert!(
                matches!(update(&mut s,key(c)).as_slice(),[Effect::Resource(k,Task::List)] if *k==kind)
            );
            update(&mut s, Msg::Resources(Ok(ResultData::Rows(vec![]))));
        }
        update(&mut s, key('m'));
        update(&mut s, key('s'));
        assert!(matches!(s.modal, Some(Modal::Settings(_))));
        update(&mut s, key('q'));
        update(&mut s, key('m'));
        update(&mut s, key('h'));
        assert!(matches!(s.modal, Some(Modal::Help(_))));
        update(&mut s, key('q'));
        update(&mut s, key('a'));
        assert!(s.detail.focus);
        update(&mut s, key('a'));
        assert!(!s.detail.focus);
        update(&mut s, key('m'));
        update(&mut s, key('x'));
        for c in "main123".chars() {
            update(&mut s, key(c));
        }
        assert_eq!(s.tools.field.as_ref().unwrap().1.text, "main123");
        update(&mut s, press(Esc));
        update(&mut s, key('/'));
        update(&mut s, key('m'));
        assert_eq!(s.tree.filter.text, "m");
        assert!(!s.tools.open());
    }
}

#[test]
fn volume_creation_and_registry_login_require_confirmation() {
    use dcm::{app::Effect, docker::resources::*};
    use ratatui::crossterm::event::{Event, KeyCode::*, KeyEvent};
    let key = |code| Msg::Input(Event::Key(KeyEvent::from(code)));
    let mut s = fixtures::state(Lang::Ko);
    update(&mut s, key(F(6)));
    update(
        &mut s,
        Msg::Resources(Ok(ResultData::Rows(vec![Row {
            name: "used".into(),
            ..Default::default()
        }]))),
    );
    assert!(render(&s, 80, 24).contains("볼륨 생성"));
    for value in ["bad/dir", "used", "db-store"] {
        update(&mut s, key(Char('n')));
        for c in value.chars() {
            update(&mut s, key(Char(c)));
        }
        assert!(update(&mut s, key(Enter)).is_empty());
        assert_eq!(s.tools.pending.is_some(), value == "db-store");
    }
    assert!(
        matches!(update(&mut s,key(Char('y'))).as_slice(),[Effect::Resource(Kind::Volumes,Task::Volume(name))] if name=="db-store")
    );
    assert!(matches!(
        update(&mut s, Msg::Resources(Ok(ResultData::Done))).as_slice(),
        [Effect::Resource(Kind::Volumes, Task::List)]
    ));
    update(&mut s, Msg::Resources(Ok(ResultData::Rows(vec![]))));
    update(&mut s, key(F(5)));
    update(
        &mut s,
        Msg::Resources(Ok(ResultData::Rows(vec![Row {
            name: "test.example/app:1".into(),
            ..Default::default()
        }]))),
    );
    assert!(matches!(
        update(&mut s, key(Char('u'))).as_slice(),
        [Effect::Resource(Kind::Images, Task::Check(_))]
    ));
    assert!(
        update(
            &mut s,
            Msg::Resources(Ok(ResultData::RegistryDenied("test.example".into())))
        )
        .is_empty()
    );
    assert!(render(&s, 80, 24).contains("test.example"));
    assert!(update(&mut s, key(Char('l'))).is_empty());
    assert!(update(&mut s, key(Esc)).is_empty());
    assert!(update(&mut s, key(Char('l'))).is_empty());
    assert!(
        matches!(update(&mut s,key(Char('y'))).as_slice(),[Effect::Login(host)] if host=="test.example")
    );
    update(&mut s, Msg::LoginEnded(true));
    assert!(s.tools.login.is_none());
}

#[test]
fn edit_deploy_and_error_modals() {
    use dcm::{
        jobs::{Op, Request},
        stacks::EditOutcome,
    };
    let req = Request {
        target: TreeSel::Project(ProjectKey::Compose("demo".into())),
        name: "demo".into(),
        op: Op::Up,
        service: None,
        project: Some(ProjectKey::Compose("demo".into())),
        ids: vec![],
        dir: Some("/demo".into()),
        files: vec!["/demo/compose.yml".into()],
    };
    for lang in [Lang::En, Lang::Ko] {
        let mut s = fixtures::state(lang);
        update(
            &mut s,
            Msg::Edited(
                req.clone(),
                Ok(EditOutcome {
                    editor_ok: true,
                    before: Some("services:\n  web:\n    image: alpine:3.19\n    environment:\n      - API_TOKEN=old\n".into()),
                    after: Some("services:\n  web:\n    image: alpine:3.20\n    environment:\n      - API_TOKEN=new\n".into()),
                    check: Ok(()),
                }),
            ),
        );
        insta::assert_snapshot!(format!("deploy_{lang:?}_80"), render(&s, 80, 24));

        update(
            &mut s,
            Msg::Edited(
                req.clone(),
                Ok(EditOutcome {
                    editor_ok: true,
                    before: None,
                    after: None,
                    check: Err("services.web must be a mapping".into()),
                }),
            ),
        );
        insta::assert_snapshot!(format!("edit_error_{lang:?}_80"), render(&s, 80, 24));
    }
}

#[test]
fn roots_modal() {
    use dcm::app::operations::Modal;
    for lang in [Lang::En, Lang::Ko] {
        let mut s = fixtures::state(lang);
        s.config.general.stack_roots = vec!["/srv/stacks".into(), "/opt/compose".into()];
        s.modal = Some(Modal::Roots {
            index: 0,
            add: None,
            confirm_remove: false,
        });
        insta::assert_snapshot!(format!("roots_{lang:?}_80"), render(&s, 80, 24));
    }
}

#[test]
fn history_modal_alerts_filter() {
    use chrono::{Local, TimeZone};
    use dcm::{
        app::operations::Modal,
        history::{Entry, Filter, Kind},
        i18n::Key,
    };
    let ts = Local
        .with_ymd_and_hms(2026, 12, 15, 10, 0, 0)
        .unwrap()
        .timestamp();
    for lang in [Lang::En, Lang::Ko] {
        let mut s = fixtures::state(lang);
        s.ops.history.push_back(Entry::V2 {
            ts,
            kind: Kind::Alert,
            key: Key::AlertOom,
            args: vec![("name".into(), "demo-web".into())],
        });
        s.ops.history.push_back(Entry::V2 {
            ts,
            kind: Kind::Job,
            key: Key::HistJobDone,
            args: vec![
                ("op_key".into(), Key::ActRestart.name().into()),
                ("name".into(), "demo-web".into()),
                ("dur".into(), "1.2s".into()),
            ],
        });
        s.modal = Some(Modal::History {
            offset: 0,
            filter: Filter::Alerts,
        });
        insta::assert_snapshot!(format!("history_alerts_{lang:?}_80"), render(&s, 80, 24));
    }
}

#[test]
fn list_image_col_loop_badge_and_stats_rate() {
    use chrono::{Local, TimeZone};
    use dcm::{app::detail::Tab, docker::stats};
    let now = Local.with_ymd_and_hms(2026, 12, 15, 10, 0, 0).unwrap();
    for lang in [Lang::En, Lang::Ko] {
        let mut s = fixtures::state(lang);
        s.tree.items.get_mut("web01").unwrap().image = "ghcr.io/org/demo-web:1.2.3".into();
        for i in 0..3 {
            s.ops.alert(
                DockerEvent::ContainerDied {
                    id: "web01".into(),
                    name: "demo-web".into(),
                    exit_code: Some(1),
                },
                Some("demo".into()),
                now + chrono::Duration::seconds(i * 10),
                &s.config.alerts,
            );
        }
        s.tree.select(1);
        s.detail.tab = Tab::Stats;
        s.tree.stats.insert(
            "web01".into(),
            stats::StatsHistory {
                latest: stats::StatsSample {
                    cpu_pct: 12.5,
                    mem_used: 128 << 20,
                    mem_limit: 1024 << 20,
                    mem_pct: 12.5,
                    net_rx: 2 << 20,
                    net_tx: 1 << 20,
                    blk_read: 4 << 20,
                    blk_write: 512 << 10,
                    pids: Some(16),
                },
                rate: Some(stats::IoRate {
                    net_rx: 2048.0,
                    net_tx: 1024.0,
                    blk_read: 4096.0,
                    blk_write: 512.0,
                }),
                cpu: vec![10.0, 12.5].into(),
                mem: vec![128 << 20; 2].into(),
            },
        );
        insta::assert_snapshot!(format!("wide160_stats_{lang:?}"), render(&s, 160, 40));
    }
}

#[test]
fn update_and_versions_modals() {
    use dcm::{
        app::{Effect, operations::Modal},
        update::ReleaseInfo,
    };
    use ratatui::crossterm::event::{Event, KeyCode, KeyEvent};
    let press = |code| Msg::Input(Event::Key(KeyEvent::from(code)));

    for lang in [Lang::En, Lang::Ko] {
        let mut s = fixtures::state(lang);
        update(&mut s, Msg::UpdateAvailable("v0.4.0".into()));
        assert!(matches!(
            &s.modal,
            Some(Modal::UpdatePrompt {
                tag,
                is_switch: false,
                cancel: false,
                installing: false
            }) if tag == "v0.4.0"
        ));
        insta::assert_snapshot!(format!("update_prompt_{lang:?}_80"), render(&s, 80, 24));

        // Confirming triggers InstallRelease
        let fx = update(&mut s, press(KeyCode::Enter));
        assert!(matches!(fx.as_slice(), [Effect::InstallRelease(t)] if t == "v0.4.0"));

        // Opening version switcher via m -> V
        s.modal = None;
        assert!(matches!(
            update(&mut s, Msg::Action(Action::Versions)).as_slice(),
            [Effect::FetchReleases]
        ));
        update(
            &mut s,
            Msg::Releases(Ok(vec![
                ReleaseInfo {
                    tag_name: "v0.3.1".into(),
                    name: "v0.3.1".into(),
                    prerelease: false,
                    draft: false,
                    published_at: "2026-12-20T00:00:00Z".into(),
                },
                ReleaseInfo {
                    tag_name: format!("v{}", dcm::update::CURRENT_VERSION),
                    name: "current".into(),
                    prerelease: false,
                    draft: false,
                    published_at: "2026-12-15T00:00:00Z".into(),
                },
                ReleaseInfo {
                    tag_name: "v0.2.0".into(),
                    name: "v0.2.0".into(),
                    prerelease: false,
                    draft: false,
                    published_at: "2026-12-15T00:00:00Z".into(),
                },
            ])),
        );
        insta::assert_snapshot!(format!("versions_{lang:?}_80"), render(&s, 80, 24));

        // Move down to v0.2.0 and press Enter -> opens switch prompt
        update(&mut s, press(KeyCode::Char('j')));
        update(&mut s, press(KeyCode::Enter));
        assert!(matches!(
            &s.modal,
            Some(Modal::UpdatePrompt {
                tag,
                is_switch: true,
                ..
            }) if tag == "v0.2.0"
        ));
    }
}

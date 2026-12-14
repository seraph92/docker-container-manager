use dcm::{app::AppState, docker::*, i18n::Lang};
pub fn state(lang: Lang) -> AppState {
    let mut s = AppState::default();
    s.config.general.language = lang;
    s.engine = EngineInfo {
        version: "29.10.2".into(),
        api_version: "1.57".into(),
        ncpu: 8,
        mem_total: 8 << 30,
    };
    let compose = ComposeMeta {
        project: "demo".into(),
        service: "web".into(),
        working_dir: Some("/demo".into()),
        config_files: vec![],
        container_number: Some(1),
        oneoff: false,
    };
    let web = ContainerInfo {
        id: "web01".into(),
        name: "demo-web".into(),
        image: "test".into(),
        status_text: "Up 1 hour".into(),
        health: Health::Healthy,
        created: 1,
        ports: vec![],
        state: ContainerState::Running,
        compose: Some(compose),
        tty: None,
    };
    let other = ContainerInfo {
        id: "standalone".into(),
        name: "worker".into(),
        state: ContainerState::Exited,
        status_text: "Exited (1)".into(),
        compose: None,
        health: Health::None,
        ..web.clone()
    };
    let items = vec![web, other];
    let projects = group::group(&items, &[], &group::Local);
    s.tree.height = 6;
    s.tree.refresh(items, projects, &s.config);
    s
}

pub mod detail;
mod effects;
mod mouse;
pub mod tools;
use crate::input::mouse::{Gesture, Mouse};
pub mod logbuf;
pub mod operations;
use crate::jobs::{JobMsg, Request};
use chrono::{DateTime, Local};
use operations::{Modal, Operations};
pub mod settings;
pub mod tree;
use crate::{
    config::{Config, Warning},
    docker::{client::BollardDocker, inventory, *},
    i18n::{Key, tr, trf},
    input::{
        InputHandle,
        keymap::{self, Action},
    },
    terminal::TerminalGuard,
    ui::{self, hitmap::HitMap},
};
use detail::Tab;
use ratatui::{
    Terminal,
    backend::CrosstermBackend,
    crossterm::event::{Event, KeyCode, KeyEventKind, KeyModifiers},
};
use stats::StatsCmd;
use std::{io, path::PathBuf, time::Duration};
use tokio::{sync::mpsc, time};
use tree::TreeState;

pub enum Msg {
    Input(Event),
    Action(Action),
    Mouse(Gesture),
    Quit,
    Resources(Response<resources::ResultData>),
    Created(io::Result<Request>),
    Edited(Request, io::Result<crate::stacks::EditOutcome>),
    Unregistered(io::Result<()>),
    RootChecked(String, Result<PathBuf, Key>),
    LoginEnded(bool),
    ShellEnded(String, io::Result<i32>),
    Tick,
    Inventory(Vec<ContainerInfo>, Vec<ProjectInfo>),
    Docker(DockerEvent),
    Connection(Option<u64>),
    Toast(String),
    Stats(stats::Snapshot),
    Log(logs::LogMsg),
    Detail(crate::docker::detail::Data),
    Job(JobMsg),
    Cli(bool, Option<String>),
    Frame,
    WorkerFailed(&'static str),
    HookFailed(String),
    UpdateAvailable(String),
    Releases(Result<Vec<crate::update::ReleaseInfo>, String>),
    UpdateInstalled(Result<PathBuf, String>),
    ComposeInstalled(Result<String, String>),
}
pub enum Effect {
    Exit,
    Restart(PathBuf),
    FetchReleases,
    InstallRelease(String),
    InstallCompose,
    Hook(operations::Alert),
    Resource(resources::Kind, resources::Task),
    Login(String),
    Editor(Request),
    Unregister(ProjectInfo, bool),
    Create(PathBuf, String, bool),
    Shell(String, String, Vec<String>),
    Save,
    Capture(bool),
    Resync(u64),
    Stats(StatsCmd),
    Log(Option<logs::Open>),
    Fetch(crate::docker::detail::Fetch),
    Export(logs::Export),
    CheckPath(String),
    CheckRoot(String),
    Roots(Vec<PathBuf>),
    Job(u64, Request),
    Cancel(u64),
    Refresh,
}
#[derive(Default)]
pub struct AppState {
    pub tools: tools::Panel,
    pub config: Config,
    pub settings: settings::Settings,
    pub no_color: bool,
    pub ops: Operations,
    pub now: DateTime<Local>,
    pub last_input: Option<DateTime<Local>>,
    pub hook_warned_at: Option<DateTime<Local>>,
    pub modal: Option<Modal>,
    pub dirty: bool,
    pub mouse_changed: bool,
    pub small: bool,
    pub engine: EngineInfo,
    pub retry: Option<u64>,
    pub toast: Option<(String, u8)>,
    pub tree: TreeState,
    pub logs: logbuf::Logs,
    pub detail: detail::Detail,
}
impl AppState {
    pub fn notify(&mut self, text: String, seconds: u8) {
        self.toast = Some((text, seconds));
        self.dirty = true
    }
    fn action(&mut self, action: Action) -> Vec<Effect> {
        match action {
            Action::Menu => {
                self.tree.editing = false;
                self.logs.edit = None;
                self.tools.launcher = Some(0);
            }
            Action::Settings => self.modal = Some(Modal::Settings(0)),
            Action::Help => self.modal = Some(Modal::Help(0)),
            Action::ToggleMouse => {
                self.mouse_changed = true;
                let enabled = !self.config.general.mouse;
                self.config.general.mouse = enabled;
                self.notify(
                    tr(
                        self.config.general.language,
                        if enabled {
                            Key::ToastMouseOn
                        } else {
                            Key::ToastMouseOff
                        },
                    )
                    .into(),
                    3,
                );
                return vec![Effect::Capture(enabled), Effect::Save];
            }
            Action::Log(a) => return self.log_action(a),
            Action::Tab(i) => {
                if let Some(&tab) = self.tabs().get(i) {
                    self.switch(tab)
                }
            }
            Action::Cycle(n) => self.cycle_tab(n),
            Action::Zoom => {
                self.detail.zoom = !self.detail.zoom;
                self.detail.focus = true
            }
            Action::Focus => {
                self.detail.zoom = false;
                self.detail.focus = !self.detail.focus
            }
            Action::Back if self.detail.zoom => self.detail.zoom = false,
            Action::Back if self.detail.focus => self.detail.focus = false,
            Action::First if self.detail.focus => self.detail.scroll = 0,
            Action::Last if self.detail.focus => self.detail.scroll = crate::ui::max_scroll(self),
            Action::Move(n) if self.detail.focus => {
                self.detail.scroll = self
                    .detail
                    .scroll
                    .saturating_add_signed(n)
                    .min(crate::ui::max_scroll(self))
            }
            Action::Filter | Action::Sort | Action::Toggle | Action::Collapse | Action::Expand
                if self.detail.focus => {}

            Action::Quit if self.ops.running().next().is_some() => {
                self.modal = Some(Modal::Confirm {
                    request: None,
                    cancel: false,
                })
            }
            Action::Quit => return vec![Effect::Exit],
            Action::History => {
                self.ops.unseen = 0;
                self.modal = Some(Modal::History {
                    offset: 0,
                    filter: crate::history::Filter::All,
                })
            }
            Action::Jobs => {
                for job in &mut self.ops.jobs {
                    job.unread = false
                }
                self.modal = Some(Modal::Jobs {
                    index: 0,
                    offset: 0,
                })
            }
            Action::Op(op) => return self.propose(op),
            Action::ServiceUp => return self.propose_service(crate::jobs::Op::Up),
            Action::ServicePull => return self.propose_service(crate::jobs::Op::Pull),
            Action::Versions => {
                self.modal = Some(Modal::Versions {
                    loading: true,
                    releases: vec![],
                    index: 0,
                    error: None,
                });
                return vec![Effect::FetchReleases];
            }
            Action::Reveal if self.detail.focus && self.detail.tab == Tab::Info => {
                self.detail.reveal = !self.detail.reveal
            }
            Action::Shell => {
                let key = if self.retry.is_some() {
                    Key::ToastDisconnected
                } else if !self.ops.docker {
                    Key::ToastDockerCliMissing
                } else if let Some(tree::TreeSel::Container(id)) = &self.tree.selected {
                    let item = &self.tree.items[id];
                    if item.state == ContainerState::Running {
                        return vec![Effect::Shell(id.clone(), item.name.clone(), vec![])];
                    }
                    Key::ToastNotRunning
                } else {
                    Key::ToastSelectContainer
                };
                self.notify(tr(self.config.general.language, key).into(), 4)
            }
            Action::Yaml => self.switch(Tab::Yaml),
            Action::Logs => self.switch(Tab::Logs),
            Action::Sort => {
                let (sort, key) = match self.config.ui.sort.as_str() {
                    "name" => ("status", Key::SortStatus),
                    "status" => ("cpu", Key::SortCpu),
                    "cpu" => ("mem", Key::SortMem),
                    _ => ("name", Key::SortName),
                };
                self.config.ui.sort = sort.into();
                self.tree.rebuild(&self.config, self.tree.index());
                self.tree.sorted_at = Some(self.now);
                let lang = self.config.general.language;
                self.notify(trf(lang, Key::ListSort, &[("key", tr(lang, key))]), 3);
                return vec![Effect::Save];
            }
            _ => self.tree.act(action, &self.config),
        }
        vec![]
    }
}
pub fn update(s: &mut AppState, msg: Msg) -> Vec<Effect> {
    let previous = s.tree.selected.clone();
    let tab = s.detail.tab;
    let tick = matches!(msg, Msg::Tick);
    let inventory = matches!(msg, Msg::Inventory(..));
    let mut effects = dispatch_msg(s, msg);
    if previous != s.tree.selected {
        s.detail.scroll = 0;
        if !s.tabs().contains(&s.detail.tab) {
            s.detail.tab = Tab::Info
        }
    }
    s.sync_log(inventory, &mut effects);
    if let Some(fetch) = s.sync_detail(
        previous != s.tree.selected || tab != s.detail.tab,
        inventory,
        tick,
    ) {
        effects.push(Effect::Fetch(fetch))
    }
    effects
}
fn dispatch_msg(s: &mut AppState, msg: Msg) -> Vec<Effect> {
    match msg {
        Msg::LoginEnded(ok) => {
            if ok {
                s.tools.login = None;
            }
            s.tools.status = tr(
                s.config.general.language,
                if ok { Key::LoginOk } else { Key::LoginFail },
            )
            .into();
        }
        Msg::Edited(req, outcome) => {
            let l = s.config.general.language;
            match outcome {
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    let msg = if s.config.general.editor == "auto" {
                        tr(l, Key::EditorNotFound).into()
                    } else {
                        trf(l, Key::EditorMissing, &[("cmd", &s.config.general.editor)])
                    };
                    s.notify(msg, 6)
                }
                Err(e) => s.notify(e.to_string(), 6),
                Ok(out) if !out.editor_ok => s.notify(tr(l, Key::EditFailed).into(), 6),
                Ok(out) => match out.check {
                    Err(text) => {
                        s.modal = Some(Modal::EditError {
                            req,
                            text,
                            scroll: 0,
                        })
                    }
                    Ok(()) => {
                        let file = req
                            .files
                            .first()
                            .and_then(|p| p.file_name())
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_else(|| "compose.yml".into());
                        let no_changes = out.before.is_some() && out.before == out.after;
                        let diff = match (out.before.as_deref(), out.after.as_deref()) {
                            (Some(a), Some(b)) if a != b => crate::diff::lines(a, b),
                            (Some(_), Some(_)) => Some(vec![]),
                            _ => None,
                        };
                        s.modal = Some(Modal::Deploy {
                            req,
                            file,
                            diff,
                            no_changes,
                            reveal: false,
                            scroll: 0,
                        });
                    }
                },
            }
        }
        Msg::Unregistered(result) => {
            match result {
                Ok(()) => {
                    let text = tr(s.config.general.language, Key::ResourceDone).into();
                    s.ops.history(
                        s.now,
                        crate::history::Kind::Resource,
                        Key::ResourceDone,
                        vec![],
                    );
                    s.notify(text, 5);
                }
                Err(e) => {
                    let err = e.to_string();
                    s.ops.history(
                        s.now,
                        crate::history::Kind::Resource,
                        Key::HistError,
                        vec![("err".into(), err.clone())],
                    );
                    s.notify(err, 5);
                }
            }
            return vec![Effect::Refresh];
        }
        Msg::RootChecked(raw, result) => {
            let l = s.config.general.language;
            match result {
                Ok(path) => {
                    if s.config.general.stack_roots.contains(&path) {
                        s.notify(
                            trf(
                                l,
                                Key::RootDuplicate,
                                &[("path", &path.display().to_string())],
                            ),
                            5,
                        );
                    } else {
                        s.config.general.stack_roots.push(path);
                        let roots = s.config.general.stack_roots.clone();
                        if let Some(Modal::Roots { index, add, .. }) = &mut s.modal {
                            *add = None;
                            *index = roots.len().saturating_sub(1);
                        }
                        s.dirty = true;
                        return vec![Effect::Save, Effect::Roots(roots)];
                    }
                }
                Err(key) => {
                    s.notify(trf(l, key, &[("path", &raw)]), 5);
                }
            }
        }
        Msg::Resources(result) => return s.resource_result(result),
        Msg::Created(result) => match result {
            Ok(req) => return vec![Effect::Editor(req)],
            Err(e) => s.notify(e.to_string(), 5),
        },
        Msg::Detail(data) => {
            use crate::docker::detail::Data;
            if matches!(
                &data,
                Data::Inspect(_, Err(DockerError::Gone(_)))
                    | Data::Top(_, Err(DockerError::Gone(_)))
            ) {
                s.notify(
                    tr(s.config.general.language, Key::ToastContainerGone).into(),
                    4,
                );
                return vec![Effect::Refresh];
            }
            s.receive_detail(data)
        }
        Msg::Log(msg) => s.receive_logs(msg),
        Msg::Tick => {
            s.ops
                .expire_loops(s.now, s.config.alerts.restart_loop_window_secs);
            if !s.logs.active && s.logs.retain > 0 {
                s.logs.retain -= 1;
                if s.logs.retain == 0 {
                    s.logs = logbuf::Logs {
                        session: s.logs.session,
                        ..Default::default()
                    }
                }
            }
            if let Some(n) = &mut s.retry {
                *n = n.saturating_sub(1);
                s.dirty = true
            }
            if let Some((_, n)) = &mut s.toast {
                *n = n.saturating_sub(1);
                if *n == 0 {
                    s.toast = None;
                    s.dirty = true
                }
            }
            return vec![];
        }
        Msg::ShellEnded(name, result) => {
            let l = s.config.general.language;
            let (text, key, args) = match result {
                Ok(code) => {
                    let c = code.to_string();
                    (
                        trf(l, Key::ShellExited, &[("code", &c)]),
                        Key::HistShellExit,
                        vec![("name".into(), name), ("code".into(), c)],
                    )
                }
                Err(e) => {
                    let err = e.to_string();
                    (
                        trf(l, Key::ShellFailed, &[("err", &err)]),
                        Key::HistShellFail,
                        vec![("name".into(), name), ("err".into(), err)],
                    )
                }
            };
            s.notify(text, 4);
            s.ops.history(s.now, crate::history::Kind::Shell, key, args);
        }
        Msg::Quit => return vec![Effect::Exit],
        Msg::Toast(t) => s.notify(t, 8),
        Msg::Connection(retry) => {
            let lang = s.config.general.language;
            if s.retry.is_some() != retry.is_some() {
                let (key, args, text) = if retry.is_some() {
                    (
                        Key::ToastDisconnected,
                        vec![],
                        tr(lang, Key::ToastDisconnected).into(),
                    )
                } else {
                    (
                        Key::ConnConnected,
                        vec![("ver".into(), s.engine.version.clone())],
                        trf(lang, Key::ConnConnected, &[("ver", &s.engine.version)]),
                    )
                };
                s.ops
                    .history(s.now, crate::history::Kind::Connection, key, args);
                if retry.is_none() {
                    s.notify(text, 3)
                }
            }
            s.retry = retry
        }
        Msg::Inventory(items, projects) => {
            let ids = items
                .iter()
                .filter(|c| c.state == ContainerState::Running)
                .map(|c| c.id.clone())
                .collect();
            s.ops.observe(&items);
            s.tree.refresh(items, projects, &s.config);
            s.dirty = true;
            return vec![Effect::Stats(StatsCmd::RunningSet(ids))];
        }
        Msg::Stats(snapshot) => {
            s.tree.stats = snapshot;
            if matches!(s.config.ui.sort.as_str(), "cpu" | "mem")
                && tree::resort_due(s.now, s.tree.sorted_at, s.last_input)
            {
                s.tree.rebuild(&s.config, s.tree.index());
                s.tree.sorted_at = Some(s.now);
            }
        }
        Msg::Docker(e) => {
            let cid = match &e {
                DockerEvent::ContainerOom { id, .. }
                | DockerEvent::ContainerDied { id, .. }
                | DockerEvent::HealthChanged { id, .. }
                | DockerEvent::ContainerChanged { id, .. } => id.as_str(),
            };
            let project = s
                .tree
                .items
                .get(cid)
                .and_then(|c| c.compose.as_ref().map(|m| m.project.clone()));
            if let Some(alert) = s.ops.alert(e, project, s.now, &s.config.alerts) {
                let text = operations::format_alert(&alert, s.config.general.language);
                s.notify(text, 8);
                if !s.config.alerts.command.is_empty() {
                    return vec![Effect::Hook(alert)];
                }
            }
        }
        Msg::HookFailed(err) => {
            if s.hook_warned_at
                .is_none_or(|t| (s.now - t).num_seconds() >= 60)
            {
                s.hook_warned_at = Some(s.now);
                s.notify(
                    trf(s.config.general.language, Key::HookFailed, &[("err", &err)]),
                    8,
                );
            }
            return vec![];
        }
        Msg::UpdateAvailable(tag) => {
            if s.modal.is_none() && !s.tools.open() {
                s.modal = Some(Modal::UpdatePrompt {
                    tag,
                    is_switch: false,
                    cancel: false,
                    installing: false,
                });
            } else {
                s.notify(
                    trf(
                        s.config.general.language,
                        Key::UpdatePromptBody,
                        &[("tag", &tag), ("cur", crate::update::CURRENT_VERSION)],
                    ),
                    8,
                );
            }
        }
        Msg::Releases(res) => {
            if let Some(Modal::Versions {
                loading,
                releases,
                index,
                error,
            }) = &mut s.modal
            {
                *loading = false;
                match res {
                    Ok(list) => {
                        let cur_tag = format!("v{}", crate::update::CURRENT_VERSION);
                        *index = list.iter().position(|r| r.tag_name == cur_tag).unwrap_or(0);
                        *releases = list;
                        *error = None;
                    }
                    Err(e) => {
                        *error = Some(e);
                    }
                }
            }
        }
        Msg::UpdateInstalled(res) => match res {
            Ok(exe) => {
                s.modal = None;
                return vec![Effect::Restart(exe)];
            }
            Err(err) => {
                s.modal = None;
                s.notify(
                    trf(
                        s.config.general.language,
                        Key::UpdateFailed,
                        &[("err", &err)],
                    ),
                    8,
                );
            }
        },
        Msg::ComposeInstalled(res) => {
            s.modal = None;
            match res {
                Ok(version) => {
                    s.ops.compose = Some(version.clone());
                    s.notify(
                        trf(
                            s.config.general.language,
                            Key::ComposeInstalled,
                            &[("ver", &version)],
                        ),
                        6,
                    );
                }
                Err(err) => {
                    s.notify(
                        trf(
                            s.config.general.language,
                            Key::ComposeInstallFailed,
                            &[("err", &err)],
                        ),
                        8,
                    );
                }
            }
        }
        Msg::Job(msg) => return s.job_msg(msg),
        Msg::Cli(docker, compose) => {
            s.ops.docker = docker;
            s.ops.compose = compose;
            if docker && s.ops.compose.is_none() && !s.ops.compose_prompted {
                s.ops.compose_prompted = true;
                if s.modal.is_none() && !s.tools.open() {
                    s.modal = Some(Modal::ComposePrompt {
                        cancel: false,
                        installing: false,
                    });
                } else {
                    s.notify(
                        tr(s.config.general.language, Key::ComposeMissingTitle).into(),
                        8,
                    );
                }
            }
        }
        Msg::WorkerFailed(name) => s.notify(
            trf(
                s.config.general.language,
                Key::WorkerFailed,
                &[("name", name)],
            ),
            8,
        ),
        Msg::Frame => {
            if s.ops.running().next().is_none() {
                return vec![];
            }
            s.ops.frame += 1
        }
        Msg::Mouse(g) if s.tools.open() => return s.tool_mouse(g),
        Msg::Mouse(g) => {
            s.last_input = Some(s.now);
            return s.mouse(g);
        }
        Msg::Action(a) => {
            s.dirty = true;
            return s.action(a);
        }
        Msg::Input(Event::Key(k)) if k.kind != KeyEventKind::Release => {
            s.dirty = true;
            s.last_input = Some(s.now);
            if k.code == KeyCode::Char('c') && k.modifiers.contains(KeyModifiers::CONTROL) {
                return vec![Effect::Exit];
            }
            if s.small {
                return if k.code == KeyCode::Char('q') {
                    vec![Effect::Exit]
                } else {
                    vec![]
                };
            }
            if s.modal.is_some() {
                return s.modal_key(k.code);
            }
            if s.tools.open() || matches!(k.code, KeyCode::F(3..=12)) {
                return s.tool_key(k.code);
            }
            if s.detail.focus && s.detail.tab == Tab::Info && k.code == KeyCode::Char('L') {
                s.detail.labels = !s.detail.labels;
                return vec![];
            }
            if s.detail.focus
                && s.detail.tab == Tab::Logs
                && let Some(effects) = s.log_key(k)
            {
                return effects;
            }
            if k.code == KeyCode::Enter
                && !s.tree.editing
                && !s.detail.focus
                && matches!(s.tree.selected, Some(tree::TreeSel::Container(_)))
            {
                return s.action(Action::Logs);
            }
            if s.tree.editing {
                match k.code {
                    KeyCode::Esc => return s.action(Action::Back),
                    KeyCode::Enter => s.tree.editing = false,
                    code => {
                        s.tree.filter.key(code);
                        if !s.tree.filter.text.is_empty() {
                            s.tree.collapsed.clear()
                        }
                        s.tree.rebuild(&s.config, 0)
                    }
                }
            } else if let Some(a) = keymap::list(
                k,
                if s.detail.focus {
                    s.detail.height
                } else {
                    s.tree.height
                },
            ) {
                return s.action(a);
            }
        }
        Msg::Input(Event::Resize(..)) => {}
        _ => return vec![],
    }
    s.dirty = true;
    vec![]
}
pub struct SettingsFile {
    pub path: PathBuf,
    pub socket: Option<PathBuf>,
    pub log_path: PathBuf,
    pub history_path: PathBuf,
    pub legacy_history_path: Option<PathBuf>,
    pub original: Config,
    pub backup: bool,
}
impl SettingsFile {
    pub fn save(&mut self, s: &AppState) -> io::Result<()> {
        if s.mouse_changed {
            self.original.general.mouse = s.config.general.mouse;
        }
        if s.settings.lang_changed {
            self.original.general.language = s.config.general.language
        }
        self.original.general.stack_roots = s.config.general.stack_roots.clone();
        self.original.general.editor = s.config.general.editor.clone();
        self.original.general.check_updates = s.config.general.check_updates;
        let save_dir = if s.settings.reset {
            Config::default().logs.save_dir
        } else {
            self.original.logs.save_dir.clone()
        };
        self.original = Config {
            general: self.original.general.clone(),
            ..s.config.clone()
        };
        self.original.logs.save_dir = save_dir;
        self.original.save(&self.path, self.backup)?;
        self.backup = false;
        Ok(())
    }
}

fn init_state(
    config: Config,
    warning: Option<Warning>,
    file: &SettingsFile,
    engine: EngineInfo,
) -> AppState {
    let mut state = AppState {
        config,
        engine,
        dirty: true,
        ..Default::default()
    };
    state.settings.config_path = file.path.clone();
    state.settings.log_path = file.log_path.clone();
    state.settings.original_shell = state.config.shell.candidates.clone();
    state.settings.original_editor = state.config.general.editor.clone();
    state.settings.available_editors = crate::stacks::available_editors();
    state.no_color = std::env::var_os("NO_COLOR").is_some();
    let lang = state.config.general.language;
    match warning {
        Some(Warning::Adjusted) => state.notify(tr(lang, Key::ConfigAdjusted).into(), 8),
        Some(Warning::Invalid(e)) => {
            state.notify(trf(lang, Key::ConfigParseError, &[("err", &e)]), 8)
        }
        None => state.notify(
            trf(lang, Key::ConnConnected, &[("ver", &state.engine.version)]),
            3,
        ),
    }
    state
}

fn decode_event(
    event: Option<Msg>,
    state: &AppState,
    mouse: &mut Mouse,
    hits: &HitMap,
) -> Option<Msg> {
    match event {
        Some(Msg::Input(Event::Mouse(e))) if state.config.general.mouse && !state.small => mouse
            .decode(e, std::time::Instant::now(), hits)
            .map(Msg::Mouse),
        Some(msg) => Some(msg),
        None => Some(Msg::Quit),
    }
}

async fn init_history(file: &SettingsFile, state: &mut AppState) -> crate::history::Writer {
    let writer = match crate::history::load_with_migration(
        &file.history_path,
        file.legacy_history_path.as_deref(),
    )
    .await
    {
        Ok((entries, migrated)) => {
            state.ops.history = entries;
            crate::history::Writer::spawn(
                file.history_path.clone(),
                if migrated {
                    file.legacy_history_path.clone()
                } else {
                    None
                },
            )
        }
        Err(_) => {
            tracing::warn!("history read failed");
            crate::history::Writer::disabled()
        }
    };
    state.now = Local::now();
    state.ops.history(
        state.now,
        crate::history::Kind::Connection,
        Key::ConnConnected,
        vec![("ver".into(), state.engine.version.clone())],
    );
    writer
}

pub async fn run(
    config: Config,
    warning: Option<Warning>,
    file: SettingsFile,
    api: BollardDocker,
    engine: EngineInfo,
) -> io::Result<Option<PathBuf>> {
    let mut signals = effects::Signals::new()?;
    let debug = std::env::var("DCM_DEBUG_PANIC").as_deref() == Ok("1");
    let guard = Some(TerminalGuard::enter(config.general.mouse)?);
    let terminal = Terminal::new(CrosstermBackend::new(io::stdout()))?;
    let (input, mut events) = InputHandle::spawn()?;
    let mut state = init_state(config, warning, &file, engine);
    let (tx, mut rx) = mpsc::channel(4096);
    // Bound queued log batches separately so a suspended UI cannot fill the
    // control channel with thousands of batches.
    let (log_tx, mut log_rx) = mpsc::channel(4);
    let (refresh, commands) = mpsc::unbounded_channel();
    let period = Duration::from_secs(state.config.refresh.resync_interval_secs as u64);
    let store = std::sync::Arc::new(stats::StatsStore::default());
    let mut version = 0;
    let (stats_tx, stats_rx) = mpsc::unbounded_channel();
    let _ = stats_tx.send(StatsCmd::SetEnabled(state.config.refresh.stats_enabled));
    let supervisor = {
        let (api, store, cores, notify) =
            (api.clone(), store.clone(), state.engine.ncpu, tx.clone());
        crate::worker::service("stats", tx.clone(), stats_rx, move |rx| {
            stats::supervise(api.clone(), store.clone(), cores, rx, notify.clone())
        })
    };
    let worker = {
        let (api, notify, roots) = (
            api.clone(),
            tx.clone(),
            state.config.general.stack_roots.clone(),
        );
        crate::worker::service("inventory", tx.clone(), commands, move |rx| {
            inventory::with_roots(api.clone(), period, rx, notify.clone(), roots.clone())
        })
    };
    let cli_tx = tx.clone();
    tokio::spawn(async move {
        let (docker, version) = crate::compose::availability().await;
        let _ = cli_tx.send(Msg::Cli(docker, version)).await;
    });
    if state.config.general.check_updates && std::env::var_os("DCM_NO_UPDATE_CHECK").is_none() {
        let upd_tx = tx.clone();
        tokio::spawn(async move {
            match crate::update::fetch_latest().await {
                Ok(Some(tag)) => {
                    let _ = upd_tx.send(Msg::UpdateAvailable(tag)).await;
                }
                Ok(None) => {}
                Err(err) => tracing::debug!(%err, "update check skipped"),
            }
        });
    }
    let history = init_history(&file, &mut state).await;
    let mut rt = effects::Runtime {
        api,
        file,
        tx,
        log_tx,
        refresh,
        stats_tx,
        jobs: std::collections::HashMap::new(),
        detail_task: None,
        log_task: None,
        hooks: std::sync::Arc::new(tokio::sync::Semaphore::new(4)),
        history,
        input,
        guard,
        terminal,
    };
    let (mut last_layout, mut mouse, mut hits) = (None, Mouse::default(), HitMap::default());
    let mut spin = time::interval(Duration::from_millis(100));
    let mut tick = time::interval(Duration::from_millis(33));
    tick.set_missed_tick_behavior(time::MissedTickBehavior::Skip);
    let mut sec = time::interval(Duration::from_secs(1));
    sec.reset();
    let panic_timer = time::sleep(Duration::from_secs(2));
    tokio::pin!(panic_timer);
    let mut restart_exe = None;
    'main: loop {
        rt.flush_history(&mut state);
        let msg = tokio::select! {
            _ = signals.term.recv() => Msg::Quit,
            _ = signals.hup.recv() => Msg::Quit,
            _ = &mut panic_timer, if debug => panic!("{}", tr(state.config.general.language, Key::DebugPanic)),
            _ = sec.tick() => Msg::Tick,
            _ = spin.tick() => Msg::Frame,
            event = events.recv() => match decode_event(event, &state, &mut mouse, &hits) {
                Some(msg) => msg,
                None => continue,
            },
            Some(msg) = rx.recv() => msg,
            Some(msg) = log_rx.recv() => msg,
            _ = tick.tick() => {
                if let Some(snap) = store.snapshot(&mut version) { update(&mut state, Msg::Stats(snap)); }
                rt.draw(&mut state, &mut last_layout, &mut hits)?;
                continue;
            }
        };
        state.now = Local::now();
        if let Msg::Job(JobMsg::Finished(id, _)) = &msg {
            rt.jobs.remove(id);
        }
        for effect in update(&mut state, msg) {
            match rt
                .execute(&mut state, effect, &mut signals, &mut events, &mut rx)
                .await?
            {
                effects::Flow::Continue => {}
                effects::Flow::Exit => break 'main,
                effects::Flow::Restart(exe) => {
                    restart_exe = Some(exe);
                    break 'main;
                }
            }
        }
    }
    rt.shutdown(&mut state, supervisor, worker).await?;
    Ok(restart_exe)
}

#[test]
fn dispatch() {
    use ratatui::crossterm::event::KeyEvent;
    let mut s = AppState::default();
    for (c, m, exit) in [
        ('q', KeyModifiers::NONE, true),
        ('c', KeyModifiers::CONTROL, true),
        ('c', KeyModifiers::NONE, false),
    ] {
        assert_eq!(
            !update(
                &mut s,
                Msg::Input(Event::Key(KeyEvent::new(KeyCode::Char(c), m)))
            )
            .is_empty(),
            exit
        )
    }
    update(&mut s, Msg::Input(Event::Resize(80, 24)));
    assert!(s.dirty);
    s.notify("t".into(), 1);
    update(&mut s, Msg::Tick);
    assert!(s.toast.is_none())
}

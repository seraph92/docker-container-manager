pub mod detail;
mod mouse;
pub mod tools;
use crate::input::mouse::{Gesture, Mouse};
pub mod logbuf;
pub mod operations;
use crate::jobs::{JobMsg, Request, Status};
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
use tokio::{
    signal::unix::{SignalKind, signal},
    sync::mpsc,
    time,
};
use tree::TreeState;

pub enum Msg {
    Input(Event),
    Action(Action),
    Mouse(Gesture),
    Quit,
    Resources(Response<resources::ResultData>),
    Created(io::Result<Request>),
    Edited(Request, bool),
    Unregistered(io::Result<()>),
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
}
pub enum Effect {
    Exit,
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
                self.modal = Some(Modal::History(0))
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
        Msg::Edited(req, valid) => {
            if valid {
                s.modal = Some(Modal::Confirm {
                    request: Some(req),
                    cancel: true,
                });
            } else {
                s.notify(tr(s.config.general.language, Key::EditFailed).into(), 6)
            }
        }
        Msg::Unregistered(result) => {
            let text = match result {
                Ok(()) => tr(s.config.general.language, Key::ResourceDone).into(),
                Err(e) => e.to_string(),
            };
            s.ops.history(s.now, text.clone());
            s.notify(text, 5);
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
            let text = match result {
                Ok(code) => trf(l, Key::ShellExited, &[("code", &code.to_string())]),
                Err(e) => trf(l, Key::ShellFailed, &[("err", &e.to_string())]),
            };
            s.notify(text.clone(), 4);
            s.ops.history(s.now, format!("{name}  {text}"));
        }
        Msg::Quit => return vec![Effect::Exit],
        Msg::Toast(t) => s.notify(t, 8),
        Msg::Connection(retry) => {
            let lang = s.config.general.language;
            if s.retry.is_some() != retry.is_some() {
                let text = if retry.is_some() {
                    tr(lang, Key::ToastDisconnected).into()
                } else {
                    trf(lang, Key::ConnConnected, &[("ver", &s.engine.version)])
                };
                s.ops.history(s.now, text.clone());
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
            if matches!(s.config.ui.sort.as_str(), "cpu" | "mem") {
                s.tree.rebuild(&s.config, s.tree.index())
            }
        }
        Msg::Docker(e) => {
            if let Some(text) = s.ops.alert(e, s.config.general.language, s.now) {
                s.notify(text, 8)
            }
        }
        Msg::Job(msg) => return s.job_msg(msg),
        Msg::Cli(docker, compose) => {
            s.ops.docker = docker;
            s.ops.compose = compose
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
        Msg::Mouse(g) => return s.mouse(g),
        Msg::Action(a) => {
            s.dirty = true;
            return s.action(a);
        }
        Msg::Input(Event::Key(k)) if k.kind != KeyEventKind::Release => {
            s.dirty = true;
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

pub async fn run(
    config: Config,
    warning: Option<Warning>,
    mut file: SettingsFile,
    api: BollardDocker,
    engine: EngineInfo,
) -> io::Result<()> {
    let mut term = signal(SignalKind::terminate())?;
    let mut hup = signal(SignalKind::hangup())?;
    let debug = std::env::var("DCM_DEBUG_PANIC").as_deref() == Ok("1");
    let mut guard = Some(TerminalGuard::enter(config.general.mouse)?);
    let mut terminal = Terminal::new(CrosstermBackend::new(io::stdout()))?;
    let (mut input, mut events) = InputHandle::spawn()?;
    let mut state = AppState {
        config,
        engine,
        dirty: true,
        ..Default::default()
    };
    state.settings.config_path = file.path.clone();
    state.settings.log_path = file.log_path.clone();
    state.settings.original_shell = state.config.shell.candidates.clone();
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
        let api = api.clone();
        let store = store.clone();
        let cores = state.engine.ncpu;
        let notify = tx.clone();
        crate::worker::service("stats", tx.clone(), stats_rx, move |rx| {
            stats::supervise(api.clone(), store.clone(), cores, rx, notify.clone())
        })
    };
    let worker = {
        let api = api.clone();
        let notify = tx.clone();
        let roots = state.config.general.stack_roots.clone();
        crate::worker::service("inventory", tx.clone(), commands, move |rx| {
            inventory::with_roots(api.clone(), period, rx, notify.clone(), roots.clone())
        })
    };
    let cli_tx = tx.clone();
    tokio::spawn(async move {
        let (docker, version) = crate::compose::availability().await;
        let _ = cli_tx.send(Msg::Cli(docker, version)).await;
    });
    let mut detail_task: Option<tokio::task::JoinHandle<()>> = None;
    let mut log_task: Option<tokio::task::JoinHandle<()>> = None;
    let mut jobs = std::collections::HashMap::new();
    let mut spin = time::interval(Duration::from_millis(100));
    let history_path = file
        .path
        .parent()
        .unwrap_or_else(|| std::path::Path::new("."))
        .join("history.jsonl");
    let history_ok = match crate::history::load(&history_path).await {
        Ok(entries) => {
            state.ops.history = entries;
            true
        }
        Err(_) => {
            tracing::warn!("history read failed");
            false
        }
    };
    state.now = Local::now();
    state.ops.history(
        state.now,
        trf(lang, Key::ConnConnected, &[("ver", &state.engine.version)]),
    );
    let mut last_layout = None;
    let mut mouse = Mouse::default();
    let mut hits = HitMap::default();
    let mut tick = time::interval(Duration::from_millis(33));
    tick.set_missed_tick_behavior(time::MissedTickBehavior::Skip);
    let mut sec = time::interval(Duration::from_secs(1));
    sec.reset();
    let panic_timer = time::sleep(Duration::from_secs(2));
    tokio::pin!(panic_timer);
    'main: loop {
        if history_ok
            && std::mem::take(&mut state.ops.history_dirty)
            && crate::history::save(&history_path, &state.ops.history)
                .await
                .is_err()
        {
            tracing::warn!("history write failed")
        }
        let msg = tokio::select! {
            _ = term.recv() => Msg::Quit,
            _ = hup.recv() => Msg::Quit,
            _ = &mut panic_timer, if debug => panic!("{}",tr(state.config.general.language,Key::DebugPanic)),
            _ = sec.tick() => Msg::Tick,
            _ = spin.tick() => Msg::Frame,
            event = events.recv() => match event {
                Some(Msg::Input(Event::Mouse(e))) if state.config.general.mouse && !state.small => {
                    let Some(g) = mouse.decode(e,std::time::Instant::now(),&hits) else {continue};
                    Msg::Mouse(g)
                }
                Some(msg) => msg,
                None => Msg::Quit,
            },
            Some(msg) = rx.recv() => msg,
            Some(msg) = log_rx.recv() => msg,
            _ = tick.tick() => {
                if let Some(snapshot) = store.snapshot(&mut version) {update(&mut state,Msg::Stats(snapshot));}
                if state.dirty {
                    let layout=(state.tree.rows.is_empty(),state.config.general.language,state.modal.as_ref().map(std::mem::discriminant),state.detail.zoom,state.detail.tab);
                    if last_layout.replace(layout).is_some_and(|old|old!=layout){
                        crate::terminal::redraw()?;
                        terminal=Terminal::new(CrosstermBackend::new(io::stdout()))?;
                    }
                    let area = terminal.size()?;
                    state.small = area.width<80 || area.height<24;
                    let body = ratatui::layout::Rect::new(0,1,area.width,area.height.saturating_sub(3));
                    let [left,right] = ui::panels(body);
                    let detail = if state.detail.zoom {body} else {right};
                    state.tree.height = left.height.saturating_sub(3) as usize;
                    state.detail.height = detail.height.saturating_sub(3) as usize;
                    state.detail.width = detail.width.saturating_sub(2) as usize;
                    state.logs.height = state.detail.height;
                    state.logs.width = state.detail.width;
                    state.tree.follow();
                    terminal.draw(|frame|ui::draw(frame,&state,&mut hits))?;
                    state.dirty=false;
                }
                continue
            }
        };
        state.now = Local::now();
        if let Msg::Job(JobMsg::Finished(id, _)) = &msg {
            jobs.remove(id);
        }
        for effect in update(&mut state, msg) {
            match effect {
                Effect::Exit => break 'main,
                Effect::Unregister(project, delete) => {
                    let roots = state.config.general.stack_roots.clone();
                    let result = tokio::task::spawn_blocking(move || {
                        crate::stacks::unregister(&roots, &project, delete)
                    })
                    .await
                    .map_err(io::Error::other)?;
                    update(&mut state, Msg::Unregistered(result));
                    let _ = refresh.send(inventory::InventoryCmd::Refresh);
                }
                Effect::Resource(kind, task) => {
                    let sender = tx.clone();
                    let client = api.clone();
                    tokio::spawn(async move {
                        let result = client.resources(kind, task).await;
                        let _ = sender.send(Msg::Resources(result)).await;
                    });
                }
                Effect::Create(root, name, web) => {
                    let sender = tx.clone();
                    tokio::spawn(async move {
                        let result = tokio::task::spawn_blocking(move || {
                            crate::stacks::create(&root, &name, web)
                        })
                        .await
                        .unwrap_or_else(|e| Err(io::Error::other(e)));
                        let _ = sender.send(Msg::Created(result)).await;
                    });
                }
                Effect::Login(_) | Effect::Editor(_) | Effect::Shell(..) => {
                    let login = matches!(effect, Effect::Login(_));
                    let (id, name, edit, args) = match effect {
                        Effect::Login(host) => (String::new(), host, None, vec![]),
                        Effect::Editor(req) => (String::new(), req.name.clone(), Some(req), vec![]),
                        Effect::Shell(id, name, args) => (id, name, None, args),
                        _ => continue,
                    };
                    if let Err(e) = input.pause() {
                        let _ = input.resume();
                        update(
                            &mut state,
                            if login {
                                Msg::LoginEnded(false)
                            } else {
                                Msg::ShellEnded(name, Err(e))
                            },
                        );
                        continue;
                    }
                    drop(guard.take());
                    while events.try_recv().is_ok() {}
                    let result = tokio::select! {
                    result=async{
                    if login{registry::login(&name).await}else if let Some(req)=&edit{crate::stacks::edit(req,file.socket.as_deref()).await}
                    else{crate::shell::run(&id,&name,&state.config,file.socket.as_deref(),&args).await}
                    }=>result,
                    _=term.recv()=>break 'main,
                    _=hup.recv()=>break 'main
                    };
                    guard = Some(TerminalGuard::enter(state.config.general.mouse)?);
                    // Fresh buffers force a redraw without a cursor-position query over SSH.
                    terminal = Terminal::new(CrosstermBackend::new(io::stdout()))?;
                    input.resume()?;
                    state.now = Local::now();
                    if login {
                        update(&mut state, Msg::LoginEnded(matches!(result, Ok(0))));
                    } else if let Some(req) = edit {
                        update(&mut state, Msg::Edited(req, matches!(result, Ok(0))));
                    } else {
                        update(&mut state, Msg::ShellEnded(name, result));
                    }
                    let _ = refresh.send(inventory::InventoryCmd::Refresh);
                }

                Effect::Fetch(fetch) => {
                    if let Some(task) = detail_task.take() {
                        task.abort()
                    }
                    let client = api.clone();
                    let sender = tx.clone();
                    detail_task = Some(crate::worker::spawn("detail", tx.clone(), move || {
                        let sender = sender.clone();
                        let client = client.clone();
                        let fetch = fetch.clone();
                        async move {
                            time::sleep(Duration::from_millis(150)).await;
                            let _ = sender
                                .send(Msg::Detail(
                                    crate::docker::detail::fetch(client, fetch).await,
                                ))
                                .await;
                        }
                    }));
                }
                Effect::Log(open) => {
                    if let Some(task) = log_task.take() {
                        task.abort();
                        tracing::debug!("closed previous log stream")
                    }
                    if let Some(open) = open {
                        let client = api.clone();
                        let sender = log_tx.clone();
                        log_task = Some(crate::worker::spawn("logs", tx.clone(), move || {
                            logs::follow(client.clone(), open.clone(), sender.clone())
                        }))
                    }
                }
                Effect::CheckPath(path) => {
                    let sender = tx.clone();
                    tokio::spawn(async move {
                        let exists = tokio::fs::try_exists(logs::expand(&path))
                            .await
                            .unwrap_or(false);
                        let _ = sender
                            .send(Msg::Log(logs::LogMsg::Exists(path, exists)))
                            .await;
                    });
                }
                Effect::Export(mut req) => {
                    req.path = logs::expand(&req.path.to_string_lossy());
                    let sender = tx.clone();
                    let client = api.clone();
                    tokio::spawn(async move {
                        let result = logs::save(client, req).await;
                        let _ = sender.send(Msg::Log(logs::LogMsg::Saved(result))).await;
                    });
                }
                Effect::Refresh => {
                    let _ = refresh.send(inventory::InventoryCmd::Refresh);
                }
                Effect::Job(id, req) => {
                    jobs.insert(
                        id,
                        tokio::spawn(crate::jobs::run(
                            api.clone(),
                            req,
                            file.socket.clone(),
                            id,
                            tx.clone(),
                        )),
                    );
                }
                Effect::Cancel(id) => {
                    if let Some(task) = jobs.remove(&id) {
                        task.abort();
                        let _ = task.await;
                        update(
                            &mut state,
                            Msg::Job(JobMsg::Finished(id, Status::Cancelled)),
                        );
                        let _ = refresh.send(inventory::InventoryCmd::Refresh);
                    }
                }
                Effect::Stats(cmd) => {
                    let _ = stats_tx.send(cmd);
                }
                Effect::Resync(n) => {
                    let _ = refresh.send(inventory::InventoryCmd::Interval(Duration::from_secs(n)));
                }
                Effect::Capture(enabled) => crate::terminal::capture(enabled)?,
                Effect::Save => {
                    let l = state.config.general.language;
                    match file.save(&state) {
                        Ok(()) => {
                            state.settings.result = Some(trf(
                                l,
                                Key::SettingsSaved,
                                &[("path", &file.path.display().to_string())],
                            ))
                        }
                        Err(e) => {
                            let msg = trf(l, Key::SettingsSaveFailed, &[("err", &e.to_string())]);
                            state.settings.result = Some(msg.clone());
                            state.notify(msg, 8)
                        }
                    }
                }
            }
        }
    }
    if let Some(task) = log_task {
        task.abort()
    }
    for job in jobs.into_values() {
        job.abort();
        let _ = job.await;
    }
    drop(stats_tx);
    let _ = supervisor.await;
    worker.abort();
    input.shutdown()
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

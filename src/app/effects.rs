use super::{AppState, Effect, Msg, SettingsFile, update};
use crate::{
    docker::{client::BollardDocker, inventory::InventoryCmd, logs, registry, stats::StatsCmd, *},
    history,
    i18n::{Key, Lang, trf},
    input::InputHandle,
    jobs::{JobMsg, Request, Status},
    terminal::TerminalGuard,
    ui::{self, hitmap::HitMap},
};
use chrono::Local;
use ratatui::{Terminal, backend::CrosstermBackend};
use std::{
    collections::{HashMap, VecDeque},
    io::{self, Stdout},
    mem::Discriminant,
    path::PathBuf,
    process::Stdio,
    sync::Arc,
    time::Duration,
};
use tokio::{process::Command, sync::Semaphore};

const SUSPEND_QUEUE: usize = 4096;

pub(super) fn queue_while_suspended(
    pending: &mut VecDeque<Msg>,
    dropped: &mut HashMap<u64, usize>,
    msg: Msg,
) {
    match msg {
        Msg::Frame | Msg::Tick => {}
        Msg::Inventory(items, projects) => {
            if let Some(slot) = pending.iter_mut().find(|m| matches!(m, Msg::Inventory(..))) {
                *slot = Msg::Inventory(items, projects);
            } else {
                pending.push_back(Msg::Inventory(items, projects));
            }
        }
        Msg::Job(JobMsg::Output(id, line, err)) => {
            if pending.len() >= SUSPEND_QUEUE {
                *dropped.entry(id).or_default() += 1;
            } else {
                pending.push_back(Msg::Job(JobMsg::Output(id, line, err)));
            }
        }
        other => pending.push_back(other),
    }
}
use tokio::{
    signal::unix::{Signal, SignalKind, signal},
    sync::mpsc,
    task::JoinHandle,
    time,
};

pub(super) type LayoutKey = (
    bool,
    Lang,
    Option<Discriminant<super::operations::Modal>>,
    bool,
    super::detail::Tab,
);

pub(super) struct Signals {
    pub term: Signal,
    pub hup: Signal,
}

impl Signals {
    pub fn new() -> io::Result<Self> {
        Ok(Self {
            term: signal(SignalKind::terminate())?,
            hup: signal(SignalKind::hangup())?,
        })
    }
}

pub(super) enum Flow {
    Continue,
    Exit,
    Restart(PathBuf),
}

enum Suspend {
    Login(String),
    Editor(Request),
    Shell(String, String, Vec<String>),
}

pub(super) struct Runtime {
    pub api: BollardDocker,
    pub file: SettingsFile,
    pub tx: mpsc::Sender<Msg>,
    pub log_tx: mpsc::Sender<Msg>,
    pub refresh: mpsc::UnboundedSender<InventoryCmd>,
    pub stats_tx: mpsc::UnboundedSender<StatsCmd>,
    pub jobs: HashMap<u64, JoinHandle<()>>,
    pub detail_task: Option<JoinHandle<()>>,
    pub log_task: Option<JoinHandle<()>>,
    pub hooks: Arc<Semaphore>,
    pub history: history::Writer,
    pub input: InputHandle,
    pub guard: Option<TerminalGuard>,
    pub terminal: Terminal<CrosstermBackend<Stdout>>,
}

pub(super) fn run_hook(
    argv: Vec<String>,
    envs: Vec<(&'static str, String)>,
    sem: Arc<Semaphore>,
    timeout: Duration,
    tx: mpsc::Sender<Msg>,
) {
    if argv.is_empty() {
        return;
    }
    let Ok(permit) = sem.try_acquire_owned() else {
        tracing::warn!("alert hook concurrency limit reached, dropping");
        return;
    };
    tokio::spawn(async move {
        let _permit = permit;
        let mut cmd = Command::new(&argv[0]);
        cmd.args(&argv[1..])
            .envs(envs)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        let outcome = time::timeout(timeout, cmd.status()).await;
        match outcome {
            Ok(Ok(status)) if status.success() => {}
            Ok(Ok(status)) => {
                tracing::warn!(status = %status, "alert hook failed");
                let _ = tx.send(Msg::HookFailed(status.to_string())).await;
            }
            Ok(Err(e)) => {
                tracing::warn!(kind = ?e.kind(), "alert hook failed to start");
                let _ = tx.send(Msg::HookFailed(e.to_string())).await;
            }
            Err(_) => {
                tracing::warn!("alert hook timed out");
                let _ = tx.send(Msg::HookFailed("timed out".into())).await;
            }
        }
    });
}

pub(super) fn spawn_unregister<F>(
    roots: Vec<PathBuf>,
    project: ProjectInfo,
    delete: bool,
    tx: mpsc::Sender<Msg>,
    f: F,
) -> JoinHandle<()>
where
    F: FnOnce(&[PathBuf], &ProjectInfo, bool) -> io::Result<()> + Send + 'static,
{
    tokio::spawn(async move {
        let result = tokio::task::spawn_blocking(move || f(&roots, &project, delete))
            .await
            .unwrap_or_else(|e| Err(io::Error::other(e)));
        let _ = tx.send(Msg::Unregistered(result)).await;
    })
}

enum SuspendResult {
    Code(io::Result<i32>),
    Edit(io::Result<crate::stacks::EditOutcome>),
}

impl Runtime {
    pub fn flush_history(&self, state: &mut AppState) {
        if std::mem::take(&mut state.ops.history_dirty) {
            self.history.push(&state.ops.history);
        }
    }

    pub fn draw(
        &mut self,
        state: &mut AppState,
        last_layout: &mut Option<LayoutKey>,
        hits: &mut HitMap,
    ) -> io::Result<()> {
        if !state.dirty {
            return Ok(());
        }
        let layout = (
            state.tree.rows.is_empty(),
            state.config.general.language,
            state.modal.as_ref().map(std::mem::discriminant),
            state.detail.zoom,
            state.detail.tab,
        );
        if last_layout.replace(layout).is_some_and(|old| old != layout) {
            crate::terminal::redraw()?;
            self.terminal = Terminal::new(CrosstermBackend::new(io::stdout()))?;
        }
        let area = self.terminal.size()?;
        state.small = area.width < 80 || area.height < 24;
        let body = ratatui::layout::Rect::new(0, 1, area.width, area.height.saturating_sub(3));
        let [left, right] = ui::panels(body);
        let detail = if state.detail.zoom { body } else { right };
        state.tree.height = left.height.saturating_sub(3) as usize;
        state.detail.height = detail.height.saturating_sub(3) as usize;
        state.detail.width = detail.width.saturating_sub(2) as usize;
        state.logs.height = state.detail.height;
        state.logs.width = state.detail.width;
        state.tree.follow();
        self.terminal.draw(|frame| ui::draw(frame, state, hits))?;
        state.dirty = false;
        Ok(())
    }

    pub async fn execute(
        &mut self,
        state: &mut AppState,
        effect: Effect,
        signals: &mut Signals,
        events: &mut mpsc::Receiver<Msg>,
        rx: &mut mpsc::Receiver<Msg>,
    ) -> io::Result<Flow> {
        match effect {
            Effect::Exit => return Ok(Flow::Exit),
            Effect::Restart(exe) => return Ok(Flow::Restart(exe)),
            Effect::FetchReleases => {
                let sender = self.tx.clone();
                tokio::spawn(async move {
                    let res = crate::update::fetch_releases().await;
                    let _ = sender.send(Msg::Releases(res)).await;
                });
            }
            Effect::InstallRelease(tag) => {
                let sender = self.tx.clone();
                tokio::spawn(async move {
                    let res = crate::update::install_release(&tag).await;
                    let _ = sender.send(Msg::UpdateInstalled(res)).await;
                });
            }
            Effect::InstallCompose => {
                let sender = self.tx.clone();
                tokio::spawn(async move {
                    let res = crate::compose::install_plugin().await;
                    let _ = sender.send(Msg::ComposeInstalled(res)).await;
                });
            }
            Effect::Hook(alert) => {
                let argv = state.config.alerts.command.clone();
                let envs = super::operations::hook_env(&alert, state.config.general.language);
                run_hook(
                    argv,
                    envs,
                    self.hooks.clone(),
                    Duration::from_secs(10),
                    self.tx.clone(),
                );
            }
            Effect::Unregister(project, delete) => {
                let roots = state.config.general.stack_roots.clone();
                spawn_unregister(
                    roots,
                    project,
                    delete,
                    self.tx.clone(),
                    crate::stacks::unregister,
                );
            }
            Effect::Resource(kind, task) => {
                let sender = self.tx.clone();
                let client = self.api.clone();
                tokio::spawn(async move {
                    let result = client.resources(kind, task).await;
                    let _ = sender.send(Msg::Resources(result)).await;
                });
            }
            Effect::Create(root, name, web) => {
                let sender = self.tx.clone();
                tokio::spawn(async move {
                    let result = tokio::task::spawn_blocking(move || {
                        crate::stacks::create(&root, &name, web)
                    })
                    .await
                    .unwrap_or_else(|e| Err(io::Error::other(e)));
                    let _ = sender.send(Msg::Created(result)).await;
                });
            }
            Effect::Login(host) => {
                return self
                    .suspend(state, Suspend::Login(host), signals, events, rx)
                    .await;
            }
            Effect::Editor(req) => {
                return self
                    .suspend(state, Suspend::Editor(req), signals, events, rx)
                    .await;
            }
            Effect::Shell(id, name, args) => {
                return self
                    .suspend(state, Suspend::Shell(id, name, args), signals, events, rx)
                    .await;
            }
            Effect::Fetch(fetch) => {
                if let Some(task) = self.detail_task.take() {
                    task.abort()
                }
                let client = self.api.clone();
                let sender = self.tx.clone();
                self.detail_task =
                    Some(crate::worker::spawn("detail", self.tx.clone(), move || {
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
                if let Some(task) = self.log_task.take() {
                    task.abort();
                    tracing::debug!("closed previous log stream")
                }
                if let Some(open) = open {
                    let client = self.api.clone();
                    let sender = self.log_tx.clone();
                    self.log_task = Some(crate::worker::spawn("logs", self.tx.clone(), move || {
                        logs::follow(client.clone(), open.clone(), sender.clone())
                    }))
                }
            }
            Effect::CheckPath(path) => {
                let sender = self.tx.clone();
                tokio::spawn(async move {
                    let exists = tokio::fs::try_exists(logs::expand(&path))
                        .await
                        .unwrap_or(false);
                    let _ = sender
                        .send(Msg::Log(logs::LogMsg::Exists(path, exists)))
                        .await;
                });
            }
            Effect::CheckRoot(raw) => {
                let sender = self.tx.clone();
                tokio::spawn(async move {
                    let expanded = logs::expand(&raw);
                    let result =
                        tokio::task::spawn_blocking(move || match expanded.canonicalize() {
                            Ok(abs) if abs.is_dir() => Ok(abs),
                            _ => Err(Key::RootNotDir),
                        })
                        .await
                        .unwrap_or(Err(Key::RootNotDir));
                    let _ = sender.send(Msg::RootChecked(raw, result)).await;
                });
            }
            Effect::Roots(roots) => {
                let _ = self.refresh.send(InventoryCmd::Roots(roots));
            }
            Effect::Export(mut req) => {
                req.path = logs::expand(&req.path.to_string_lossy());
                let sender = self.tx.clone();
                let client = self.api.clone();
                tokio::spawn(async move {
                    let result = logs::save(client, req).await;
                    let _ = sender.send(Msg::Log(logs::LogMsg::Saved(result))).await;
                });
            }
            Effect::Refresh => {
                let _ = self.refresh.send(InventoryCmd::Refresh);
            }
            Effect::Job(id, req) => {
                self.jobs.insert(
                    id,
                    tokio::spawn(crate::jobs::run(
                        self.api.clone(),
                        req,
                        self.file.socket.clone(),
                        id,
                        self.tx.clone(),
                    )),
                );
            }
            Effect::Cancel(id) => {
                if let Some(task) = self.jobs.remove(&id) {
                    task.abort();
                    let _ = task.await;
                    update(state, Msg::Job(JobMsg::Finished(id, Status::Cancelled)));
                    let _ = self.refresh.send(InventoryCmd::Refresh);
                }
            }
            Effect::Stats(cmd) => {
                let _ = self.stats_tx.send(cmd);
            }
            Effect::Resync(n) => {
                let _ = self
                    .refresh
                    .send(InventoryCmd::Interval(Duration::from_secs(n)));
            }
            Effect::Capture(enabled) => crate::terminal::capture(enabled)?,
            Effect::Save => {
                let l = state.config.general.language;
                match self.file.save(state) {
                    Ok(()) => {
                        state.settings.result = Some(trf(
                            l,
                            Key::SettingsSaved,
                            &[("path", &self.file.path.display().to_string())],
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
        Ok(Flow::Continue)
    }

    async fn suspend(
        &mut self,
        state: &mut AppState,
        kind: Suspend,
        signals: &mut Signals,
        events: &mut mpsc::Receiver<Msg>,
        rx: &mut mpsc::Receiver<Msg>,
    ) -> io::Result<Flow> {
        if let Err(e) = self.input.pause() {
            let _ = self.input.resume();
            match kind {
                Suspend::Login(_) => update(state, Msg::LoginEnded(false)),
                Suspend::Editor(req) => update(state, Msg::Edited(req, Err(e))),
                Suspend::Shell(_, name, _) => update(state, Msg::ShellEnded(name, Err(e))),
            };
            return Ok(Flow::Continue);
        }
        drop(self.guard.take());
        while events.try_recv().is_ok() {}
        let mut pending = VecDeque::new();
        let mut dropped = HashMap::new();
        let result = {
            let child = async {
                match &kind {
                    Suspend::Login(host) => SuspendResult::Code(registry::login(host).await),
                    Suspend::Editor(req) => SuspendResult::Edit(
                        crate::stacks::edit(
                            req,
                            self.file.socket.as_deref(),
                            &state.config.general.editor,
                        )
                        .await,
                    ),
                    Suspend::Shell(id, name, args) => SuspendResult::Code(
                        crate::shell::run(
                            id,
                            name,
                            &state.config,
                            self.file.socket.as_deref(),
                            args,
                        )
                        .await,
                    ),
                }
            };
            tokio::pin!(child);
            loop {
                tokio::select! {
                    result = &mut child => break result,
                    Some(msg) = rx.recv() => queue_while_suspended(&mut pending, &mut dropped, msg),
                    _ = signals.term.recv() => return Ok(Flow::Exit),
                    _ = signals.hup.recv() => return Ok(Flow::Exit),
                }
            }
        };
        self.guard = Some(TerminalGuard::enter(state.config.general.mouse)?);
        // Fresh buffers force a redraw without a cursor-position query over SSH.
        self.terminal = Terminal::new(CrosstermBackend::new(io::stdout()))?;
        self.input.resume()?;
        state.now = Local::now();
        let mut deferred = Vec::new();
        let lang = state.config.general.language;
        for msg in pending {
            if let Msg::Job(JobMsg::Finished(id, _)) = &msg {
                if let Some(n) = dropped.remove(id) {
                    let note = trf(lang, Key::JobOutputDropped, &[("n", &n.to_string())]);
                    deferred.extend(update(state, Msg::Job(JobMsg::Output(*id, note, true))));
                }
                self.jobs.remove(id);
            }
            deferred.extend(update(state, msg));
        }
        for (id, n) in dropped {
            let note = trf(lang, Key::JobOutputDropped, &[("n", &n.to_string())]);
            deferred.extend(update(state, Msg::Job(JobMsg::Output(id, note, true))));
        }
        match (kind, result) {
            (Suspend::Login(_), SuspendResult::Code(res)) => {
                deferred.extend(update(state, Msg::LoginEnded(matches!(res, Ok(0)))));
            }
            (Suspend::Editor(req), SuspendResult::Edit(res)) => {
                deferred.extend(update(state, Msg::Edited(req, res)));
            }
            (Suspend::Shell(_, name, _), SuspendResult::Code(res)) => {
                deferred.extend(update(state, Msg::ShellEnded(name, res)));
            }
            _ => {}
        }
        for effect in deferred {
            match Box::pin(self.execute(state, effect, signals, events, rx)).await? {
                Flow::Continue => {}
                Flow::Exit => return Ok(Flow::Exit),
                Flow::Restart(exe) => return Ok(Flow::Restart(exe)),
            }
        }
        let _ = self.refresh.send(InventoryCmd::Refresh);
        Ok(Flow::Continue)
    }

    pub async fn shutdown(
        mut self,
        state: &mut AppState,
        supervisor: JoinHandle<()>,
        worker: JoinHandle<()>,
    ) -> io::Result<()> {
        let final_history = if std::mem::take(&mut state.ops.history_dirty) {
            Some(&state.ops.history)
        } else {
            None
        };
        self.history.close(final_history).await;
        if let Some(task) = self.log_task {
            task.abort()
        }
        if let Some(task) = self.detail_task {
            task.abort()
        }
        for job in self.jobs.into_values() {
            job.abort();
            let _ = job.await;
        }
        drop(self.stats_tx);
        let _ = supervisor.await;
        worker.abort();
        self.input.shutdown()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn unregister_does_not_block_tick_processing() {
        let (tx, mut rx) = mpsc::channel(16);
        let project = ProjectInfo {
            key: ProjectKey::Compose("demo".into()),
            working_dir: None,
            config_files: vec![],
            containers: vec![],
            files_ok: false,
            missing: vec![],
            ghost: false,
        };
        let handle = spawn_unregister(vec![], project, false, tx.clone(), |_, _, _| {
            std::thread::sleep(Duration::from_millis(300));
            Ok(())
        });

        // While unregister is sleeping 300ms in spawn_blocking, Tick messages
        // can be sent and processed without waiting for unregister to finish.
        let mut state = AppState::default();
        state.notify("hello".into(), 1);
        tx.send(Msg::Tick).await.unwrap();
        let msg = time::timeout(Duration::from_millis(50), rx.recv())
            .await
            .expect("Tick must arrive before unregister finishes")
            .unwrap();
        assert!(matches!(msg, Msg::Tick));
        update(&mut state, msg);
        assert!(state.toast.is_none());

        let done = time::timeout(Duration::from_secs(2), rx.recv())
            .await
            .unwrap()
            .unwrap();
        assert!(matches!(done, Msg::Unregistered(Ok(()))));
        let effects = update(&mut state, done);
        assert!(effects.iter().any(|e| matches!(e, Effect::Refresh)));
        handle.await.unwrap();
    }

    #[test]
    fn suspend_queue_preserves_finished_and_latest_inventory() {
        let mut pending = VecDeque::new();
        let mut dropped = HashMap::new();
        for i in 0..5000 {
            queue_while_suspended(
                &mut pending,
                &mut dropped,
                Msg::Job(JobMsg::Output(7, format!("line {i}"), false)),
            );
        }
        queue_while_suspended(
            &mut pending,
            &mut dropped,
            Msg::Job(JobMsg::Finished(7, Status::Succeeded)),
        );
        queue_while_suspended(&mut pending, &mut dropped, Msg::Tick);
        queue_while_suspended(&mut pending, &mut dropped, Msg::Frame);
        assert_eq!(dropped.get(&7), Some(&(5000 - SUSPEND_QUEUE)));
        assert!(matches!(
            pending.back(),
            Some(Msg::Job(JobMsg::Finished(7, Status::Succeeded)))
        ));

        let mut inv_pending = VecDeque::new();
        let mut inv_dropped = HashMap::new();
        for n in 1..=3 {
            let projects = vec![ProjectInfo {
                key: ProjectKey::Compose(format!("p{n}")),
                working_dir: None,
                config_files: vec![],
                containers: vec![],
                files_ok: false,
                missing: vec![],
                ghost: false,
            }];
            queue_while_suspended(
                &mut inv_pending,
                &mut inv_dropped,
                Msg::Inventory(vec![], projects),
            );
        }
        assert_eq!(inv_pending.len(), 1);
        match inv_pending.pop_front() {
            Some(Msg::Inventory(_, projects)) => {
                assert_eq!(projects[0].key, ProjectKey::Compose("p3".into()));
            }
            _ => panic!("expected latest Inventory"),
        }
    }

    #[tokio::test]
    async fn hook_script_receives_env_and_enforces_timeout() {
        use super::super::operations::{Alert, AlertKind, hook_env};
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let out_file = dir.path().join("env.txt");
        let script = dir.path().join("hook.sh");
        std::fs::write(
            &script,
            format!("#!/bin/sh\nenv > '{}'\n", out_file.display()),
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();

        let alert = Alert {
            kind: AlertKind::Oom,
            id: "cid99".into(),
            name: "api".into(),
            project: Some("webapp".into()),
            exit_code: None,
            count: None,
            window_secs: 300,
        };
        let (tx, mut rx) = mpsc::channel(4);
        let sem = Arc::new(Semaphore::new(4));
        run_hook(
            vec![script.to_string_lossy().into_owned()],
            hook_env(&alert, Lang::En),
            sem.clone(),
            Duration::from_secs(5),
            tx.clone(),
        );
        for _ in 0..40 {
            if out_file.exists() && std::fs::metadata(&out_file).unwrap().len() > 0 {
                break;
            }
            time::sleep(Duration::from_millis(25)).await;
        }
        let content = std::fs::read_to_string(&out_file).unwrap();
        assert!(content.contains("DCM_EVENT=oom"));
        assert!(content.contains("DCM_CONTAINER=api"));
        assert!(content.contains("DCM_CONTAINER_ID=cid99"));
        assert!(content.contains("DCM_PROJECT=webapp"));
        assert!(content.contains("DCM_MESSAGE="));

        // Timeout test with short limit
        let slow = dir.path().join("slow.sh");
        std::fs::write(&slow, "#!/bin/sh\nsleep 30\n").unwrap();
        std::fs::set_permissions(&slow, std::fs::Permissions::from_mode(0o755)).unwrap();
        run_hook(
            vec![slow.to_string_lossy().into_owned()],
            vec![],
            sem,
            Duration::from_millis(80),
            tx,
        );
        let msg = time::timeout(Duration::from_secs(2), rx.recv())
            .await
            .unwrap()
            .unwrap();
        assert!(matches!(msg, Msg::HookFailed(err) if err.contains("timed out")));
    }
}

use super::{tree::TreeSel, *};
use crate::jobs::{Job, JobMsg, Op, Request, Status};
use chrono::{DateTime, Local};
use std::collections::{HashMap, HashSet, VecDeque};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlertKind {
    Oom,
    Died,
    Unhealthy,
    Recovered,
    RestartLoop,
}

impl AlertKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Oom => "oom",
            Self::Died => "died",
            Self::Unhealthy => "unhealthy",
            Self::Recovered => "recovered",
            Self::RestartLoop => "restart_loop",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Alert {
    pub kind: AlertKind,
    pub id: ContainerId,
    pub name: String,
    pub project: Option<String>,
    pub exit_code: Option<i64>,
    pub count: Option<usize>,
    pub window_secs: i64,
}

pub fn format_alert(alert: &Alert, lang: crate::i18n::Lang) -> String {
    let (symbol, key) = match alert.kind {
        AlertKind::Oom => ("⚠", Key::AlertOom),
        AlertKind::Died => ("⚠", Key::AlertDied),
        AlertKind::Unhealthy => ("⚠", Key::AlertUnhealthy),
        AlertKind::Recovered => ("ℹ", Key::AlertRecovered),
        AlertKind::RestartLoop => ("⚠", Key::AlertRestartLoop),
    };
    let code = alert.exit_code.map_or("?".into(), |v| v.to_string());
    let n = alert.count.unwrap_or_default().to_string();
    let min = (alert.window_secs / 60).max(1).to_string();
    format!(
        "{symbol} {}",
        trf(
            lang,
            key,
            &[
                ("name", &alert.name),
                ("code", &code),
                ("n", &n),
                ("min", &min),
            ]
        )
    )
}

pub fn hook_env(alert: &Alert, lang: crate::i18n::Lang) -> Vec<(&'static str, String)> {
    vec![
        ("DCM_EVENT", alert.kind.as_str().to_owned()),
        ("DCM_CONTAINER", alert.name.clone()),
        ("DCM_CONTAINER_ID", alert.id.clone()),
        ("DCM_PROJECT", alert.project.clone().unwrap_or_default()),
        (
            "DCM_EXIT_CODE",
            alert.exit_code.map_or_else(String::new, |v| v.to_string()),
        ),
        (
            "DCM_COUNT",
            alert.count.map_or_else(String::new, |v| v.to_string()),
        ),
        ("DCM_MESSAGE", format_alert(alert, lang)),
    ]
}

pub enum Modal {
    Settings(usize),
    Reset(bool),
    Help(usize),
    Save(super::logbuf::SaveForm),
    Confirm {
        request: Option<Request>,
        cancel: bool,
    },
    Jobs {
        index: usize,
        offset: usize,
    },
    History {
        offset: usize,
        filter: crate::history::Filter,
    },
    EditError {
        req: Request,
        text: String,
        scroll: usize,
    },
    Deploy {
        req: Request,
        file: String,
        diff: Option<Vec<crate::diff::DiffLine>>,
        no_changes: bool,
        reveal: bool,
        scroll: usize,
    },
    Roots {
        index: usize,
        add: Option<crate::input::edit::Edit>,
        confirm_remove: bool,
    },
    UpdatePrompt {
        tag: String,
        is_switch: bool,
        cancel: bool,
        installing: bool,
    },
    ComposePrompt {
        cancel: bool,
        installing: bool,
    },
    Versions {
        loading: bool,
        releases: Vec<crate::update::ReleaseInfo>,
        index: usize,
        error: Option<String>,
    },
}
#[derive(Default)]
pub struct Operations {
    pub jobs: VecDeque<Job>,
    pub history: VecDeque<crate::history::Entry>,
    pub history_dirty: bool,
    pub unseen: usize,
    pub docker: bool,
    pub compose: Option<String>,
    pub compose_prompted: bool,
    pub frame: usize,
    sequence: u64,
    expected: HashMap<String, i64>,
    alerts: HashMap<(String, &'static str), i64>,
    health: HashMap<String, Health>,
    deaths: HashMap<ContainerId, VecDeque<i64>>,
    looping: HashSet<ContainerId>,
}
impl Operations {
    pub fn loop_count(&self, id: &str) -> Option<usize> {
        self.looping
            .contains(id)
            .then(|| self.deaths.get(id).map_or(0, VecDeque::len))
    }
    pub fn expire_loops(&mut self, now: DateTime<Local>, window_secs: i64) {
        let stamp = now.timestamp();
        let mut expired = Vec::new();
        for (id, times) in &mut self.deaths {
            while times.front().is_some_and(|&t| stamp - t >= window_secs) {
                times.pop_front();
            }
            if times.is_empty() {
                expired.push(id.clone());
            }
        }
        for id in expired {
            self.deaths.remove(&id);
            self.looping.remove(&id);
        }
    }
    pub fn history(
        &mut self,
        now: DateTime<Local>,
        kind: crate::history::Kind,
        key: Key,
        args: Vec<(String, String)>,
    ) {
        self.history_dirty = true;
        self.history
            .push_front(crate::history::Entry::v2(now, kind, key, args));
        self.history.truncate(500)
    }
    pub fn running(&self) -> impl Iterator<Item = &Job> {
        self.jobs.iter().filter(|j| j.status == Status::Running)
    }
    pub fn spinner(&self) -> &'static str {
        ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"][self.frame % 10]
    }
    pub fn observe(&mut self, items: &[ContainerInfo]) {
        let existing: HashSet<&str> = items.iter().map(|c| c.id.as_str()).collect();
        self.deaths.retain(|id, _| existing.contains(id.as_str()));
        self.looping.retain(|id| existing.contains(id.as_str()));
        self.health = items
            .iter()
            .filter(|c| c.health != Health::None)
            .map(|c| (c.id.clone(), c.health))
            .collect();
    }
    pub fn alert(
        &mut self,
        event: DockerEvent,
        project: Option<String>,
        now: DateTime<Local>,
        cfg: &crate::config::Alerts,
    ) -> Option<Alert> {
        use DockerEvent::*;
        let stamp = now.timestamp();
        self.expected.retain(|_, t| stamp - *t < 60);
        self.alerts.retain(|_, t| stamp - *t < 30);
        let (kind, id, name, key, code) = match event {
            ContainerOom { id, name } => (AlertKind::Oom, id, name, Key::AlertOom, None),
            ContainerDied {
                id,
                name,
                exit_code,
            } if self.expected.remove(&id).is_none() => {
                if cfg.restart_loop_count > 0 {
                    let times = self.deaths.entry(id.clone()).or_default();
                    times.push_back(stamp);
                    while times
                        .front()
                        .is_some_and(|&t| stamp - t >= cfg.restart_loop_window_secs)
                    {
                        times.pop_front();
                    }
                    let count = times.len();
                    if count >= cfg.restart_loop_count as usize {
                        if self.looping.insert(id.clone()) {
                            let min = (cfg.restart_loop_window_secs / 60).max(1);
                            self.history(
                                now,
                                crate::history::Kind::Alert,
                                Key::AlertRestartLoop,
                                vec![
                                    ("name".into(), name.clone()),
                                    ("n".into(), count.to_string()),
                                    ("min".into(), min.to_string()),
                                ],
                            );
                            self.unseen += 1;
                            return Some(Alert {
                                kind: AlertKind::RestartLoop,
                                id,
                                name,
                                project,
                                exit_code,
                                count: Some(count),
                                window_secs: cfg.restart_loop_window_secs,
                            });
                        }
                        return None;
                    }
                }
                (AlertKind::Died, id, name, Key::AlertDied, exit_code)
            }
            HealthChanged { id, name, health } => {
                let old = self.health.insert(id.clone(), health);
                match health {
                    Health::Unhealthy => {
                        (AlertKind::Unhealthy, id, name, Key::AlertUnhealthy, None)
                    }
                    Health::Healthy if old == Some(Health::Unhealthy) => {
                        (AlertKind::Recovered, id, name, Key::AlertRecovered, None)
                    }
                    _ => return None,
                }
            }
            _ => return None,
        };
        let code_str = code.map_or("?".into(), |v| v.to_string());
        self.history(
            now,
            crate::history::Kind::Alert,
            key,
            vec![("name".into(), name.clone()), ("code".into(), code_str)],
        );
        self.unseen += 1;
        if let std::collections::hash_map::Entry::Vacant(entry) =
            self.alerts.entry((id.clone(), crate::i18n::en::get(key)))
        {
            entry.insert(stamp);
            Some(Alert {
                kind,
                id,
                name,
                project,
                exit_code: code,
                count: None,
                window_secs: cfg.restart_loop_window_secs,
            })
        } else {
            None
        }
    }
}
impl AppState {
    pub fn request(&self, op: Op) -> Result<Request, String> {
        let lang = self.config.general.language;
        let msg = |k| tr(lang, k).to_owned();
        if self.retry.is_some() {
            return Err(msg(Key::ToastDisconnected));
        }
        let target = self
            .tree
            .selected
            .clone()
            .ok_or_else(|| msg(Key::ToastSelectContainer))?;
        let req = match &target {
            TreeSel::Project(ProjectKey::Compose(name)) => {
                if matches!(op, Op::Kill | Op::Remove | Op::Recreate) {
                    return Err(msg(Key::ToastSelectContainer));
                }
                let p = self
                    .tree
                    .project(&ProjectKey::Compose(name.clone()))
                    .ok_or_else(|| msg(Key::ToastSelectProject))?;
                if !self.ops.docker {
                    return Err(msg(Key::ToastDockerCliMissing));
                }
                if self.ops.compose.is_none() {
                    return Err(msg(Key::ToastComposeUnavailable));
                }
                if !p.files_ok {
                    return Err(trf(
                        lang,
                        Key::ToastFilesMissing,
                        &[(
                            "path",
                            &p.missing
                                .first()
                                .or(p.working_dir.as_ref())
                                .map_or_else(|| name.clone(), |p| p.display().to_string()),
                        )],
                    ));
                }
                if p.ghost && !matches!(op, Op::Up | Op::Build) {
                    return Err(msg(Key::ToastGhostOnlyUp));
                }
                Request {
                    target: target.clone(),
                    op,
                    service: None,
                    name: name.clone(),
                    project: Some(p.key.clone()),
                    ids: p.containers.clone(),
                    dir: p.working_dir.clone(),
                    files: p.config_files.clone(),
                }
            }
            TreeSel::Project(_) => return Err(msg(Key::ToastSelectProject)),
            TreeSel::Container(id) => {
                if matches!(op, Op::Up | Op::Down | Op::Pull | Op::Build) {
                    return Err(msg(Key::ToastSelectProject));
                }
                let c = self
                    .tree
                    .items
                    .get(id)
                    .ok_or_else(|| msg(Key::ToastContainerGone))?;
                if op == Op::Recreate {
                    return self.service_request(id, Op::Recreate);
                }
                if op == Op::Kill && c.state != ContainerState::Running {
                    return Err(msg(Key::ToastNotRunning));
                }
                Request {
                    target: target.clone(),
                    op,
                    service: None,
                    name: c.name.clone(),
                    project: c
                        .compose
                        .as_ref()
                        .map(|m| ProjectKey::Compose(m.project.clone())),
                    ids: vec![id.clone()],
                    dir: None,
                    files: vec![],
                }
            }
        };
        self.available(&req)?;
        Ok(req)
    }
    fn available(&self, req: &Request) -> Result<(), String> {
        if self
            .ops
            .running()
            .any(|j| j.req.conflicts(&req.target, req.project.as_ref()))
        {
            Err(trf(
                self.config.general.language,
                Key::JobBusy,
                &[("name", &req.name)],
            ))
        } else {
            Ok(())
        }
    }
    pub fn service_request(&self, id: &str, op: Op) -> Result<Request, String> {
        let lang = self.config.general.language;
        let msg = |k| tr(lang, k).to_owned();
        if self.retry.is_some() {
            return Err(msg(Key::ToastDisconnected));
        }
        let c = self
            .tree
            .items
            .get(id)
            .ok_or_else(|| msg(Key::ToastContainerGone))?;
        let meta = c
            .compose
            .as_ref()
            .filter(|m| !m.oneoff && !m.service.is_empty())
            .ok_or_else(|| msg(Key::ToastSelectComposeContainer))?;
        if !self.ops.docker {
            return Err(msg(Key::ToastDockerCliMissing));
        }
        if self.ops.compose.is_none() {
            return Err(msg(Key::ToastComposeUnavailable));
        }
        let p = self
            .tree
            .parent(id)
            .ok_or_else(|| msg(Key::ToastSelectComposeContainer))?;
        if !p.files_ok {
            return Err(trf(
                lang,
                Key::ToastFilesMissing,
                &[(
                    "path",
                    &p.missing
                        .first()
                        .or(p.working_dir.as_ref())
                        .map_or_else(|| meta.project.clone(), |p| p.display().to_string()),
                )],
            ));
        }
        let req = Request {
            target: TreeSel::Project(p.key.clone()),
            name: meta.project.clone(),
            project: Some(p.key.clone()),
            ids: p
                .containers
                .iter()
                .filter(|cid| {
                    self.tree
                        .items
                        .get(*cid)
                        .and_then(|item| item.compose.as_ref())
                        .is_some_and(|m| m.service == meta.service)
                })
                .cloned()
                .collect(),
            dir: p.working_dir.clone(),
            files: p.config_files.clone(),
            op,
            service: Some(meta.service.clone()),
        };
        self.available(&req)?;
        Ok(req)
    }

    pub fn propose_service(&mut self, op: Op) -> Vec<Effect> {
        let res = match &self.tree.selected {
            Some(TreeSel::Container(id)) => self.service_request(id, op),
            _ => Err(tr(
                self.config.general.language,
                Key::ToastSelectComposeContainer,
            )
            .into()),
        };
        match res {
            Ok(req) => {
                self.modal = Some(Modal::Confirm {
                    request: Some(req),
                    cancel: false,
                });
            }
            Err(e) => self.notify(e, 4),
        }
        vec![]
    }

    pub fn propose(&mut self, op: Op) -> Vec<Effect> {
        match self.request(op) {
            Ok(req) if op == Op::Start && matches!(req.target, TreeSel::Container(_)) => {
                return self.start(req);
            }
            Ok(req) => {
                self.modal = Some(Modal::Confirm {
                    request: Some(req),
                    cancel: matches!(
                        op,
                        Op::Kill | Op::Down | Op::Remove | Op::Recreate | Op::Build
                    ),
                })
            }
            Err(e) => self.notify(e, 4),
        }
        vec![]
    }
    fn start(&mut self, req: Request) -> Vec<Effect> {
        if let Err(e) = self.available(&req) {
            self.notify(e, 4);
            return vec![];
        }
        if self.retry.is_some() {
            self.notify(
                tr(self.config.general.language, Key::ToastDisconnected).into(),
                4,
            );
            return vec![];
        }
        if matches!(req.op, Op::Stop | Op::Restart | Op::Kill | Op::Down) {
            for id in &req.ids {
                self.ops.expected.insert(id.clone(), self.now.timestamp());
            }
        }
        self.ops.sequence += 1;
        let id = self.ops.sequence;
        self.ops.jobs.push_front(Job {
            id,
            req: req.clone(),
            status: Status::Running,
            started: self.now,
            duration: None,
            output: VecDeque::new(),
            unread: false,
        });
        while self.ops.jobs.len() > 50 {
            if let Some(i) = self
                .ops
                .jobs
                .iter()
                .rposition(|j| j.status != Status::Running)
            {
                self.ops.jobs.remove(i);
            } else {
                break;
            }
        }
        vec![Effect::Job(id, req)]
    }
    pub fn job_msg(&mut self, msg: JobMsg) -> Vec<Effect> {
        let id = match &msg {
            JobMsg::Output(id, ..) | JobMsg::Finished(id, _) => *id,
        };
        let Some(job) = self
            .ops
            .jobs
            .iter_mut()
            .find(|j| j.id == id && j.status == Status::Running)
        else {
            return vec![];
        };
        self.dirty = true;
        match msg {
            JobMsg::Output(_, line, err) => {
                job.output.push_back((line, err));
                if job.output.len() > 5000 {
                    job.output.pop_front();
                }
                vec![]
            }
            JobMsg::Finished(_, status) => {
                let l = self.config.general.language;
                let dur = (self.now - job.started).num_milliseconds().max(0) as f64 / 1000.;
                let op_key = job.req.op.key();
                let op = tr(l, op_key);
                let name = &job.req.name;
                let dur_str = format!("{dur:.1}s");
                let (text, hist_key, hist_args) = match &status {
                    Status::Succeeded => (
                        format!(
                            "✔ {}",
                            trf(
                                l,
                                Key::JobDone,
                                &[("op", op), ("name", name), ("dur", &dur_str)]
                            )
                        ),
                        Key::HistJobDone,
                        vec![
                            ("op_key".into(), op_key.name().into()),
                            ("name".into(), name.clone()),
                            ("dur".into(), dur_str),
                        ],
                    ),
                    Status::Cancelled => (
                        format!("– {op} {name} · {}", tr(l, Key::JobCancelled)),
                        Key::HistJobCancelled,
                        vec![
                            ("op_key".into(), op_key.name().into()),
                            ("name".into(), name.clone()),
                        ],
                    ),
                    Status::Failed(err) => {
                        job.unread = !matches!(self.modal, Some(Modal::Jobs { .. }));
                        job.output.push_back((err.clone(), true));
                        if job.output.len() > 5000 {
                            job.output.pop_front();
                        }
                        (
                            format!(
                                "✖ {}",
                                trf(l, Key::JobFail, &[("op", op), ("name", name), ("err", err)])
                            ),
                            Key::HistJobFail,
                            vec![
                                ("op_key".into(), op_key.name().into()),
                                ("name".into(), name.clone()),
                                ("err".into(), err.clone()),
                            ],
                        )
                    }
                    Status::Running => return vec![],
                };
                let ok = status == Status::Succeeded;
                if !ok {
                    for id in &job.req.ids {
                        self.ops.expected.remove(id);
                    }
                }
                job.status = status;
                job.duration = Some(dur);
                self.ops
                    .history(self.now, crate::history::Kind::Job, hist_key, hist_args);
                self.notify(text, if ok { 3 } else { 8 });
                vec![Effect::Refresh]
            }
        }
    }
    pub fn modal_key(&mut self, code: KeyCode) -> Vec<Effect> {
        use KeyCode::*;
        let Some(mut modal) = self.modal.take() else {
            return vec![];
        };
        if code == Esc
            && !matches!(
                modal,
                Modal::Roots { add: Some(_), .. }
                    | Modal::Roots {
                        confirm_remove: true,
                        ..
                    }
                    | Modal::UpdatePrompt {
                        installing: true,
                        ..
                    }
                    | Modal::ComposePrompt {
                        installing: true,
                        ..
                    }
            )
        {
            return vec![];
        }
        if code == Char('q')
            && !matches!(
                modal,
                Modal::Save(_)
                    | Modal::Roots { add: Some(_), .. }
                    | Modal::UpdatePrompt {
                        installing: true,
                        ..
                    }
                    | Modal::ComposePrompt {
                        installing: true,
                        ..
                    }
            )
        {
            return vec![];
        }
        match &mut modal {
            Modal::Settings(index) => return self.settings_key(*index, code),
            Modal::Reset(cancel) => match code {
                Tab | Left | Right => *cancel = !*cancel,
                Char('n') => return vec![],
                Enter if *cancel => return vec![],
                Enter | Char('y') => return self.change(17, 1),
                _ => {}
            },
            Modal::Help(offset) => match code {
                Char('?') | F(1) => return vec![],
                Char('j') | Down => {
                    *offset = (*offset + 1).min(crate::ui::help_lines(self).len().saturating_sub(1))
                }
                Char('k') | Up => *offset = offset.saturating_sub(1),
                _ => {}
            },

            Modal::Save(_) => {
                if let Modal::Save(form) = modal {
                    return self.save_key(form, code);
                }
            }
            Modal::Confirm { request, cancel } => match code {
                Char('n') => return vec![],
                Tab | Left | Right => *cancel = !*cancel,
                Enter if *cancel => return vec![],
                Enter | Char('y') => {
                    return match request.take() {
                        Some(req) => self.start(req),
                        None => vec![Effect::Exit],
                    };
                }
                _ => {}
            },
            Modal::History { offset, filter } => {
                let count = self
                    .ops
                    .history
                    .iter()
                    .filter(|e| filter.matches(e))
                    .count();
                match code {
                    Char('f') => {
                        *filter = filter.next();
                        *offset = 0;
                    }
                    Char('j') | Down => *offset = (*offset + 1).min(count.saturating_sub(1)),
                    Char('k') | Up => *offset = offset.saturating_sub(1),
                    Home | Char('g') => *offset = 0,
                    End | Char('G') => *offset = count.saturating_sub(1),
                    _ => {}
                }
            }
            Modal::Jobs { index, offset } => match code {
                Char('j') | Down => {
                    *index = (*index + 1).min(self.ops.jobs.len().saturating_sub(1));
                    *offset = 0
                }
                Char('k') | Up => {
                    *index = index.saturating_sub(1);
                    *offset = 0
                }
                PageUp => {
                    *offset =
                        (*offset + 10).min(self.ops.jobs.get(*index).map_or(0, |j| j.output.len()))
                }
                PageDown => *offset = offset.saturating_sub(10),
                Char('c') => {
                    if let Some(j) = self.ops.jobs.get(*index)
                        && j.status == Status::Running
                        && matches!(j.req.target, TreeSel::Project(_))
                    {
                        let id = j.id;
                        self.modal = Some(modal);
                        return vec![Effect::Cancel(id)];
                    }
                }
                _ => {}
            },
            Modal::EditError { req, text, scroll } => match code {
                Char('e') => return vec![Effect::Editor(req.clone())],
                Char('j') | Down => {
                    *scroll = (*scroll + 1).min(text.lines().count().saturating_sub(1))
                }
                Char('k') | Up => *scroll = scroll.saturating_sub(1),
                _ => {}
            },
            Modal::Deploy {
                req,
                diff,
                reveal,
                scroll,
                ..
            } => match code {
                Char('y') | Enter => return self.start(req.clone()),
                Char('e') => return vec![Effect::Editor(req.clone())],
                Char('v') => *reveal = !*reveal,
                Char('j') | Down => {
                    let max = diff.as_ref().map_or(0, |d| d.len().saturating_sub(1));
                    *scroll = (*scroll + 1).min(max);
                }
                Char('k') | Up => *scroll = scroll.saturating_sub(1),
                PageDown => {
                    let max = diff.as_ref().map_or(0, |d| d.len().saturating_sub(1));
                    *scroll = (*scroll + 10).min(max);
                }
                PageUp => *scroll = scroll.saturating_sub(10),
                _ => {}
            },
            Modal::Roots {
                index,
                add,
                confirm_remove,
            } => {
                if let Some(edit) = add {
                    match code {
                        Esc => *add = None,
                        Enter => {
                            let text = edit.text.trim().to_owned();
                            if !text.is_empty() {
                                self.modal = Some(modal);
                                return vec![Effect::CheckRoot(text)];
                            }
                            *add = None;
                        }
                        other => edit.key(other),
                    }
                } else if *confirm_remove {
                    match code {
                        Char('y') | Enter => {
                            if *index < self.config.general.stack_roots.len() {
                                self.config.general.stack_roots.remove(*index);
                                *index = (*index)
                                    .min(self.config.general.stack_roots.len().saturating_sub(1));
                                *confirm_remove = false;
                                let roots = self.config.general.stack_roots.clone();
                                self.modal = Some(modal);
                                return vec![Effect::Save, Effect::Roots(roots)];
                            }
                            *confirm_remove = false;
                        }
                        Char('n') | Esc => *confirm_remove = false,
                        _ => {}
                    }
                } else {
                    match code {
                        Char('a') => *add = Some(crate::input::edit::Edit::default()),
                        Char('x') if *index < self.config.general.stack_roots.len() => {
                            *confirm_remove = true;
                        }
                        Char('j') | Down => {
                            *index = (*index + 1)
                                .min(self.config.general.stack_roots.len().saturating_sub(1));
                        }
                        Char('k') | Up => *index = index.saturating_sub(1),
                        _ => {}
                    }
                }
            }
            Modal::UpdatePrompt {
                tag,
                cancel,
                installing,
                ..
            } => {
                if *installing {
                    self.modal = Some(modal);
                    return vec![];
                }
                match code {
                    Char('n') => return vec![],
                    Tab | Left | Right => *cancel = !*cancel,
                    Enter if *cancel => return vec![],
                    Enter | Char('y') => {
                        *installing = true;
                        let target_tag = tag.clone();
                        self.modal = Some(modal);
                        return vec![Effect::InstallRelease(target_tag)];
                    }
                    _ => {}
                }
            }
            Modal::ComposePrompt { cancel, installing } => {
                if *installing {
                    self.modal = Some(modal);
                    return vec![];
                }
                match code {
                    Char('n') => return vec![],
                    Tab | Left | Right => *cancel = !*cancel,
                    Enter if *cancel => return vec![],
                    Enter | Char('y') => {
                        *installing = true;
                        self.modal = Some(modal);
                        return vec![Effect::InstallCompose];
                    }
                    _ => {}
                }
            }
            Modal::Versions {
                loading,
                releases,
                index,
                error,
            } => match code {
                Char('r') if !*loading => {
                    *loading = true;
                    *error = None;
                    self.modal = Some(modal);
                    return vec![Effect::FetchReleases];
                }
                Char('j') | Down if !releases.is_empty() => {
                    *index = (*index + 1).min(releases.len().saturating_sub(1));
                }
                Char('k') | Up => *index = index.saturating_sub(1),
                Enter if !*loading => {
                    if let Some(rel) = releases.get(*index) {
                        self.modal = Some(Modal::UpdatePrompt {
                            tag: rel.tag_name.clone(),
                            is_switch: true,
                            cancel: false,
                            installing: false,
                        });
                        return vec![];
                    }
                }
                _ => {}
            },
        }
        self.modal = Some(modal);
        vec![]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn alerts() {
        let mut ops = Operations::default();
        let cfg = crate::config::Alerts {
            restart_loop_count: 0,
            restart_loop_window_secs: 300,
            command: vec![],
        };
        let now = DateTime::UNIX_EPOCH.with_timezone(&Local);
        let die = || DockerEvent::ContainerDied {
            id: "a".into(),
            name: "test".into(),
            exit_code: Some(2),
        };
        let alert = |ops: &mut Operations, seconds| {
            ops.alert(die(), None, now + chrono::Duration::seconds(seconds), &cfg)
        };
        ops.expected.insert("a".into(), 0);
        assert!(alert(&mut ops, 59).is_none());
        ops.expected.insert("a".into(), 0);
        assert!(alert(&mut ops, 60).is_some());
        assert!(alert(&mut ops, 89).is_none());
        assert!(alert(&mut ops, 90).is_some());
        assert_eq!(ops.history.len(), 3)
    }

    #[test]
    fn restart_loop_detection() {
        let mut ops = Operations::default();
        let cfg = crate::config::Alerts {
            restart_loop_count: 3,
            restart_loop_window_secs: 300,
            command: vec![],
        };
        let now = DateTime::UNIX_EPOCH.with_timezone(&Local);
        let die = || DockerEvent::ContainerDied {
            id: "c1".into(),
            name: "crasher".into(),
            exit_code: Some(1),
        };
        // Expected stop is ignored
        ops.expected.insert("c1".into(), 0);
        assert!(
            ops.alert(die(), None, now + chrono::Duration::seconds(1), &cfg)
                .is_none()
        );
        assert_eq!(ops.loop_count("c1"), None);

        // 1st and 2nd unexpected dies -> individual Died alerts
        let a1 = ops.alert(die(), None, now + chrono::Duration::seconds(10), &cfg);
        assert_eq!(a1.map(|a| a.kind), Some(AlertKind::Died));
        let a2 = ops.alert(die(), None, now + chrono::Duration::seconds(50), &cfg);
        assert_eq!(a2.map(|a| a.kind), Some(AlertKind::Died));
        assert_eq!(ops.loop_count("c1"), None);

        // 3rd die -> RestartLoop alert
        let a3 = ops.alert(die(), None, now + chrono::Duration::seconds(100), &cfg);
        assert_eq!(a3.as_ref().map(|a| a.kind), Some(AlertKind::RestartLoop));
        assert_eq!(a3.and_then(|a| a.count), Some(3));
        assert_eq!(ops.loop_count("c1"), Some(3));

        // 4th die while looping -> suppressed (no alert, no history)
        let hist_before = ops.history.len();
        assert!(
            ops.alert(die(), None, now + chrono::Duration::seconds(150), &cfg)
                .is_none()
        );
        assert_eq!(ops.history.len(), hist_before);
        assert_eq!(ops.loop_count("c1"), Some(4));

        // After window elapses without new dies -> cleared
        ops.expire_loops(now + chrono::Duration::seconds(460), 300);
        assert_eq!(ops.loop_count("c1"), None);
    }

    #[test]
    fn hook_env_and_throttle() {
        let alert = Alert {
            kind: AlertKind::RestartLoop,
            id: "cid123".into(),
            name: "web".into(),
            project: Some("demo".into()),
            exit_code: Some(137),
            count: Some(3),
            window_secs: 300,
        };
        let envs = hook_env(&alert, crate::i18n::Lang::En);
        let map: HashMap<_, _> = envs.into_iter().collect();
        assert_eq!(map["DCM_EVENT"], "restart_loop");
        assert_eq!(map["DCM_CONTAINER"], "web");
        assert_eq!(map["DCM_CONTAINER_ID"], "cid123");
        assert_eq!(map["DCM_PROJECT"], "demo");
        assert_eq!(map["DCM_EXIT_CODE"], "137");
        assert_eq!(map["DCM_COUNT"], "3");
        assert!(map["DCM_MESSAGE"].contains("web"));

        let mut s = AppState::default();
        let now = DateTime::UNIX_EPOCH.with_timezone(&Local);
        s.now = now;
        update(&mut s, Msg::HookFailed("exit 1".into()));
        assert!(s.toast.is_some());
        s.toast = None;
        s.now = now + chrono::Duration::seconds(59);
        update(&mut s, Msg::HookFailed("exit 1".into()));
        assert!(s.toast.is_none());
        s.now = now + chrono::Duration::seconds(60);
        update(&mut s, Msg::HookFailed("exit 1".into()));
        assert!(s.toast.is_some());
    }

    #[test]
    fn service_request_validation_and_args() {
        let mut s = AppState::default();
        s.ops.docker = true;
        s.ops.compose = Some("5.8.1".into());
        let make_c = |id: &str, compose: Option<ComposeMeta>| ContainerInfo {
            id: id.into(),
            name: id.into(),
            image: "alpine".into(),
            state: ContainerState::Running,
            status_text: "Up".into(),
            health: Health::None,
            created: 1,
            ports: vec![],
            compose,
            tty: None,
        };
        let regular = ComposeMeta {
            project: "demo".into(),
            service: "web".into(),
            working_dir: Some("/demo".into()),
            config_files: vec!["/demo/compose.yml".into()],
            container_number: Some(1),
            oneoff: false,
        };
        let oneoff = ComposeMeta {
            oneoff: true,
            ..regular.clone()
        };
        let items = vec![
            make_c("c_reg", Some(regular)),
            make_c("c_oneoff", Some(oneoff)),
            make_c("c_alone", None),
        ];
        let mut projects = group::group(&items, &[], &group::Local);
        for p in &mut projects {
            p.files_ok = true;
        }
        s.tree.refresh(items, projects, &s.config);

        assert!(s.service_request("c_alone", Op::Up).is_err());
        assert!(s.service_request("c_oneoff", Op::Up).is_err());

        let up = s.service_request("c_reg", Op::Up).unwrap();
        assert_eq!(up.service.as_deref(), Some("web"));
        let mut up_cmd =
            crate::compose::command(&up.name, up.dir.as_deref().unwrap(), &up.files, up.op, None);
        up_cmd.arg("--").arg(up.service.as_deref().unwrap());
        let args: Vec<_> = up_cmd
            .as_std()
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert!(args.ends_with(&["up".into(), "-d".into(), "--".into(), "web".into()]));

        let pull = s.service_request("c_reg", Op::Pull).unwrap();
        let mut pull_cmd = crate::compose::command(
            &pull.name,
            pull.dir.as_deref().unwrap(),
            &pull.files,
            pull.op,
            None,
        );
        pull_cmd.arg("--").arg(pull.service.as_deref().unwrap());
        let pull_args: Vec<_> = pull_cmd
            .as_std()
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert!(pull_args.ends_with(&["pull".into(), "--".into(), "web".into()]));

        // Running project job conflicts with service request
        s.ops.jobs.push_front(Job {
            id: 1,
            req: up.clone(),
            status: Status::Running,
            started: Local::now(),
            duration: None,
            output: VecDeque::new(),
            unread: false,
        });
        assert!(s.service_request("c_reg", Op::Pull).is_err());
    }
}

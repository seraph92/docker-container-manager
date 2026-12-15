use super::{tree::TreeSel, *};
use crate::jobs::{Job, JobMsg, Op, Request, Status};
use chrono::{DateTime, Local};
use std::collections::{HashMap, VecDeque};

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
}
#[derive(Default)]
pub struct Operations {
    pub jobs: VecDeque<Job>,
    pub history: VecDeque<crate::history::Entry>,
    pub history_dirty: bool,
    pub unseen: usize,
    pub docker: bool,
    pub compose: Option<String>,
    pub frame: usize,
    sequence: u64,
    expected: HashMap<String, i64>,
    alerts: HashMap<(String, &'static str), i64>,
    health: HashMap<String, Health>,
}
impl Operations {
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
        self.health = items
            .iter()
            .filter(|c| c.health != Health::None)
            .map(|c| (c.id.clone(), c.health))
            .collect();
    }
    pub fn alert(
        &mut self,
        event: DockerEvent,
        lang: crate::i18n::Lang,
        now: DateTime<Local>,
    ) -> Option<String> {
        use DockerEvent::*;
        let stamp = now.timestamp();
        self.expected.retain(|_, t| stamp - *t < 60);
        self.alerts.retain(|_, t| stamp - *t < 30);
        let (id, name, key, code) = match event {
            ContainerOom { id, name } => (id, name, Key::AlertOom, None),
            ContainerDied {
                id,
                name,
                exit_code,
            } if self.expected.remove(&id).is_none() => (id, name, Key::AlertDied, exit_code),
            HealthChanged { id, name, health } => {
                let old = self.health.insert(id.clone(), health);
                match health {
                    Health::Unhealthy => (id, name, Key::AlertUnhealthy, None),
                    Health::Healthy if old == Some(Health::Unhealthy) => {
                        (id, name, Key::AlertRecovered, None)
                    }
                    _ => return None,
                }
            }
            _ => return None,
        };
        let symbol = if matches!(key, Key::AlertRecovered) {
            "ℹ"
        } else {
            "⚠"
        };
        let code_str = code.map_or("?".into(), |v| v.to_string());
        let text = format!(
            "{symbol} {}",
            trf(lang, key, &[("name", &name), ("code", &code_str)])
        );
        self.history(
            now,
            crate::history::Kind::Alert,
            key,
            vec![("name".into(), name), ("code".into(), code_str)],
        );
        self.unseen += 1;
        if let std::collections::hash_map::Entry::Vacant(entry) =
            self.alerts.entry((id, crate::i18n::en::get(key)))
        {
            entry.insert(stamp);
            Some(text)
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
                    let meta = c
                        .compose
                        .as_ref()
                        .filter(|m| !m.oneoff && !m.service.is_empty())
                        .ok_or_else(|| msg(Key::ToastSelectProject))?;
                    let p = self
                        .tree
                        .parent(id)
                        .filter(|p| p.files_ok)
                        .ok_or_else(|| msg(Key::ToastSelectProject))?;
                    if self.ops.compose.is_none() {
                        return Err(msg(Key::ToastComposeUnavailable));
                    }
                    let req = Request {
                        target: TreeSel::Project(p.key.clone()),
                        name: meta.project.clone(),
                        project: Some(p.key.clone()),
                        ids: p
                            .containers
                            .iter()
                            .filter(|id| {
                                self.tree.items[*id]
                                    .compose
                                    .as_ref()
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
                    return Ok(req);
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
            )
        {
            return vec![];
        }
        if code == Char('q') && !matches!(modal, Modal::Save(_) | Modal::Roots { add: Some(_), .. })
        {
            return vec![];
        }
        match &mut modal {
            Modal::Settings(index) => return self.settings_key(*index, code),
            Modal::Reset(cancel) => match code {
                Tab | Left | Right => *cancel = !*cancel,
                Char('n') => return vec![],
                Enter if *cancel => return vec![],
                Enter | Char('y') => return self.change(14, 1),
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
        let now = DateTime::UNIX_EPOCH.with_timezone(&Local);
        let die = || DockerEvent::ContainerDied {
            id: "a".into(),
            name: "test".into(),
            exit_code: Some(2),
        };
        let alert = |ops: &mut Operations, seconds| {
            ops.alert(
                die(),
                crate::i18n::Lang::En,
                now + chrono::Duration::seconds(seconds),
            )
        };
        ops.expected.insert("a".into(), 0);
        assert!(alert(&mut ops, 59).is_none());
        ops.expected.insert("a".into(), 0);
        assert!(alert(&mut ops, 60).is_some());
        assert!(alert(&mut ops, 89).is_none());
        assert!(alert(&mut ops, 90).is_some());
        assert_eq!(ops.history.len(), 3)
    }
}

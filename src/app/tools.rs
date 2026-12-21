use super::*;
use crate::{docker::resources::*, input::edit::Edit, ui::hitmap::HitTarget};
use KeyCode::*;
use Kind::*;

// The launcher, mnemonic keys and mouse share the same command order.
pub const MENU: [(char, u8, Key); 15] = [
    ('i', 5, Key::Images),
    ('v', 6, Key::Volumes),
    ('n', 7, Key::Networks),
    ('e', 3, Key::MenuEdit),
    ('w', 4, Key::NewWeb),
    ('r', 8, Key::NewCache),
    ('t', 9, Key::MenuRange),
    ('x', 10, Key::MenuExec),
    ('u', 11, Key::MenuForget),
    ('d', 12, Key::MenuDelete),
    ('U', 13, Key::ActServiceUp),
    ('P', 14, Key::ActServicePull),
    ('V', 15, Key::MenuVersions),
    ('s', 2, Key::ActSettings),
    ('h', 1, Key::ActHelp),
];

#[derive(Default)]
pub struct Panel {
    pub login: Option<String>,
    pub confirm_login: bool,
    pub launcher: Option<usize>,
    pub removal: Option<(ProjectInfo, bool)>,
    pub menu: Option<tree::TreeSel>,
    pub kind: Option<Kind>,
    pub rows: Vec<Row>,
    pub index: usize,
    pub root: usize,
    pub operation: Option<String>,
    created_volume: Option<String>,
    pub field: Option<(Key, Edit)>,
    pub pending: Option<(Task, String)>,
    pub status: String,
    pub busy: bool,
    pub hub: u8,
}
impl Panel {
    pub fn open(&self) -> bool {
        self.launcher.is_some()
            || self.removal.is_some()
            || self.menu.is_some()
            || self.kind.is_some()
            || self.field.is_some()
    }
    fn run(&mut self, task: Task) -> Vec<Effect> {
        let Some(kind) = self.kind else { return vec![] };
        self.login = None;
        self.busy = true;
        self.status.clear();
        vec![Effect::Resource(kind, task)]
    }
}
impl AppState {
    pub fn resource_result(&mut self, result: Response<ResultData>) -> Vec<Effect> {
        let p = &mut self.tools;
        p.busy = false;
        self.dirty = true;
        let l = self.config.general.language;
        match result {
            Ok(ResultData::Rows(rows)) => {
                p.rows = rows;
                if p.hub == 2 {
                    p.status = tr(l, Key::TagsScope).into();
                }
                p.index = p
                    .created_volume
                    .take()
                    .and_then(|name| p.rows.iter().position(|r| r.name == name))
                    .unwrap_or(0)
            }
            Ok(ResultData::TagError(err)) => {
                p.hub = 0;
                p.status = tr(
                    l,
                    match err {
                        TagError::HubOnly => Key::TagsHubOnly,
                        TagError::Invalid => Key::TagsInvalid,
                    },
                )
                .into();
            }
            Ok(ResultData::CurlMissing) => {
                p.hub = 0;
                p.status = tr(l, Key::TagsCurlMissing).into();
            }
            Ok(ResultData::RegistryDenied(host)) => {
                p.operation = None;
                p.status = trf(l, Key::RegistryDenied, &[("host", &host)]);
                p.login = Some(host);
            }
            Ok(ResultData::LocalBuild) => p.status = tr(l, Key::LocalBuild).into(),
            Ok(ResultData::NoTag) => {
                p.operation = None;
                p.status = tr(l, Key::NoTag).into();
            }
            Ok(ResultData::NoDigest) => p.status = tr(l, Key::NoDigest).into(),
            Ok(ResultData::Updated(update)) => {
                p.status = tr(
                    l,
                    if update {
                        Key::UpdateFound
                    } else {
                        Key::CurrentImage
                    },
                )
                .into()
            }
            Ok(ResultData::InvalidVolume | ResultData::ExistingVolume) => {
                p.created_volume = None;
                p.operation = None;
                p.status = tr(
                    l,
                    if matches!(result, Ok(ResultData::InvalidVolume)) {
                        Key::InvalidVolume
                    } else {
                        Key::ExistingVolume
                    },
                )
                .into();
            }
            Ok(ResultData::Done) => {
                let name = p.operation.take().unwrap_or_default();
                self.ops.history(
                    self.now,
                    crate::history::Kind::Resource,
                    Key::HistResourceDone,
                    vec![("name".into(), name)],
                );
                p.hub = 0;
                return p.run(Task::List);
            }
            Err(e) => {
                p.created_volume = None;
                p.status = e.to_string();
                if let Some(name) = p.operation.take() {
                    self.ops.history(
                        self.now,
                        crate::history::Kind::Resource,
                        Key::HistResourceFail,
                        vec![("name".into(), name)],
                    );
                }
            }
        }
        vec![]
    }
    pub fn tool_mouse(&mut self, g: Gesture) -> Vec<Effect> {
        self.dirty = true;
        if self.tools.confirm_login
            || self.tools.busy
            || self.tools.field.is_some()
            || self.tools.pending.is_some()
        {
            return vec![];
        }
        if self.tools.launcher.is_some() {
            return match g {
                Gesture::Click(HitTarget::MenuItem(i), _) if i < MENU.len() => {
                    self.tools.launcher = Some(i);
                    self.tool_key(Enter)
                }
                Gesture::Click(HitTarget::ModalBackdrop, _) => self.tool_key(Esc),
                Gesture::Wheel(_, n) => self.tool_key(if n > 0 { Down } else { Up }),
                _ => vec![],
            };
        }
        match g {
            Gesture::Click(HitTarget::Footer(a), _) if self.tools.menu.is_some() => {
                if self.tools.menu.take() == self.tree.selected {
                    return self.action(a);
                }
            }
            Gesture::Click(HitTarget::ModalBackdrop, _) => self.tools.menu = None,
            Gesture::Click(HitTarget::JobRow(i), _) => self.tools.index = i,
            Gesture::Click(HitTarget::DetailTab(i), _) => return self.tool_key(F(i as u8 + 5)),
            Gesture::Wheel(_, n) => return self.tool_key(if n > 0 { Down } else { Up }),
            _ => {}
        }
        vec![]
    }
    pub fn tool_key(&mut self, key: KeyCode) -> Vec<Effect> {
        let l = self.config.general.language;
        let p = &mut self.tools;
        if let Some(index) = p.launcher {
            let number = match key {
                Esc | Char('m' | 'q') => {
                    p.launcher = None;
                    return vec![];
                }
                Up | Char('k') => {
                    p.launcher = Some((index + MENU.len() - 1) % MENU.len());
                    return vec![];
                }
                Down | Char('j') => {
                    p.launcher = Some((index + 1) % MENU.len());
                    return vec![];
                }
                Enter => MENU[index].1,
                F(n @ 1..=12) => n,
                Char(c) => {
                    let Some((_, n, _)) = MENU.iter().find(|(letter, _, _)| *letter == c) else {
                        return vec![];
                    };
                    *n
                }
                _ => return vec![],
            };
            p.launcher = None;
            return match number {
                1 => self.action(Action::Help),
                2 => self.action(Action::Settings),
                13 => self.action(Action::ServiceUp),
                14 => self.action(Action::ServicePull),
                15 => self.action(Action::Versions),
                n => self.tool_key(F(n)),
            };
        }
        if let Some((project, delete)) = p.removal.take() {
            if self.tree.project(&project.key) != Some(&project) || !project.ghost {
                self.notify(tr(l, Key::DownFirst).into(), 5);
                return vec![];
            }
            if key == Char('y') {
                return vec![Effect::Unregister(project, delete)];
            }
            return vec![];
        }
        if p.busy {
            return vec![];
        }
        if std::mem::take(&mut p.confirm_login) {
            if key == Char('y')
                && let Some(host) = &p.login
            {
                return vec![Effect::Login(host.clone())];
            }
            return vec![];
        }
        if p.menu.take().is_some() {
            return vec![];
        }
        if let Some((task, label)) = p.pending.take() {
            match key {
                Char('y') => {
                    if let Task::Volume(name) = &task {
                        p.created_volume = Some(name.clone());
                    }
                    p.operation = Some(label);
                    return p.run(task);
                }
                Esc | Char('n') => {}
                _ => p.pending = Some((task, label)),
            }
            return vec![];
        }
        if let Some((prompt, mut field)) = p.field.take() {
            match key {
                Esc => {}
                KeyCode::Tab | Up | Down if matches!(prompt, Key::NewWeb | Key::NewCache) => {
                    let count = self.config.general.stack_roots.len().max(1);
                    p.root = if key == Up {
                        (p.root + count - 1) % count
                    } else {
                        (p.root + 1) % count
                    };
                    p.field = Some((prompt, field))
                }
                Enter if !field.text.trim().is_empty() => {
                    let value = field.text.trim().to_owned();
                    match prompt {
                        Key::DeleteFile | Key::ForgetStack => {
                            if let Some(tree::TreeSel::Project(ProjectKey::Compose(name))) =
                                &self.tree.selected
                                && name == &value
                                && let Some(project) =
                                    self.tree.project(&ProjectKey::Compose(value.clone()))
                                && project.ghost
                                && project.config_files.len() == 1
                                && !self
                                    .ops
                                    .running()
                                    .any(|j| j.req.project.as_ref() == Some(&project.key))
                            {
                                p.removal =
                                    Some((project.clone(), matches!(prompt, Key::DeleteFile)))
                            } else {
                                self.notify(tr(l, Key::DownFirst).into(), 6)
                            }
                        }
                        Key::Period => {
                            if let Some(period) = parse_period(&value) {
                                let log = &mut self.logs;
                                log.period = period;
                                log.active = false;
                                log.last = None;
                                log.paused = None;
                                log.buf = Default::default();
                            } else {
                                self.notify(tr(l, Key::InvalidValue).into(), 4)
                            }
                        }
                        Key::Command => {
                            let args: Vec<String> =
                                value.split_whitespace().map(str::to_owned).collect();
                            if args.first().is_some_and(|a| {
                                crate::config::valid_candidate(a) && !a.starts_with('-')
                            }) {
                                let mut effects = self.action(Action::Shell);
                                if let Some(Effect::Shell(_, _, custom)) = effects.first_mut() {
                                    *custom = args
                                }
                                return effects;
                            }
                            self.notify(tr(l, Key::InvalidValue).into(), 4)
                        }
                        Key::NewWeb | Key::NewCache => {
                            if let Some(root) = self.config.general.stack_roots.get(p.root) {
                                if crate::stacks::valid_name(&value)
                                    && self
                                        .tree
                                        .project(&ProjectKey::Compose(value.clone()))
                                        .is_none()
                                {
                                    return vec![Effect::Create(
                                        root.clone(),
                                        value,
                                        matches!(prompt, Key::NewWeb),
                                    )];
                                }
                                self.notify(tr(l, Key::InvalidStack).into(), 5)
                            } else {
                                self.notify(tr(l, Key::NoRoot).into(), 6)
                            }
                        }
                        Key::HubSearch => {
                            p.hub = 1;
                            p.rows.clear();
                            return p.run(Task::Search(value));
                        }
                        Key::PullImage => {
                            p.pending = Some((
                                Task::Pull(value.clone()),
                                format!("{} {value}", tr(l, prompt)),
                            ))
                        }
                        Key::NewVolume => {
                            if !valid_volume(&value) {
                                p.status = tr(l, Key::InvalidVolume).into();
                            } else if p.rows.iter().any(|r| r.name == value) {
                                p.status = tr(l, Key::ExistingVolume).into();
                            } else {
                                p.pending = Some((
                                    Task::Volume(value.clone()),
                                    format!("{} {value}", tr(l, prompt)),
                                ))
                            }
                        }
                        Key::NewBridge => {
                            p.pending = Some((
                                Task::Bridge(value.clone()),
                                format!("{} {value}", tr(l, prompt)),
                            ))
                        }
                        Key::Attach | Key::Detach => {
                            if let Some(row) = p.rows.get(p.index) {
                                p.pending = Some((
                                    Task::Link(
                                        row.id.clone(),
                                        value.clone(),
                                        matches!(prompt, Key::Attach),
                                    ),
                                    format!("{} {value} ↔ {}", tr(l, prompt), row.name),
                                ))
                            }
                        }
                        _ => {}
                    }
                }
                code => {
                    field.key(code);
                    p.field = Some((prompt, field))
                }
            }
            return vec![];
        }
        if p.kind.is_some() {
            match key {
                Char('m') => {
                    *p = Panel::default();
                    return self.action(Action::Menu);
                }
                Char(c @ '1'..='3') => return self.tool_key(F(5 + c as u8 - b'1')),
                _ => {}
            }
        }
        let row = p.rows.get(p.index);
        match key {
            Esc | Char('q') => *p = Panel::default(),
            F(9) if p.kind.is_none() && self.detail.tab == super::Tab::Logs => {
                p.field = Some((Key::Period, Edit::default()))
            }
            F(9) if p.kind.is_none() => self.notify(tr(l, Key::NeedLogs).into(), 4),
            F(n @ 11..=12) if p.kind.is_none() => {
                p.field = Some((
                    if n == 11 {
                        Key::ForgetStack
                    } else {
                        Key::DeleteFile
                    },
                    Edit::default(),
                ))
            }
            F(10) if p.kind.is_none() => p.field = Some((Key::Command, Edit::default())),
            F(3) if p.kind.is_none() => match self.request(crate::jobs::Op::Up) {
                Ok(req) if !req.files.is_empty() => return vec![Effect::Editor(req)],
                Ok(_) => self.notify(tr(l, Key::EditFailed).into(), 5),
                Err(e) => self.notify(e, 5),
            },
            F(n @ (4 | 8)) if p.kind.is_none() => {
                p.field = Some((
                    if n == 4 { Key::NewWeb } else { Key::NewCache },
                    Edit::default(),
                ))
            }
            F(n @ 5..=7) => {
                *p = Panel {
                    kind: Some(match n {
                        5 => Images,
                        6 => Volumes,
                        _ => Networks,
                    }),
                    ..Default::default()
                };
                return p.run(Task::List);
            }
            Up | Char('k') => p.index = p.index.saturating_sub(1),
            Down | Char('j') => p.index = (p.index + 1).min(p.rows.len().saturating_sub(1)),
            Char('r') => {
                p.hub = 0;
                p.rows.clear();
                return p.run(Task::List);
            }
            Char('/') if p.kind == Some(Images) => {
                p.field = Some((Key::HubSearch, Edit::default()))
            }
            Enter if p.hub == 1 => {
                if let Some(row) = row {
                    let name = row.name.clone();
                    p.rows.clear();
                    p.hub = 2;
                    return p.run(Task::Tags(name));
                }
            }
            Enter | Char('p') if p.kind == Some(Images) => {
                p.field = Some((
                    Key::PullImage,
                    Edit::new(row.map(|r| r.name.clone()).unwrap_or_default()),
                ))
            }
            Char('l') if p.login.is_some() => p.confirm_login = true,
            _ if p.hub != 0 => {}
            Char('u') if p.kind == Some(Images) => {
                if let Some(row) = row {
                    return p.run(Task::Check(row.clone()));
                }
            }
            Char('n') if p.kind == Some(Volumes) => {
                p.field = Some((Key::NewVolume, Edit::default()))
            }
            Char('n') if p.kind == Some(Networks) => {
                p.field = Some((Key::NewBridge, Edit::default()))
            }
            Char(c @ ('+' | '-')) if p.kind == Some(Networks) && row.is_some() => {
                p.field = Some((
                    if c == '+' { Key::Attach } else { Key::Detach },
                    Edit::default(),
                ))
            }
            Char('d') => {
                if let Some(row) = row {
                    p.pending = Some((
                        Task::Delete(row.id.clone()),
                        format!("{} {} {}", tr(l, Key::DeleteResource), row.name, row.id),
                    ))
                }
            }
            Char('P') => {
                if let Some(kind) = p.kind {
                    p.pending = Some((
                        Task::Prune,
                        tr(
                            l,
                            match kind {
                                Images => Key::PruneImages,
                                Volumes => Key::PruneVolumes,
                                Networks => Key::PruneNetworks,
                            },
                        )
                        .into(),
                    ))
                }
            }
            _ => {}
        }
        vec![]
    }
}
fn parse_period(input: &str) -> Option<(Option<i64>, Option<i32>)> {
    let mut words = input.split_whitespace();
    let a = words.next()?.parse::<i32>().ok()?;
    let b = words.next()?.parse::<i32>().ok()?;
    if words.next().is_some() || a < 0 || b < 0 || (b != 0 && b <= a) {
        return None;
    }
    Some(((a != 0).then_some(a.into()), (b != 0).then_some(b)))
}
#[test]
fn periods() {
    assert_eq!(parse_period("0 0"), Some((None, None)));
    assert_eq!(parse_period("10 20"), Some((Some(10), Some(20))));
    assert_eq!(parse_period("2 1"), None);
}

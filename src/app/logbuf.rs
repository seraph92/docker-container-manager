use super::{tree::TreeSel, *};
use crate::{
    docker::logs::{Export, LogLine, LogMsg, Open},
    input::edit::Edit,
};
use chrono::Utc;
use std::collections::VecDeque;
use unicode_width::UnicodeWidthStr;

#[derive(Default)]
pub struct LogBuffer {
    pub lines: VecDeque<LogLine>,
    pub cap: usize,
    next: u64,
    pub query: String,
    pattern: Option<regex::Regex>,
    pub matches: VecDeque<u64>,
    pub current: Option<usize>,
}
pub fn ranges(text: &str, q: &str) -> Vec<std::ops::Range<usize>> {
    if q.is_empty() {
        return vec![];
    }
    if q.chars().any(char::is_uppercase) {
        return text.match_indices(q).map(|(i, _)| i..i + q.len()).collect();
    }
    let mut indices = vec![];
    let mut lower = String::new();
    for (i, c) in text.char_indices() {
        for ch in c.to_lowercase() {
            lower.push(ch);
            indices.resize(lower.len(), i)
        }
    }
    indices.push(text.len());
    lower
        .match_indices(q)
        .map(|(i, _)| indices[i]..indices[i + q.len()])
        .filter(|r| !r.is_empty())
        .collect()
}
impl LogBuffer {
    pub fn highlights(&self, text: &str) -> Vec<std::ops::Range<usize>> {
        match &self.pattern {
            Some(re) => re
                .find_iter(text)
                .filter(|m| !m.is_empty())
                .map(|m| m.range())
                .collect(),
            None => ranges(text, &self.query),
        }
    }
    pub fn push(&mut self, mut line: LogLine) {
        line.seq = self.next;
        self.next += 1;
        if !self.highlights(&line.plain).is_empty() {
            self.matches.push_back(line.seq)
        }
        self.lines.push_back(line);
        self.trim()
    }
    pub fn trim(&mut self) {
        while self.lines.len() > self.cap {
            if let Some(line) = self.lines.pop_front()
                && self.matches.front() == Some(&line.seq)
            {
                self.matches.pop_front();
                self.current = self.current.and_then(|i| i.checked_sub(1))
            }
        }
    }
    pub fn search(&mut self, q: String) {
        self.pattern = q
            .strip_prefix("re:")
            .and_then(|pattern| regex::Regex::new(pattern).ok());
        self.query = q;
        self.matches = self
            .lines
            .iter()
            .filter(|l| !self.highlights(&l.plain).is_empty())
            .map(|l| l.seq)
            .collect();
        self.current = None
    }
    pub fn first(&self) -> u64 {
        self.lines.front().map_or(self.next, |l| l.seq)
    }
}
#[derive(Default)]
pub struct Logs {
    pub id: Option<String>,
    pub session: u64,
    pub sources: Vec<(String, String)>,
    pub period: (Option<i64>, Option<i32>),
    pub active: bool,
    pub loading: bool,
    pub ended: bool,
    pub cutoff: Option<DateTime<Utc>>,
    pub last: Option<DateTime<Utc>>,
    pub retain: u8,
    pub buf: LogBuffer,
    pub paused: Option<u64>,
    pub added: usize,
    pub wrap: bool,
    pub timestamps: bool,
    pub horizontal: u16,
    pub edit: Option<Edit>,
    pub width: usize,
    pub height: usize,
}
impl Logs {
    pub fn line_height(&self, line: &LogLine) -> usize {
        if self.wrap {
            (line.plain.width() + 1 + if self.timestamps { 20 } else { 0 })
                .div_ceil(self.width.max(1))
                .max(1)
        } else {
            1
        }
    }
    pub fn bottom(&self) -> usize {
        let mut used = usize::from(self.ended);
        let mut start = self.buf.lines.len();
        for line in self.buf.lines.iter().rev() {
            used += self.line_height(line);
            if used > self.height && start < self.buf.lines.len() {
                break;
            }
            start -= 1;
        }
        start
    }
    pub fn top(&self) -> usize {
        self.paused.map_or_else(
            || self.bottom(),
            |seq| seq.saturating_sub(self.buf.first()) as usize,
        )
    }
    pub fn scroll(&mut self, delta: isize) {
        let i = self.top().saturating_add_signed(delta);
        if delta > 0 && i >= self.bottom() {
            self.follow()
        } else {
            self.paused = Some(self.buf.first() + i as u64)
        }
    }
    fn follow(&mut self) {
        self.paused = None;
        self.added = 0
    }
    fn jump(&mut self, reverse: bool) -> bool {
        let n = self.buf.matches.len();
        if n == 0 {
            return false;
        }
        let old = self.buf.current;
        let i = match old {
            Some(0) if reverse => n - 1,
            Some(i) if reverse => i - 1,
            Some(i) => (i + 1) % n,
            None if reverse => n - 1,
            None => 0,
        };
        self.buf.current = Some(i);
        let mut start = (self.buf.matches[i] - self.buf.first()) as usize;
        let mut rows = self.height / 2;
        while start > 0 {
            let h = self.line_height(&self.buf.lines[start - 1]);
            if h > rows {
                break;
            }
            rows -= h;
            start -= 1
        }
        self.paused = Some(self.buf.first() + start as u64);
        old.is_some() && if reverse { i + 1 == n } else { i == 0 }
    }
}
pub struct SaveForm {
    pub id: String,
    pub name: String,
    pub path: Edit,
    pub field: usize,
    pub full: bool,
    pub timestamps: bool,
    pub exists: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogAction {
    Top,
    Bottom,
    Toggle,
    Search,
    Next,
    Prev,
    Time,
    Wrap,
    Left,
    Right,
    Save,
    Clear,
    Scroll(isize),
}
impl AppState {
    pub fn sync_log(&mut self, inventory: bool, fx: &mut Vec<Effect>) {
        let log = &mut self.logs;
        let mut sources = vec![];
        let project_id;
        let target = match &self.tree.selected {
            Some(row @ TreeSel::Project(ProjectKey::Compose(name)))
                if self.detail.tab == Tab::Logs =>
            {
                sources = self
                    .tree
                    .ids(row)
                    .iter()
                    .filter_map(|id| {
                        self.tree
                            .items
                            .get(id)
                            .map(|c| (id.clone(), c.name.clone()))
                    })
                    .collect();
                project_id = format!("@{name}");
                Some(&project_id)
            }
            Some(TreeSel::Container(id)) if self.detail.tab == Tab::Logs => Some(id),
            _ => None,
        };
        let Some(id) = target else {
            if log.active {
                log.active = false;
                log.retain = 30;
                log.edit = None;
                fx.push(Effect::Log(None))
            }
            return;
        };
        let same = log.id.as_ref() == Some(id) && log.sources == sources;
        let restart = inventory
            && same
            && log.active
            && log.ended
            && log.period.1.is_none()
            && std::iter::once(id)
                .chain(sources.iter().map(|(id, _)| id))
                .any(|key| {
                    self.tree
                        .items
                        .get(key)
                        .is_some_and(|c| c.state == ContainerState::Running)
                });
        if same && log.active && !restart {
            return;
        }
        if !same {
            *log = Logs {
                id: Some(id.clone()),
                sources,
                session: log.session,
                wrap: self.config.logs.wrap,
                timestamps: self.config.logs.timestamps,
                ..Default::default()
            };
            log.buf.cap = self.config.logs.buffer_lines as usize;
        }
        if id.starts_with('@') && log.sources.is_empty() {
            log.session += 1;
            log.active = true;
            log.ended = true;
            fx.push(Effect::Log(None));
            return;
        }
        if restart {
            let marker = tr(self.config.general.language, Key::LogsReconnected);
            log.buf.push(LogLine::parse(
                &format!("── {marker} ──"),
                LogStream::Console,
            ))
        }
        log.buf.cap = self.config.logs.buffer_lines as usize;
        log.buf.trim();
        log.session += 1;
        log.active = true;
        log.ended = false;
        log.loading = true;
        log.cutoff = log.last;
        fx.push(Effect::Log(Some(Open {
            session: log.session,
            id: id.clone(),
            tail: if log.last.is_some() || log.period != (None, None) {
                None
            } else {
                Some(self.config.logs.tail_lines as u32)
            },
            since: log.last.map(|t| t.timestamp()).or(log.period.0),
            until: log.period.1,
            sources: log.sources.clone(),
        })));
    }
    pub fn receive_logs(&mut self, msg: LogMsg) {
        let l = self.config.general.language;
        let log = &mut self.logs;
        match msg {
            LogMsg::Lines(session, lines) if log.session == session && log.active => {
                log.loading = false;
                for line in lines {
                    if log.cutoff.is_some() && line.ts.is_some() && line.ts <= log.cutoff {
                        continue;
                    }
                    log.last = log.last.max(line.ts);
                    if log.paused.is_some() {
                        log.added += 1
                    }
                    log.buf.push(line);
                }
            }
            LogMsg::Ended(session, error) if log.session == session && log.active => {
                log.loading = false;
                log.ended = true;
                if let Some(e) = error {
                    self.notify(e, 8)
                }
            }
            LogMsg::Saved(result) => match result {
                Ok(p) => self.notify(
                    trf(l, Key::SaveDone, &[("path", &p.display().to_string())]),
                    3,
                ),
                Err(e) => self.notify(trf(l, Key::SaveFailed, &[("err", &e.to_string())]), 8),
            },
            LogMsg::Exists(path, exists) => {
                if let Some(Modal::Save(form)) = &mut self.modal
                    && form.path.text == path
                {
                    form.exists = exists
                }
            }
            _ => {}
        }
    }
    pub fn log_action(&mut self, a: LogAction) -> Vec<Effect> {
        use LogAction::*;
        let log = &mut self.logs;
        let l = self.config.general.language;
        match a {
            Scroll(delta) => log.scroll(delta),
            Top => log.paused = Some(log.buf.first()),
            Bottom => log.follow(),
            Toggle => {
                if log.paused.is_some() {
                    log.follow()
                } else {
                    log.paused = Some(log.buf.first() + log.bottom() as u64)
                }
            }
            Wrap => {
                log.wrap = !log.wrap;
                log.horizontal = 0
            }
            Time => log.timestamps = !log.timestamps,
            Left if !log.wrap => log.horizontal = log.horizontal.saturating_sub(8),
            Right if !log.wrap => log.horizontal = log.horizontal.saturating_add(8),
            Search => log.edit = Some(Edit::default()),
            Next | Prev => {
                if log.jump(a == Prev) {
                    self.notify(tr(l, Key::SearchWrapped).into(), 2)
                }
            }
            Clear => {
                log.buf.lines.clear();
                log.buf.search(String::new());
                log.follow();
                self.notify(tr(l, Key::LogsCleared).into(), 3)
            }
            Save => {
                if let Some(id) = &log.id
                    && let Some(name) = self
                        .tree
                        .items
                        .get(id)
                        .map(|c| c.name.as_str())
                        .or_else(|| id.strip_prefix('@'))
                {
                    let path = self
                        .config
                        .logs
                        .save_dir
                        .join(format!("{}-{}.log", name, self.now.format("%Y%m%d-%H%M%S")))
                        .display()
                        .to_string();
                    self.modal = Some(Modal::Save(SaveForm {
                        id: id.clone(),
                        name: name.into(),
                        path: Edit::new(path.clone()),
                        field: 0,
                        full: false,
                        timestamps: log.timestamps,
                        exists: false,
                    }));
                    return vec![Effect::CheckPath(path)];
                }
            }
            _ => {}
        }
        vec![]
    }
    pub fn save_key(&mut self, mut form: SaveForm, code: KeyCode) -> Vec<Effect> {
        use KeyCode::*;
        let mut fx = vec![];
        match code {
            Esc => return fx,
            Down | Tab => form.field = (form.field + 1) % 5,
            Up | BackTab => form.field = (form.field + 4) % 5,
            Char(' ') if form.field == 0 && !form.id.starts_with('@') => form.full = !form.full,
            Char(' ') if form.field == 2 => form.timestamps = !form.timestamps,
            Enter if form.field == 4 => return fx,
            Enter => {
                let buffer = (!form.full).then(|| {
                    self.logs
                        .buf
                        .lines
                        .iter()
                        .map(|line| line.saved(form.timestamps))
                        .collect()
                });
                return vec![Effect::Export(Export {
                    id: form.id,
                    path: form.path.text.into(),
                    timestamps: form.timestamps,
                    buffer,
                    overwrite: form.exists,
                })];
            }
            key if form.field == 1 => {
                form.path.key(key);
                form.exists = false;
                fx.push(Effect::CheckPath(form.path.text.clone()))
            }
            _ => {}
        }
        self.modal = Some(Modal::Save(form));
        fx
    }
    pub fn log_key(&mut self, k: ratatui::crossterm::event::KeyEvent) -> Option<Vec<Effect>> {
        use KeyCode::*;
        if let Some(edit) = &mut self.logs.edit {
            match k.code {
                Esc => self.logs.edit = None,
                Enter => {
                    let query = std::mem::take(&mut edit.text);
                    self.logs.edit = None;
                    if query.starts_with("re:") && regex::Regex::new(&query[3..]).is_err() {
                        self.notify(
                            tr(self.config.general.language, Key::InvalidValue).into(),
                            4,
                        );
                        return Some(vec![]);
                    }
                    self.logs.buf.search(query);
                    self.logs.jump(false);
                    self.toast = None;
                }
                code => edit.key(code),
            }
            return Some(vec![]);
        }
        let a = match k.code {
            Char('G') | End => LogAction::Bottom,
            Char('g') | Home => LogAction::Top,
            Char('f') if !k.modifiers.contains(KeyModifiers::CONTROL) => LogAction::Toggle,
            Char('/') => LogAction::Search,
            Char('n') => LogAction::Next,
            Char('N') => LogAction::Prev,
            Char('t') => LogAction::Time,
            Char('w') => LogAction::Wrap,
            Char('h') | Left => LogAction::Left,
            Char('l') | Right => LogAction::Right,
            Char('s') => LogAction::Save,
            Char('x') => LogAction::Clear,
            _ => {
                if let Some(Action::Move(n)) = keymap::list(k, self.logs.height) {
                    LogAction::Scroll(n)
                } else {
                    return None;
                }
            }
        };
        Some(self.log_action(a))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn search_eviction() {
        let mut b = LogBuffer {
            cap: 2,
            ..Default::default()
        };
        let push = |b: &mut LogBuffer, s: &str| b.push(LogLine::parse(s, LogStream::Stdout));
        push(&mut b, "ERR");
        push(&mut b, "err");
        b.search("err".into());
        assert_eq!(b.matches.len(), 2);
        b.current = Some(1);
        push(&mut b, "new");
        assert_eq!(b.current, Some(0));
        assert_eq!(b.first(), 1);
        b.search("ERR".into());
        assert!(b.matches.is_empty());
        assert_eq!(ranges("한글Err", "err")[0], 6..9)
    }
    #[test]
    fn wrap_height() {
        let log = Logs {
            width: 4,
            wrap: true,
            ..Default::default()
        };
        assert_eq!(
            log.line_height(&LogLine::parse("한글", LogStream::Stdout)),
            2
        )
    }
}
#[test]
fn regex_highlights() {
    let mut buffer = LogBuffer::default();
    buffer.search("re:오류[0-9]+".into());
    let line = "오류12 오류";
    let hits = buffer.highlights(line);
    assert_eq!(hits.len(), 1);
    assert_eq!(&line[hits[0].clone()], "오류12");
}

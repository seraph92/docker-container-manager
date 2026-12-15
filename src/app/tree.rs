use crate::{
    config::Config,
    docker::*,
    input::{edit::Edit, keymap::Action},
};
use chrono::{DateTime, Local};
use std::collections::{HashMap, HashSet};
#[derive(Debug, Clone, Eq, PartialEq)]
pub enum TreeSel {
    Project(ProjectKey),
    Container(ContainerId),
}
#[derive(Default)]
pub struct TreeState {
    pub stats: stats::Snapshot,
    pub items: HashMap<ContainerId, ContainerInfo>,
    pub projects: Vec<ProjectInfo>,
    pub rows: Vec<TreeSel>,
    pub selected: Option<TreeSel>,
    pub collapsed: HashSet<ProjectKey>,
    pub filter: Edit,
    pub editing: bool,
    pub offset: usize,
    pub height: usize,
    pub sorted_at: Option<DateTime<Local>>,
}

pub fn resort_due(
    now: DateTime<Local>,
    sorted_at: Option<DateTime<Local>>,
    last_input: Option<DateTime<Local>>,
) -> bool {
    let sort_ok = sorted_at.is_none_or(|t| (now - t).num_milliseconds() >= 5000);
    let input_ok = last_input.is_none_or(|t| (now - t).num_milliseconds() >= 2000);
    sort_ok && input_ok
}

#[test]
fn resort_due_boundaries() {
    use chrono::Duration;
    let now = Local::now();
    assert!(resort_due(now, None, None));
    assert!(!resort_due(
        now,
        Some(now - Duration::milliseconds(4900)),
        None
    ));
    assert!(resort_due(
        now,
        Some(now - Duration::milliseconds(5000)),
        None
    ));
    assert!(!resort_due(
        now,
        Some(now - Duration::milliseconds(5000)),
        Some(now - Duration::milliseconds(1900))
    ));
    assert!(resort_due(
        now,
        Some(now - Duration::milliseconds(5000)),
        Some(now - Duration::milliseconds(2000))
    ));
}
impl TreeState {
    pub fn ids<'a>(&'a self, row: &'a TreeSel) -> &'a [String] {
        match row {
            TreeSel::Project(k) => self.project(k).map_or(&[], |p| p.containers.as_slice()),
            TreeSel::Container(id) => std::slice::from_ref(id),
        }
    }
    pub fn totals<'a>(&self, ids: impl Iterator<Item = &'a String>) -> Option<(f64, u64)> {
        ids.filter_map(|id| self.stats.get(id))
            .map(|h| (h.latest.cpu_pct, h.latest.mem_used))
            .reduce(|a, b| (a.0 + b.0, a.1 + b.1))
    }

    pub fn project(&self, key: &ProjectKey) -> Option<&ProjectInfo> {
        self.projects.iter().find(|p| &p.key == key)
    }
    pub fn parent(&self, id: &str) -> Option<&ProjectInfo> {
        self.projects
            .iter()
            .find(|p| p.containers.iter().any(|c| c == id))
    }
    pub fn index(&self) -> usize {
        self.rows
            .iter()
            .position(|r| Some(r) == self.selected.as_ref())
            .unwrap_or_default()
    }
    pub fn refresh(&mut self, items: Vec<ContainerInfo>, projects: Vec<ProjectInfo>, cfg: &Config) {
        let old_index = self.index();
        self.items = items.into_iter().map(|c| (c.id.clone(), c)).collect();
        if let Some(TreeSel::Container(id)) = &self.selected
            && !self.items.contains_key(id)
        {
            self.selected = self.parent(id).map(|p| TreeSel::Project(p.key.clone()));
        }
        self.projects = projects;
        self.rebuild(cfg, old_index)
    }
    pub fn rebuild(&mut self, cfg: &Config, index: usize) {
        let q = self.filter.text.to_lowercase();
        self.rows.clear();
        let metric = |id: &str| {
            self.stats.get(id).map_or(0., |h| {
                if cfg.ui.sort == "cpu" {
                    h.latest.cpu_pct
                } else {
                    h.latest.mem_used as f64
                }
            })
        };
        let sorted = matches!(cfg.ui.sort.as_str(), "cpu" | "mem");
        let mut projects: Vec<_> = self.projects.iter().collect();
        if sorted {
            let total = |p: &ProjectInfo| p.containers.iter().map(|id| metric(id)).sum::<f64>();
            projects.sort_by(|a, b| {
                (a.key == ProjectKey::Standalone)
                    .cmp(&(b.key == ProjectKey::Standalone))
                    .then_with(|| total(b).total_cmp(&total(a)))
            });
        }
        for p in projects {
            let matches = match &p.key {
                ProjectKey::Compose(n) => n.to_lowercase().contains(&q),
                ProjectKey::Standalone => q.is_empty(),
            };
            let mut children: Vec<_> = p
                .containers
                .iter()
                .filter_map(|id| self.items.get(id))
                .filter(|c| {
                    let m = c.compose.as_ref();
                    (cfg.ui.show_oneoff || !m.is_some_and(|m| m.oneoff))
                        && (matches
                            || c.name.to_lowercase().contains(&q)
                            || m.is_some_and(|m| m.service.to_lowercase().contains(&q)))
                })
                .collect();
            if children.is_empty() && !(p.ghost && matches) {
                continue;
            }
            if cfg.ui.sort == "status" {
                children.sort_by_key(|c| c.state)
            } else if sorted {
                children.sort_by(|a, b| metric(&b.id).total_cmp(&metric(&a.id)))
            }
            self.rows.push(TreeSel::Project(p.key.clone()));
            if !self.collapsed.contains(&p.key) {
                self.rows.extend(
                    children
                        .into_iter()
                        .map(|c| TreeSel::Container(c.id.clone())),
                );
            }
        }
        if !self
            .selected
            .as_ref()
            .is_some_and(|s| self.rows.contains(s))
        {
            self.select(index)
        }
        self.follow()
    }
    pub fn follow(&mut self) {
        let i = self.index();
        let h = self.height.max(1);
        self.offset = self
            .offset
            .min(self.rows.len().saturating_sub(h))
            .clamp((i + 1).saturating_sub(h), i)
    }
    pub fn select(&mut self, i: usize) {
        self.selected = self
            .rows
            .get(i.min(self.rows.len().saturating_sub(1)))
            .cloned();
        self.follow()
    }
    pub fn act(&mut self, action: Action, cfg: &Config) {
        use Action::*;
        let i = self.index();
        match action {
            Move(n) => self.select(i.saturating_add_signed(n)),
            First => self.select(0),
            Last => self.select(usize::MAX),
            Expand | Collapse | Toggle => match self.selected.clone() {
                Some(TreeSel::Project(key)) => {
                    let closed = self.collapsed.contains(&key);
                    if action == Expand && !closed {
                        if matches!(self.rows.get(i + 1), Some(TreeSel::Container(_))) {
                            self.select(i + 1)
                        }
                    } else {
                        if action == Collapse || (action == Toggle && !closed) {
                            self.collapsed.insert(key);
                        } else {
                            self.collapsed.remove(&key);
                        }
                        self.rebuild(cfg, i)
                    }
                }
                Some(TreeSel::Container(id)) if action == Collapse => {
                    self.selected = self.parent(&id).map(|p| TreeSel::Project(p.key.clone()));
                    self.follow()
                }
                _ => {}
            },
            Filter => self.editing = true,
            Back => {
                self.editing = false;
                self.filter = Edit::default();
                self.rebuild(cfg, i)
            }
            _ => {}
        }
    }
}

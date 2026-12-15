use super::{AppState, tree::TreeSel};
use crate::i18n::Key;
#[derive(Default, Debug, PartialEq, Eq, Clone, Copy)]
pub enum Tab {
    #[default]
    Info,
    Logs,
    Stats,
    Procs,
    Yaml,
}
impl Tab {
    pub fn key(self) -> Key {
        match self {
            Self::Info => Key::TabInfo,
            Self::Logs => Key::TabLogs,
            Self::Stats => Key::TabStats,
            Self::Procs => Key::TabProcs,
            Self::Yaml => Key::TabYaml,
        }
    }
}
#[derive(Default)]
pub struct Detail {
    pub cache: std::collections::VecDeque<(String, Response<Box<ContainerDetail>>)>,
    pub top: Option<Response<ProcessTable>>,
    pub yaml: Option<Vec<YamlFile>>,
    pub reveal: bool,
    pub labels: bool,
    pub countdown: u8,
    pub width: usize,
    pub tab: Tab,
    pub focus: bool,
    pub zoom: bool,
    pub scroll: usize,
    pub height: usize,
}
impl AppState {
    pub fn tabs(&self) -> &'static [Tab] {
        use Tab::*;
        match self.tree.selected {
            Some(TreeSel::Container(_)) => &[Info, Logs, Stats, Procs],
            Some(TreeSel::Project(crate::docker::ProjectKey::Standalone)) => &[Info, Stats, Yaml],
            Some(TreeSel::Project(_)) => &[Info, Stats, Yaml, Logs],
            None => &[],
        }
    }
    pub fn switch(&mut self, tab: Tab) {
        if self.tabs().contains(&tab) {
            self.detail.tab = tab;
            self.detail.focus = true;
            self.detail.scroll = 0;
        }
    }
    pub fn cycle_tab(&mut self, n: isize) {
        let tabs = self.tabs();
        if let Some(i) = tabs.iter().position(|t| *t == self.detail.tab) {
            self.switch(tabs[(i as isize + n).rem_euclid(tabs.len() as isize) as usize])
        }
    }
}
use crate::docker::{
    ContainerDetail, ContainerState, ProcessTable, Response,
    detail::{Data, Fetch, YamlFile},
};
impl AppState {
    pub fn sync_detail(&mut self, changed: bool, inventory: bool, tick: bool) -> Option<Fetch> {
        if changed {
            self.detail.top = None;
            self.detail.yaml = None;
            self.detail.countdown = 0;
            self.detail.reveal = false;
            self.detail.labels = false;
        }
        match (&self.tree.selected, self.detail.tab) {
            (Some(TreeSel::Container(id)), Tab::Info) if changed || inventory => {
                Some(Fetch::Inspect(id.clone()))
            }
            (Some(TreeSel::Container(id)), Tab::Procs)
                if self.tree.items[id].state == ContainerState::Running =>
            {
                if tick {
                    self.detail.countdown = self.detail.countdown.saturating_sub(1)
                }
                if self.detail.countdown == 0 {
                    self.detail.countdown = 2;
                    Some(Fetch::Top(id.clone()))
                } else {
                    None
                }
            }
            (Some(TreeSel::Project(key)), Tab::Yaml) if changed => self
                .tree
                .project(key)
                .map(|p| Fetch::Yaml(key.clone(), p.config_files.clone())),
            _ => None,
        }
    }
    pub fn receive_detail(&mut self, data: Data) {
        match data {
            Data::Inspect(id, result) => {
                if let Ok(c) = &result
                    && let Some(item) = self.tree.items.get_mut(&id)
                {
                    item.tty = Some(c.tty)
                }
                self.detail.cache.retain(|(k, _)| k != &id);
                self.detail.cache.push_front((id, result));
                self.detail.cache.truncate(20);
            }
            Data::Top(id, result)
                if self.detail.tab == Tab::Procs
                    && self.tree.selected == Some(TreeSel::Container(id.clone())) =>
            {
                self.detail.top = Some(result)
            }
            Data::Yaml(key, files)
                if self.detail.tab == Tab::Yaml
                    && self.tree.selected == Some(TreeSel::Project(key.clone())) =>
            {
                self.detail.yaml = Some(files)
            }
            _ => {}
        }
    }
}

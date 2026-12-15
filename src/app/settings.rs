use super::*;
use crate::i18n::Lang;
#[derive(Default)]
pub struct Settings {
    pub original_shell: Vec<String>,
    pub original_editor: String,
    pub available_editors: Vec<String>,
    pub lang_changed: bool,
    pub reset: bool,
    pub result: Option<String>,
    pub config_path: PathBuf,
    pub log_path: PathBuf,
}
pub const FIELDS: [Key; 16] = [
    Key::SettingsLanguage,
    Key::SettingsMouse,
    Key::SettingsRefresh,
    Key::SettingsStats,
    Key::SettingsLogTail,
    Key::SettingsLogBuffer,
    Key::SettingsLogTs,
    Key::SettingsLogWrap,
    Key::SettingsLogAnsi,
    Key::SettingsShell,
    Key::SettingsPassTerm,
    Key::SettingsMask,
    Key::SettingsOneoff,
    Key::SettingsLoopCount,
    Key::SettingsLoopWindow,
    Key::SettingsEditor,
];
fn cycle<T: Eq + Clone>(current: &T, items: &[T], delta: isize) -> T {
    let index = items.iter().position(|v| v == current).unwrap_or_default();
    items[(index as isize + delta).rem_euclid(items.len() as isize) as usize].clone()
}
fn shells() -> Vec<Vec<String>> {
    ["bash sh", "sh", "ash sh", "zsh bash sh"]
        .into_iter()
        .map(|v| v.split_whitespace().map(String::from).collect())
        .collect()
}
fn editors() -> Vec<String> {
    ["auto", "nano", "vim", "nvim", "vi"]
        .into_iter()
        .map(String::from)
        .collect()
}
impl AppState {
    pub fn setting_values(&self) -> Vec<String> {
        let c = &self.config;
        let lang = c.general.language;
        let flag = |v| tr(lang, if v { Key::CommonOn } else { Key::CommonOff }).into();
        let shell = c.shell.candidates.join(" → ");
        vec![
            tr(
                lang,
                if lang == Lang::En {
                    Key::LangEn
                } else {
                    Key::LangKo
                },
            )
            .into(),
            flag(c.general.mouse),
            format!("{} s", c.refresh.resync_interval_secs),
            flag(c.refresh.stats_enabled),
            c.logs.tail_lines.to_string(),
            c.logs.buffer_lines.to_string(),
            flag(c.logs.timestamps),
            flag(c.logs.wrap),
            tr(
                lang,
                if c.logs.ansi == "render" {
                    Key::SettingsAnsiRender
                } else {
                    Key::SettingsAnsiStrip
                },
            )
            .into(),
            if shells().contains(&c.shell.candidates) {
                shell
            } else {
                trf(lang, Key::SettingsShellCustom, &[("list", &shell)])
            },
            flag(c.shell.pass_term),
            flag(c.security.mask_env),
            flag(c.ui.show_oneoff),
            if c.alerts.restart_loop_count == 0 {
                tr(lang, Key::ValueOff).into()
            } else {
                trf(
                    lang,
                    Key::ValueTimes,
                    &[("n", &c.alerts.restart_loop_count.to_string())],
                )
            },
            format!("{} s", c.alerts.restart_loop_window_secs),
            if c.general.editor == "auto" {
                tr(lang, Key::SettingsEditorAuto).into()
            } else if editors().contains(&c.general.editor) {
                c.general.editor.clone()
            } else {
                trf(
                    lang,
                    Key::SettingsEditorCustom,
                    &[("cmd", &c.general.editor)],
                )
            },
        ]
    }
    pub fn settings_key(&mut self, index: usize, code: KeyCode) -> Vec<Effect> {
        use KeyCode::*;
        match code {
            Char('j') | Down | Tab => self.modal = Some(Modal::Settings((index + 1) % 19)),
            Char('k') | Up | BackTab => self.modal = Some(Modal::Settings((index + 18) % 19)),
            Char('h' | 'l' | ' ') | Left | Right | Enter => {
                if index == 18 {
                    self.modal = None;
                    return vec![];
                }
                if index == 17 {
                    self.modal = Some(Modal::Reset(true));
                    return vec![];
                }
                if index == 16 {
                    self.modal = Some(Modal::Roots {
                        index: 0,
                        add: None,
                        confirm_remove: false,
                    });
                    return vec![];
                }
                let delta = if matches!(code, Char('h') | Left) {
                    -1
                } else {
                    1
                };
                return self.change(index, delta);
            }
            Char('M') => return self.change(1, 1),
            _ => self.modal = Some(Modal::Settings(index)),
        }
        vec![]
    }
    pub fn change(&mut self, index: usize, delta: isize) -> Vec<Effect> {
        let c = &mut self.config;
        self.modal = Some(Modal::Settings(index));
        match index {
            0 => {
                c.general.language = if c.general.language == Lang::En {
                    Lang::Ko
                } else {
                    Lang::En
                };
                self.settings.lang_changed = true;
                self.toast = None
            }
            1 => {
                c.general.mouse = !c.general.mouse;
                self.mouse_changed = true
            }
            2 => {
                c.refresh.resync_interval_secs =
                    cycle(&c.refresh.resync_interval_secs, &[5, 10, 30, 60], delta)
            }
            3 => c.refresh.stats_enabled = !c.refresh.stats_enabled,
            4 => c.logs.tail_lines = cycle(&c.logs.tail_lines, &[100, 500, 1000, 5000], delta),
            5 => c.logs.buffer_lines = cycle(&c.logs.buffer_lines, &[5000, 10000, 50000], delta),
            6 => {
                c.logs.timestamps = !c.logs.timestamps;
                self.logs.timestamps = c.logs.timestamps
            }
            7 => {
                c.logs.wrap = !c.logs.wrap;
                self.logs.wrap = c.logs.wrap;
                self.logs.horizontal = 0
            }
            8 => {
                c.logs.ansi = if c.logs.ansi == "render" {
                    "strip"
                } else {
                    "render"
                }
                .into()
            }
            9 => {
                let mut list = shells();
                let original = &self.settings.original_shell;
                if !original.is_empty() && !list.contains(original) {
                    list.insert(0, original.clone())
                }
                c.shell.candidates = cycle(&c.shell.candidates, &list, delta)
            }
            10 => c.shell.pass_term = !c.shell.pass_term,
            11 => {
                c.security.mask_env = !c.security.mask_env;
                self.detail.reveal = false
            }
            12 => c.ui.show_oneoff = !c.ui.show_oneoff,
            13 => {
                c.alerts.restart_loop_count =
                    cycle(&c.alerts.restart_loop_count, &[0, 3, 5, 10], delta)
            }
            14 => {
                c.alerts.restart_loop_window_secs =
                    cycle(&c.alerts.restart_loop_window_secs, &[60, 300, 600], delta)
            }
            15 => {
                let mut list = if self.settings.available_editors.is_empty() {
                    editors()
                } else {
                    self.settings.available_editors.clone()
                };
                let original = &self.settings.original_editor;
                if !original.is_empty() && !list.contains(original) {
                    list.insert(0, original.clone());
                }
                c.general.editor = cycle(&c.general.editor, &list, delta);
            }
            17 => {
                *c = Config::default();
                self.mouse_changed = true;
                self.settings.lang_changed = true;
                self.settings.reset = true;
                self.settings.original_shell.clear();
                self.settings.original_editor.clear();
                self.detail.reveal = false;
                self.logs.timestamps = c.logs.timestamps;
                self.logs.wrap = c.logs.wrap
            }
            _ => return vec![],
        }
        let mut fx = vec![];
        if matches!(index, 1 | 17) {
            fx.push(Effect::Capture(c.general.mouse))
        }
        if matches!(index, 2 | 17) {
            fx.push(Effect::Resync(c.refresh.resync_interval_secs as u64))
        }
        if matches!(index, 3 | 17) {
            if !c.refresh.stats_enabled {
                self.tree.stats.clear()
            }
            fx.push(Effect::Stats(StatsCmd::SetEnabled(c.refresh.stats_enabled)))
        }
        if index == 17 {
            fx.push(Effect::Roots(c.general.stack_roots.clone()));
        }
        self.tree.rebuild(c, self.tree.index());
        fx.push(Effect::Save);
        fx
    }
}
#[test]
fn cycles() {
    let mut s = AppState::default();
    s.change(2, -1);
    assert_eq!(s.config.refresh.resync_interval_secs, 5);
    s.change(2, -1);
    assert_eq!(s.config.refresh.resync_interval_secs, 60);
    s.settings.original_shell = vec!["custom".into()];
    s.config.shell.candidates = s.settings.original_shell.clone();
    s.change(9, 1);
    assert_eq!(s.config.shell.candidates, ["bash", "sh"]);
    s.change(9, -1);
    assert_eq!(s.config.shell.candidates, ["custom"]);
    s.change(15, 1);
    assert_eq!(s.config.general.editor, "nano");
    s.change(15, -1);
    assert_eq!(s.config.general.editor, "auto");
    assert_eq!(s.setting_values().len(), FIELDS.len());
    s.change(0, 1);
    assert_eq!(s.setting_values()[0], "한국어");
    s.change(17, 1);
    assert_eq!(s.config, Config::default())
}

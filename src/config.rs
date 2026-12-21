use crate::i18n::Lang;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
};

#[derive(Default, Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Config {
    pub general: General,
    pub refresh: Refresh,
    pub logs: Logs,
    pub shell: Shell,
    pub security: Security,
    pub ui: Ui,
    pub alerts: Alerts,
}

macro_rules! section {
 ($name:ident { $($field:ident:$ty:ty = $value:expr),+ $(,)? })=>{
 #[derive(Clone,Debug,Serialize,Deserialize,PartialEq)]
 #[serde(default)]
 pub struct $name { $(pub $field:$ty),+ }
 impl Default for $name {fn default()->Self { Self { $($field:$value),+ } }}
 }
}
section!(General {
    stack_roots: Vec<PathBuf> = vec![],
    language: Lang = Lang::En,
    mouse: bool = true,
    editor: String = "auto".into(),
    check_updates: bool = true
});
section!(Refresh {
    resync_interval_secs: i64 = 10,
    stats_enabled: bool = true
});
section!(Logs {
    tail_lines: i64 = 500,
    buffer_lines: i64 = 10000,
    timestamps: bool = false,
    wrap: bool = true,
    ansi: String = "render".into(),
    save_dir: PathBuf = "~/dcm-logs".into()
});
section!(Shell { candidates:Vec<String>=vec!["bash".into(),"sh".into()],pass_term:bool=true });
section!(Security {
    mask_env: bool = true,
    mask_patterns: Vec<String> = [
        "PASS", "SECRET", "TOKEN", "KEY", "PWD", "CREDENTIAL", "DATABASE_URL",
        "REDIS_URL", "MONGODB_URI", "CONNECTION_STRING", "DSN", "AUTHORIZATION"
    ].map(String::from).to_vec()
});
section!(Ui {
    show_oneoff: bool = true,
    sort: String = "name".into()
});
section!(Alerts {
    restart_loop_count: i64 = 3,
    restart_loop_window_secs: i64 = 300,
    command: Vec<String> = vec![]
});

pub fn valid_candidate(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._/-".contains(&b))
}
#[derive(Debug, PartialEq)]
pub enum Warning {
    Adjusted,
    Invalid(String),
}

fn nearest(n: i64, choices: &[i64]) -> i64 {
    choices
        .iter()
        .copied()
        .min_by_key(|v| v.abs_diff(n))
        .unwrap_or(n)
}

fn parse(text: &str) -> Result<(Config, Vec<&'static str>), toml::de::Error> {
    let mut table: toml::Table = toml::from_str(text)?;
    let mut adjusted = Vec::new();
    if let Some(g) = table.get_mut("general").and_then(|v| v.as_table_mut())
        && let Some(lang) = g.get("language").and_then(|v| v.as_str())
        && !matches!(lang, "en" | "ko")
    {
        g.remove("language");
        adjusted.push("general.language");
    }
    let mut c: Config = table.try_into()?;
    let old = c.clone();
    c.refresh.resync_interval_secs = nearest(c.refresh.resync_interval_secs, &[5, 10, 30, 60]);
    c.logs.tail_lines = nearest(c.logs.tail_lines, &[100, 500, 1000, 5000]);
    c.logs.buffer_lines = nearest(c.logs.buffer_lines, &[5000, 10000, 50000]);
    c.alerts.restart_loop_count = nearest(c.alerts.restart_loop_count, &[0, 3, 5, 10]);
    c.alerts.restart_loop_window_secs = nearest(c.alerts.restart_loop_window_secs, &[60, 300, 600]);
    if !matches!(c.logs.ansi.as_str(), "render" | "strip") {
        c.logs.ansi = Logs::default().ansi
    }
    if !matches!(c.ui.sort.as_str(), "name" | "status" | "cpu" | "mem") {
        c.ui.sort = Ui::default().sort
    }
    if c.general.editor.trim().is_empty() || c.general.editor.chars().any(|ch| ch.is_control()) {
        c.general.editor = General::default().editor
    }
    c.shell.candidates.retain(|s| valid_candidate(s));
    if c.shell.candidates.is_empty() {
        c.shell.candidates = Shell::default().candidates
    }
    if old.refresh.resync_interval_secs != c.refresh.resync_interval_secs {
        adjusted.push("refresh.resync_interval_secs");
    }
    if old.logs.tail_lines != c.logs.tail_lines {
        adjusted.push("logs.tail_lines");
    }
    if old.logs.buffer_lines != c.logs.buffer_lines {
        adjusted.push("logs.buffer_lines");
    }
    if old.logs.ansi != c.logs.ansi {
        adjusted.push("logs.ansi");
    }
    if old.ui.sort != c.ui.sort {
        adjusted.push("ui.sort");
    }
    if old.general.editor != c.general.editor {
        adjusted.push("general.editor");
    }
    if old.shell.candidates != c.shell.candidates {
        adjusted.push("shell.candidates");
    }
    if old.alerts.restart_loop_count != c.alerts.restart_loop_count {
        adjusted.push("alerts.restart_loop_count");
    }
    if old.alerts.restart_loop_window_secs != c.alerts.restart_loop_window_secs {
        adjusted.push("alerts.restart_loop_window_secs");
    }
    Ok((c, adjusted))
}

impl Config {
    pub fn load(path: &Path) -> (Self, Option<Warning>) {
        let text = match fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                tracing::info!("no config, using defaults");
                return (Self::default(), None);
            }
            Err(e) => {
                tracing::warn!("config read failed");
                return (Self::default(), Some(Warning::Invalid(e.to_string())));
            }
        };
        match parse(&text) {
            Ok((cfg, fields)) if fields.is_empty() => {
                tracing::info!("loaded config");
                (cfg, None)
            }
            Ok((cfg, fields)) => {
                tracing::warn!(?fields, "adjusted invalid config settings");
                (cfg, Some(Warning::Adjusted))
            }
            Err(e) => {
                tracing::warn!("invalid config");
                (
                    Self::default(),
                    Some(Warning::Invalid(
                        e.message()
                            .lines()
                            .next()
                            .unwrap_or_default()
                            .chars()
                            .filter(|c| !c.is_control())
                            .collect(),
                    )),
                )
            }
        }
    }
    pub fn expand_home(&mut self, home: &Path) {
        for root in &mut self.general.stack_roots {
            if let Ok(suffix) = root.strip_prefix("~") {
                *root = home.join(suffix)
            }
        }
        if let Ok(suffix) = self.logs.save_dir.strip_prefix("~") {
            self.logs.save_dir = home.join(suffix)
        }
    }
    pub fn save(&self, path: &Path, backup: bool) -> io::Result<()> {
        let dir = path.parent().unwrap_or(Path::new("."));
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)?;
        let data = toml::to_string_pretty(self).map_err(io::Error::other)?;
        let temp = dir.join(format!(".dcm-{}.tmp", std::process::id()));
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&temp)?;
        let result = (|| {
            file.write_all(data.as_bytes())?;
            file.sync_all()?;
            if backup && path.try_exists()? {
                let mut bak = path.as_os_str().to_owned();
                bak.push(".bak");
                fs::copy(path, bak)?;
            }
            fs::rename(&temp, path)
        })();
        if result.is_err() {
            let _ = fs::remove_file(temp);
            tracing::warn!("config save failed")
        } else {
            tracing::info!("saved config")
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validation() {
        let (mut c, changed) = parse(
            r#"[general]
language="bad"
mouse=false
[logs]
tail_lines=901
buffer_lines=-1
ansi="bad"
[ui]
sort="bad"
[refresh]
resync_interval_secs=55
[shell]
candidates=["/bin/sh","sh -c","x;",""]
"#,
        )
        .unwrap();
        assert_eq!(changed.len(), 7);
        assert!(!c.general.mouse);
        assert_eq!(c.general.language, Lang::En);
        assert_eq!(
            (
                c.logs.tail_lines,
                c.logs.buffer_lines,
                c.refresh.resync_interval_secs
            ),
            (1000, 5000, 60)
        );
        assert_eq!(c.logs.ansi, "render");
        assert_eq!(c.ui.sort, "name");
        assert_eq!(c.shell.candidates, ["/bin/sh"]);
        c.expand_home(Path::new("/home/test"));
        assert_eq!(c.logs.save_dir, Path::new("/home/test/dcm-logs"));
        assert_eq!(nearest(20, &[10, 30]), 10);
    }
    #[test]
    fn atomic_save() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("nested/config.toml");
        let (c, w) = Config::load(&p);
        assert!(w.is_none() && !p.exists());
        c.save(&p, false).unwrap();
        assert_eq!(Config::load(&p), (c.clone(), None));
        fs::write(&p, "[").unwrap();
        assert!(matches!(Config::load(&p).1, Some(Warning::Invalid(_))));
        fs::hard_link(&p, p.with_extension("old")).unwrap();
        c.save(&p, true).unwrap();
        for ext in ["toml.bak", "old"] {
            assert_eq!(fs::read_to_string(p.with_extension(ext)).unwrap(), "[")
        }
        assert_eq!(Config::load(&p), (c, None));
    }
}

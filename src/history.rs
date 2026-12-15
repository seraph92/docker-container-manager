use crate::i18n::{Key, Lang, tr, trf};
use chrono::{DateTime, Local, TimeZone};
use serde::{Deserialize, Serialize};
use std::{
    collections::VecDeque,
    future::Future,
    io,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use tokio::{fs, sync::watch, task::JoinHandle, time};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Alert,
    Job,
    Connection,
    Shell,
    Resource,
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Entry {
    V2 {
        ts: i64,
        kind: Kind,
        key: Key,
        args: Vec<(String, String)>,
    },
    Legacy(String),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Filter {
    #[default]
    All,
    Alerts,
    Jobs,
    Connection,
    Other,
}

impl Filter {
    pub fn next(self) -> Self {
        match self {
            Self::All => Self::Alerts,
            Self::Alerts => Self::Jobs,
            Self::Jobs => Self::Connection,
            Self::Connection => Self::Other,
            Self::Other => Self::All,
        }
    }

    pub fn label(self) -> Key {
        match self {
            Self::All => Key::HistAll,
            Self::Alerts => Key::HistAlerts,
            Self::Jobs => Key::HistJobs,
            Self::Connection => Key::HistConnection,
            Self::Other => Key::HistOther,
        }
    }

    pub fn matches(self, entry: &Entry) -> bool {
        match (self, entry) {
            (Self::All, _) => true,
            (_, Entry::Legacy(_)) => false,
            (
                Self::Alerts,
                Entry::V2 {
                    kind: Kind::Alert, ..
                },
            ) => true,
            (
                Self::Jobs,
                Entry::V2 {
                    kind: Kind::Job, ..
                },
            ) => true,
            (
                Self::Connection,
                Entry::V2 {
                    kind: Kind::Connection,
                    ..
                },
            ) => true,
            (
                Self::Other,
                Entry::V2 {
                    kind: Kind::Shell | Kind::Resource | Kind::Other,
                    ..
                },
            ) => true,
            _ => false,
        }
    }
}

impl Entry {
    pub fn v2(now: DateTime<Local>, kind: Kind, key: Key, args: Vec<(String, String)>) -> Self {
        Self::V2 {
            ts: now.timestamp(),
            kind,
            key,
            args,
        }
    }

    pub fn display(&self, lang: Lang) -> String {
        match self {
            Self::Legacy(text) => text.clone(),
            Self::V2 {
                ts,
                kind,
                key,
                args,
            } => {
                let time = Local
                    .timestamp_opt(*ts, 0)
                    .single()
                    .map(|dt| dt.format("%F %H:%M:%S").to_string())
                    .unwrap_or_else(|| "0000-00-00 00:00:00".into());
                let resolved: Vec<(String, String)> = args
                    .iter()
                    .map(|(k, v)| {
                        if k == "op_key"
                            && let Some(op) = Key::from_name(v)
                        {
                            ("op".into(), tr(lang, op).into())
                        } else {
                            (k.clone(), v.clone())
                        }
                    })
                    .collect();
                let refs: Vec<(&str, &str)> = resolved
                    .iter()
                    .map(|(k, v)| (k.as_str(), v.as_str()))
                    .collect();
                let body = trf(lang, *key, &refs);
                if *kind == Kind::Alert {
                    let symbol = if matches!(key, Key::AlertRecovered) {
                        "ℹ"
                    } else {
                        "⚠"
                    };
                    format!("{time}  {symbol} {body}")
                } else {
                    format!("{time}  {body}")
                }
            }
        }
    }
}

#[derive(Serialize, Deserialize)]
struct WireV2 {
    v: u8,
    ts: i64,
    kind: Kind,
    key: String,
    args: Vec<(String, String)>,
}

fn parse_line(line: &str) -> Option<Entry> {
    let value: serde_json::Value = serde_json::from_str(line).ok()?;
    if let Some(s) = value.as_str() {
        return Some(Entry::Legacy(s.to_owned()));
    }
    let wire: WireV2 = serde_json::from_value(value).ok()?;
    if wire.v != 2 {
        return None;
    }
    let key = Key::from_name(&wire.key)?;
    Some(Entry::V2 {
        ts: wire.ts,
        kind: wire.kind,
        key,
        args: wire.args,
    })
}

fn write_line(out: &mut Vec<u8>, entry: &Entry) -> io::Result<()> {
    match entry {
        Entry::Legacy(s) => serde_json::to_writer(&mut *out, s)?,
        Entry::V2 {
            ts,
            kind,
            key,
            args,
        } => {
            let wire = WireV2 {
                v: 2,
                ts: *ts,
                kind: *kind,
                key: key.name().to_owned(),
                args: args.clone(),
            };
            serde_json::to_writer(&mut *out, &wire)?;
        }
    }
    out.push(b'\n');
    Ok(())
}

pub async fn load(path: &Path) -> io::Result<VecDeque<Entry>> {
    let data = match fs::read_to_string(path).await {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(VecDeque::new()),
        result => result?,
    };
    Ok(data.lines().filter_map(parse_line).take(500).collect())
}

pub async fn load_with_migration(
    path: &Path,
    legacy: Option<&Path>,
) -> io::Result<(VecDeque<Entry>, bool)> {
    match fs::read_to_string(path).await {
        Ok(data) => Ok((
            data.lines().filter_map(parse_line).take(500).collect(),
            false,
        )),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            if let Some(old) = legacy
                && fs::try_exists(old).await.unwrap_or(false)
            {
                let entries = load(old).await?;
                return Ok((entries, true));
            }
            Ok((VecDeque::new(), false))
        }
        Err(e) => Err(e),
    }
}

pub async fn save(path: &Path, entries: &[Entry]) -> io::Result<()> {
    use tokio::io::AsyncWriteExt;
    let temp = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut data = Vec::new();
    for entry in entries.iter().take(500) {
        write_line(&mut data, entry)?;
    }
    if let Some(parent) = path.parent() {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(parent)
            .await?
    }
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&temp)
        .await?;
    let result = async {
        file.write_all(&data).await?;
        file.flush().await?;
        fs::rename(&temp, path).await
    }
    .await;
    if result.is_err() {
        let _ = fs::remove_file(temp).await;
    }
    result
}

pub struct Writer {
    tx: Option<watch::Sender<Option<Arc<Vec<Entry>>>>>,
    task: Option<JoinHandle<()>>,
}

impl Writer {
    pub fn disabled() -> Self {
        Self {
            tx: None,
            task: None,
        }
    }

    pub fn spawn(path: PathBuf, legacy: Option<PathBuf>) -> Self {
        let mut legacy = legacy;
        Self::with_saver(Duration::from_millis(500), move |entries| {
            let path = path.clone();
            let remove_legacy = legacy.take();
            async move {
                save(&path, &entries).await?;
                if let Some(old) = remove_legacy {
                    let _ = fs::remove_file(old).await;
                }
                Ok(())
            }
        })
    }

    fn with_saver<F, Fut>(debounce: Duration, mut save_fn: F) -> Self
    where
        F: FnMut(Arc<Vec<Entry>>) -> Fut + Send + 'static,
        Fut: Future<Output = io::Result<()>> + Send + 'static,
    {
        let (tx, mut rx) = watch::channel::<Option<Arc<Vec<Entry>>>>(None);
        let task = tokio::spawn(async move {
            let mut last_saved: Option<Arc<Vec<Entry>>> = None;
            loop {
                if rx.changed().await.is_err() {
                    let latest = rx.borrow_and_update().clone();
                    if let Some(data) = latest
                        && !last_saved.as_ref().is_some_and(|p| Arc::ptr_eq(p, &data))
                        && save_fn(data).await.is_err()
                    {
                        tracing::warn!("history write failed");
                    }
                    return;
                }
                time::sleep(debounce).await;
                let latest = rx.borrow_and_update().clone();
                if let Some(data) = latest
                    && !last_saved.as_ref().is_some_and(|p| Arc::ptr_eq(p, &data))
                {
                    if save_fn(data.clone()).await.is_err() {
                        tracing::warn!("history write failed");
                    } else {
                        last_saved = Some(data);
                    }
                }
            }
        });
        Self {
            tx: Some(tx),
            task: Some(task),
        }
    }

    pub fn push(&self, entries: &VecDeque<Entry>) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(Some(Arc::new(entries.iter().cloned().collect())));
        }
    }

    pub async fn close(mut self, final_entries: Option<&VecDeque<Entry>>) {
        if let Some(entries) = final_entries {
            self.push(entries);
        }
        drop(self.tx.take());
        if let Some(task) = self.task.take() {
            let _ = time::timeout(Duration::from_secs(1), task).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[tokio::test]
    async fn round_trip_mixed_and_drops_unknown_keys() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.jsonl");
        let v2 = Entry::V2 {
            ts: 1765780000,
            kind: Kind::Alert,
            key: Key::AlertOom,
            args: vec![("name".into(), "web".into())],
        };
        let legacy = Entry::Legacy("2026-12-14 10:00:00  old line".into());
        save(&path, &[v2.clone(), legacy.clone()]).await.unwrap();
        let mut raw = fs::read_to_string(&path).await.unwrap();
        raw.push_str("{\"v\":2,\"ts\":1,\"kind\":\"alert\",\"key\":\"NoSuchKey\",\"args\":[]}\n");
        fs::write(&path, raw).await.unwrap();

        let loaded = load(&path).await.unwrap();
        assert_eq!(loaded, VecDeque::from([v2.clone(), legacy.clone()]));
        assert!(v2.display(Lang::En).contains("web"));
        assert!(v2.display(Lang::Ko).contains("메모리 부족"));
    }

    #[test]
    fn filter_matching() {
        let alert = Entry::V2 {
            ts: 1,
            kind: Kind::Alert,
            key: Key::AlertOom,
            args: vec![],
        };
        let job = Entry::V2 {
            ts: 1,
            kind: Kind::Job,
            key: Key::HistJobDone,
            args: vec![],
        };
        let shell = Entry::V2 {
            ts: 1,
            kind: Kind::Shell,
            key: Key::HistShellExit,
            args: vec![],
        };
        let legacy = Entry::Legacy("old".into());
        assert!(Filter::All.matches(&legacy));
        assert!(!Filter::Alerts.matches(&legacy));
        assert!(Filter::Alerts.matches(&alert));
        assert!(!Filter::Alerts.matches(&job));
        assert!(Filter::Jobs.matches(&job));
        assert!(Filter::Other.matches(&shell));
    }

    #[tokio::test]
    async fn debounced_writer_coalesces_updates() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.jsonl");
        let count = Arc::new(AtomicUsize::new(0));
        let writes = count.clone();
        let target = path.clone();
        let writer = Writer::with_saver(Duration::from_millis(50), move |entries| {
            let writes = writes.clone();
            let target = target.clone();
            async move {
                writes.fetch_add(1, Ordering::SeqCst);
                save(&target, &entries).await
            }
        });
        let mut entries = VecDeque::new();
        for i in 0..10 {
            entries.push_front(Entry::Legacy(format!("entry-{i}")));
            writer.push(&entries);
        }
        writer.close(None).await;
        let n = count.load(Ordering::SeqCst);
        assert!((1..=2).contains(&n), "expected 1-2 saves, got {n}");
        let loaded = load(&path).await.unwrap();
        assert_eq!(loaded.front(), Some(&Entry::Legacy("entry-9".into())));
        assert_eq!(loaded.len(), 10);
    }

    #[tokio::test]
    async fn migrates_legacy_history_and_removes_old_on_save() {
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join("config/history.jsonl");
        let new = dir.path().join("state/history.jsonl");
        save(&old, &[Entry::Legacy("old-entry".into())])
            .await
            .unwrap();
        let (mut entries, migrated) = load_with_migration(&new, Some(&old)).await.unwrap();
        assert!(migrated);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0], Entry::Legacy("old-entry".into()));

        entries.push_front(Entry::Legacy("new-entry".into()));
        let writer = Writer::spawn(new.clone(), Some(old.clone()));
        writer.close(Some(&entries)).await;
        assert!(new.exists());
        assert!(!old.exists());
        assert_eq!(load(&new).await.unwrap().len(), 2);
    }
}

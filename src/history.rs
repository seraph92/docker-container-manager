use std::{
    collections::VecDeque,
    future::Future,
    io,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use tokio::{fs, sync::watch, task::JoinHandle, time};

pub async fn load(path: &Path) -> io::Result<VecDeque<String>> {
    let data = match fs::read_to_string(path).await {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(VecDeque::new()),
        result => result?,
    };
    Ok(data
        .lines()
        .filter_map(|line| serde_json::from_str::<String>(line).ok())
        .take(500)
        .collect())
}

pub async fn load_with_migration(
    path: &Path,
    legacy: Option<&Path>,
) -> io::Result<(VecDeque<String>, bool)> {
    match fs::read_to_string(path).await {
        Ok(data) => Ok((
            data.lines()
                .filter_map(|line| serde_json::from_str::<String>(line).ok())
                .take(500)
                .collect(),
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

pub async fn save(path: &Path, entries: &[String]) -> io::Result<()> {
    use tokio::io::AsyncWriteExt;
    let temp = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut data = Vec::new();
    for entry in entries.iter().take(500) {
        serde_json::to_writer(&mut data, entry)?;
        data.push(b'\n');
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
    tx: Option<watch::Sender<Option<Arc<Vec<String>>>>>,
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
        F: FnMut(Arc<Vec<String>>) -> Fut + Send + 'static,
        Fut: Future<Output = io::Result<()>> + Send + 'static,
    {
        let (tx, mut rx) = watch::channel::<Option<Arc<Vec<String>>>>(None);
        let task = tokio::spawn(async move {
            let mut last_saved: Option<Arc<Vec<String>>> = None;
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

    pub fn push(&self, entries: &VecDeque<String>) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(Some(Arc::new(entries.iter().cloned().collect())));
        }
    }

    pub async fn close(mut self, final_entries: Option<&VecDeque<String>>) {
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
    async fn round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.jsonl");
        let data = VecDeque::from(["a\nb".into(), "한글".into()]);
        save(&path, &data.iter().cloned().collect::<Vec<_>>())
            .await
            .unwrap();
        assert_eq!(load(&path).await.unwrap(), data)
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
            entries.push_front(format!("entry-{i}"));
            writer.push(&entries);
        }
        writer.close(None).await;
        let n = count.load(Ordering::SeqCst);
        assert!((1..=2).contains(&n), "expected 1-2 saves, got {n}");
        let loaded = load(&path).await.unwrap();
        assert_eq!(loaded.front().map(String::as_str), Some("entry-9"));
        assert_eq!(loaded.len(), 10);
    }

    #[tokio::test]
    async fn migrates_legacy_history_and_removes_old_on_save() {
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join("config/history.jsonl");
        let new = dir.path().join("state/history.jsonl");
        save(&old, &["old-entry".to_string()]).await.unwrap();
        let (mut entries, migrated) = load_with_migration(&new, Some(&old)).await.unwrap();
        assert!(migrated);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0], "old-entry");

        entries.push_front("new-entry".into());
        let writer = Writer::spawn(new.clone(), Some(old.clone()));
        writer.close(Some(&entries)).await;
        assert!(new.exists());
        assert!(!old.exists());
        assert_eq!(load(&new).await.unwrap().len(), 2);
    }
}

use super::{
    group::{Local, group},
    *,
};
use crate::app::Msg;
use futures::StreamExt;
use std::time::Duration;
use tokio::{
    sync::mpsc,
    time::{self, Instant},
};

#[derive(Clone)]
pub enum InventoryCmd {
    Refresh,
    Interval(Duration),
    Roots(Vec<std::path::PathBuf>),
}
pub async fn run<D: DockerApi>(
    api: D,
    interval: Duration,
    commands: mpsc::UnboundedReceiver<InventoryCmd>,
    tx: mpsc::Sender<Msg>,
) {
    with_roots(api, interval, commands, tx, vec![]).await
}
pub async fn with_roots<D: DockerApi>(
    api: D,
    mut interval: Duration,
    mut commands: mpsc::UnboundedReceiver<InventoryCmd>,
    tx: mpsc::Sender<Msg>,
    mut roots: Vec<std::path::PathBuf>,
) {
    let mut previous: Vec<ProjectInfo> = Vec::new();
    loop {
        let mut events = api.events();
        let mut next = Instant::now();
        loop {
            tokio::select! {
            _=tx.closed()=>return,
            cmd=commands.recv()=>match cmd{
                Some(InventoryCmd::Refresh)=>{},
                Some(InventoryCmd::Interval(d))=>interval=d,
                Some(InventoryCmd::Roots(r))=>roots=r,
                None=>return,
            },
            _=time::sleep_until(next)=>{},
            event=events.next()=>{
            match event{
            Some(Ok(e))=>{
            if !matches!(e,DockerEvent::ContainerChanged{..}) && tx.send(Msg::Docker(e)).await.is_err(){return}
            next=next.min(Instant::now()+Duration::from_millis(200));
            continue
            }
            Some(Err(e))=>{tracing::warn!(%e,"events failed");break}
            None=>break
            }
            }
            }
            let items = match api.list_containers().await {
                Ok(items) => items,
                Err(e) => {
                    tracing::warn!(%e,"inventory failed");
                    break;
                }
            };
            let dirs = roots.clone();
            let Ok((items, projects)) = tokio::task::spawn_blocking(move || {
                let dirs: Vec<_> = dirs.iter().filter_map(|d| d.canonicalize().ok()).collect();
                previous.retain(|p| {
                    !p.working_dir
                        .as_ref()
                        .is_some_and(|d| dirs.iter().any(|r| d.parent() == Some(r)))
                });
                previous.extend(crate::stacks::scan(&dirs).into_iter().filter(|p| {
                    !items.iter().any(|c| {
                        c.compose
                            .as_ref()
                            .is_some_and(|m| m.working_dir == p.working_dir)
                    })
                }));
                let projects = group(&items, &previous, &Local);
                (items, projects)
            })
            .await
            else {
                return;
            };
            previous = projects.clone();
            if tx.send(Msg::Inventory(items, projects)).await.is_err() {
                return;
            }
            next = Instant::now() + interval;
        }
        tracing::warn!("disconnected");
        let mut delay = 1;
        loop {
            if tx.send(Msg::Connection(Some(delay))).await.is_err() {
                return;
            }
            tokio::select! {_=tx.closed()=>return,_=time::sleep(Duration::from_secs(delay))=>{}}
            if matches!(
                time::timeout(Duration::from_secs(3), api.ping()).await,
                Ok(Ok(()))
            ) {
                tracing::info!("reconnected");
                if tx.send(Msg::Connection(None)).await.is_err() {
                    return;
                }
                break;
            }
            delay = (delay * 2).min(30);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures::stream::{self, BoxStream};
    use std::sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    };
    #[derive(Clone)]
    struct FakeDocker {
        events: Arc<Mutex<Option<mpsc::Receiver<Response<DockerEvent>>>>>,
        pings: Arc<AtomicUsize>,
    }
    impl DockerApi for FakeDocker {
        async fn control(&self, _: &str, _: crate::jobs::Op) -> Response<()> {
            Ok(())
        }
        async fn inspect(&self, _: &str) -> Response<ContainerDetail> {
            Ok(Default::default())
        }
        async fn top(&self, _: &str) -> Response<ProcessTable> {
            Ok(Default::default())
        }
        async fn engine_info(&self) -> Response<EngineInfo> {
            Ok(EngineInfo::default())
        }
        async fn ping(&self) -> Response<()> {
            if self.pings.fetch_add(1, Ordering::SeqCst) == 0 {
                Err(DockerError::Other("offline".into()))
            } else {
                Ok(())
            }
        }
        async fn list_containers(&self) -> Response<Vec<ContainerInfo>> {
            Ok(vec![])
        }
        fn stats(&self, _: &str) -> BoxStream<'static, Response<stats::RawStats>> {
            stream::iter([Ok(stats::RawStats::default())])
                .chain(stream::pending())
                .boxed()
        }
        fn logs(&self, id: &str, _: LogRequest) -> BoxStream<'static, Response<LogChunk>> {
            stream::iter([Ok(LogChunk {
                stream: LogStream::Stdout,
                bytes: format!("{id}\n").into_bytes(),
            })])
            .chain(stream::pending())
            .boxed()
        }
        fn events(&self) -> BoxStream<'static, Response<DockerEvent>> {
            let Some(rx) = self.events.lock().unwrap().take() else {
                return stream::pending().boxed();
            };
            stream::unfold(rx, |mut rx| async { rx.recv().await.map(|e| (e, rx)) }).boxed()
        }
    }
    #[tokio::test(start_paused = true)]
    async fn switch_log_sessions() {
        let api = FakeDocker {
            events: Default::default(),
            pings: Default::default(),
        };
        let (tx, mut rx) = mpsc::channel(4);
        for (session, id) in [(1, "first"), (2, "second")] {
            let open = logs::Open {
                session,
                id: id.into(),
                tail: Some(10),
                since: None,
                until: None,
                sources: vec![],
            };
            let task = tokio::spawn(logs::follow(api.clone(), open, tx.clone()));
            let Some(Msg::Log(logs::LogMsg::Lines(actual, lines))) =
                time::timeout(Duration::from_secs(1), rx.recv())
                    .await
                    .unwrap()
            else {
                panic!("missing log batch")
            };
            assert_eq!(actual, session);
            assert_eq!(lines[0].plain, id);
            task.abort();
            assert!(task.await.unwrap_err().is_cancelled());
        }
    }

    #[tokio::test(start_paused = true)]
    async fn debounce_reconnect() {
        let (events, stream) = mpsc::channel(20);
        let api = FakeDocker {
            events: Arc::new(Mutex::new(Some(stream))),
            pings: Default::default(),
        };
        let (tx, mut rx) = mpsc::channel(32);
        let (_hold, cmd) = mpsc::unbounded_channel();
        let worker = tokio::spawn(run(api, Duration::from_secs(60), cmd, tx));
        assert!(matches!(rx.recv().await, Some(Msg::Inventory(..))));
        for _ in 0..10 {
            events
                .send(Ok(DockerEvent::ContainerChanged {
                    id: "a".into(),
                    action: "start".into(),
                }))
                .await
                .unwrap()
        }
        tokio::task::yield_now().await;
        time::advance(Duration::from_millis(199)).await;
        assert!(rx.try_recv().is_err());
        assert!(matches!(rx.recv().await, Some(Msg::Inventory(..))));
        drop(events);
        for delay in [Some(1), Some(2), None] {
            assert!(matches!(rx.recv().await,Some(Msg::Connection(actual)) if actual==delay))
        }
        assert!(matches!(rx.recv().await, Some(Msg::Inventory(..))));
        worker.abort();
    }

    #[tokio::test]
    async fn task_cleanup() {
        use stats::{StatsCmd::*, StatsStore};
        let store = Arc::new(StatsStore::default());
        let (tx, rx) = mpsc::unbounded_channel();
        let api = FakeDocker {
            events: Default::default(),
            pings: Default::default(),
        };
        let handle = tokio::spawn(stats::supervise(
            api,
            store.clone(),
            8,
            rx,
            mpsc::channel(1).0,
        ));
        let mut version = 0;
        for (cmd, count) in [
            (RunningSet(["id".into()].into()), 1),
            (SetEnabled(false), 0),
            (SetEnabled(true), 1),
            (RunningSet(Default::default()), 0),
        ] {
            tx.send(cmd).unwrap();
            for _ in 0..5 {
                tokio::task::yield_now().await
            }
            assert_eq!(store.snapshot(&mut version).unwrap().len(), count);
        }
        drop(tx);
        handle.await.unwrap();
    }

    #[tokio::test]
    async fn roots_command_rescans_and_replays() {
        let dir = tempfile::tempdir().unwrap();
        crate::stacks::create(dir.path(), "mystack", true).unwrap();
        let api = FakeDocker {
            events: Default::default(),
            pings: Default::default(),
        };
        let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
        let (tx, mut rx) = mpsc::channel(8);
        let worker = crate::worker::service("inventory", tx.clone(), cmd_rx, move |rx| {
            with_roots(api.clone(), Duration::from_secs(60), rx, tx.clone(), vec![])
        });
        // Initial inventory has no projects.
        let Some(Msg::Inventory(_, initial)) = time::timeout(Duration::from_secs(2), rx.recv())
            .await
            .unwrap()
        else {
            panic!("expected initial inventory");
        };
        assert!(initial.is_empty());

        cmd_tx
            .send(InventoryCmd::Roots(vec![dir.path().to_path_buf()]))
            .unwrap();
        let Some(Msg::Inventory(_, updated)) = time::timeout(Duration::from_secs(2), rx.recv())
            .await
            .unwrap()
        else {
            panic!("expected updated inventory");
        };
        assert_eq!(updated.len(), 1);
        assert_eq!(updated[0].key, ProjectKey::Compose("mystack".into()));
        worker.abort();
    }
}

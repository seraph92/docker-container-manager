//! Monitoring for repeatable read operations. Never replay a Docker mutation.
use crate::app::Msg;
use std::{
    mem::{Discriminant, discriminant},
    time::Duration,
};
use tokio::{
    sync::mpsc,
    task::{JoinHandle, JoinSet},
};

tokio::task_local! {pub static MANAGED: ();}
pub fn spawn<F, Fut>(name: &'static str, tx: mpsc::Sender<Msg>, mut make: F) -> JoinHandle<()>
where
    F: FnMut() -> Fut + Send + 'static,
    Fut: Future<Output = ()> + Send + 'static,
{
    tokio::spawn(async move {
        let mut jobs = JoinSet::new();
        for attempt in 0..=3 {
            jobs.spawn(MANAGED.scope((), make()));
            if matches!(jobs.join_next().await, Some(Ok(()))) {
                return;
            }
            tracing::error!(worker = name, attempt, "worker stopped unexpectedly");
            if attempt < 3 {
                tokio::time::sleep(Duration::from_millis(100)).await
            }
        }
        let _ = tx.send(Msg::WorkerFailed(name)).await;
    })
}

// On a service restart replay only the most recent configuration and running set.
pub fn service<C, F, Fut>(
    name: &'static str,
    tx: mpsc::Sender<Msg>,
    mut commands: mpsc::UnboundedReceiver<C>,
    mut make: F,
) -> JoinHandle<()>
where
    C: Clone + Send + 'static,
    F: FnMut(mpsc::UnboundedReceiver<C>) -> Fut + Send + 'static,
    Fut: Future<Output = ()> + Send + 'static,
{
    tokio::spawn(async move {
        let mut latest: Vec<(Discriminant<C>, C)> = vec![];
        let mut jobs = JoinSet::new();
        for attempt in 0..=3 {
            let (sender, receiver) = mpsc::unbounded_channel();
            for (_, cmd) in &latest {
                let _ = sender.send(cmd.clone());
            }
            jobs.spawn(MANAGED.scope((), make(receiver)));
            loop {
                tokio::select! {
                    result = jobs.join_next() => {
                        if matches!(result, Some(Ok(()))) {
                            return;
                        }
                        tracing::error!(worker = name, attempt, "service stopped unexpectedly");
                        break;
                    }
                    cmd = commands.recv() => {
                        let Some(cmd) = cmd else {
                            drop(sender);
                            let _ = jobs.join_next().await;
                            return;
                        };
                        let key = discriminant(&cmd);
                        latest.retain(|(k, _)| *k != key);
                        latest.push((key, cmd.clone()));
                        let _ = sender.send(cmd);
                    }
                }
            }
        }
        let _ = tx.send(Msg::WorkerFailed(name)).await;
    })
}

#[tokio::test]
async fn bounded_restart() {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    let (tx, mut rx) = mpsc::channel(2);
    let count = Arc::new(AtomicUsize::new(0));
    let calls = count.clone();
    spawn("test", tx, move || {
        calls.fetch_add(1, Ordering::Relaxed);
        async { panic!("fixture") }
    })
    .await
    .unwrap();
    assert_eq!(count.load(Ordering::Relaxed), 4);
    assert!(matches!(rx.recv().await, Some(Msg::WorkerFailed("test"))))
}

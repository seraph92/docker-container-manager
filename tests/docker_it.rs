use dcm::{
    docker::{client::connect, *},
    i18n::Lang,
};
#[tokio::test]
#[ignore = "requires dcm-test stack"]
async fn list_stack() {
    let (client, info) = connect(None, Lang::En).await.unwrap();
    assert!(!info.api_version.is_empty() && info.ncpu > 0);
    let items = client.list_containers().await.unwrap();
    let projects = group::group(&items, &[], &group::Local);
    let p = projects
        .iter()
        .find(|p| p.key == ProjectKey::Compose("dcm-test".into()))
        .unwrap();
    assert!(p.files_ok && !p.containers.is_empty());
    assert!(
        items
            .iter()
            .any(|c| c.name == "dcm-test-logger-1" && c.state == ContainerState::Running)
    );
}
#[tokio::test]
#[ignore = "requires dcm-test stack"]
async fn stats_stream() {
    use futures::StreamExt;
    let (client, info) = connect(None, Lang::En).await.unwrap();
    let stream = client.stats("dcm-test-logger-1");
    let sample = tokio::time::timeout(std::time::Duration::from_secs(8), stream.skip(1).next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let stats = stats::compute(&sample, info.ncpu);
    assert!(stats.mem_used > 0 && stats.mem_limit >= stats.mem_used && sample.presystem.is_some());
}

#[tokio::test]
#[ignore = "requires dcm-test stack"]
async fn compose_restart() {
    let (client, _) = connect(None, Lang::En).await.unwrap();
    let items = client.list_containers().await.unwrap();
    let projects = group::group(&items, &[], &group::Local);
    let p = projects
        .iter()
        .find(|p| p.key == ProjectKey::Compose("dcm-test".into()))
        .unwrap();
    assert!(p.files_ok);
    let out = dcm::compose::command(
        "dcm-test",
        p.working_dir.as_ref().unwrap(),
        &p.config_files,
        dcm::jobs::Op::Restart,
        None,
    )
    .arg("tty")
    .output()
    .await
    .unwrap();
    assert!(out.status.success());
}
#[tokio::test]
#[ignore = "requires dcm-test logger; takes three minutes"]
async fn logs_follow() {
    use futures::StreamExt;
    use std::time::{Duration, Instant};
    let (client, _) = connect(None, Lang::En).await.unwrap();
    let mut logs = client.logs(
        "dcm-test-logger-1",
        LogRequest {
            follow: true,
            timestamps: true,
            tail: Some(1),
            since_unix: None,
        },
    );
    let start = Instant::now();
    let mut seen = [false; 2];
    loop {
        let chunk = tokio::time::timeout(Duration::from_secs(6), logs.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        match chunk.stream {
            LogStream::Stdout => seen[0] = true,
            LogStream::Stderr => seen[1] = true,
            _ => {}
        }
        if start.elapsed() > Duration::from_secs(181) {
            break;
        }
    }
    assert_eq!(seen, [true, true]);
}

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
            until_unix: None,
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
#[tokio::test]
#[ignore = "requires dcm-test stack"]
async fn resources_and_project_logs() {
    use resources::*;
    let (client, _) = connect(None, Lang::En).await.unwrap();
    for kind in [Kind::Images, Kind::Volumes, Kind::Networks] {
        let ResultData::Rows(rows) = client.resources(kind, Task::List).await.unwrap() else {
            panic!()
        };
        if kind != Kind::Volumes {
            assert!(
                rows.iter()
                    .any(|r| r.users.iter().any(|n| n.contains("dcm-test-logger")))
            )
        }
    }
    let (tx, mut rx) = tokio::sync::mpsc::channel(10);
    let open = logs::Open {
        session: 1,
        id: "@dcm-test".into(),
        tail: None,
        since: Some(chrono::Utc::now().timestamp() - 5),
        until: Some(chrono::Utc::now().timestamp() as i32),
        sources: ["logger", "ansi"]
            .map(|n| (format!("dcm-test-{n}-1"), n.into()))
            .to_vec(),
    };
    tokio::time::timeout(
        std::time::Duration::from_secs(10),
        logs::follow(client, open, tx),
    )
    .await
    .unwrap();
    let mut output = String::new();
    while let Some(msg) = rx.recv().await {
        if let dcm::app::Msg::Log(logs::LogMsg::Lines(_, lines)) = msg {
            for line in lines {
                output.push_str(&line.plain)
            }
        }
    }
    assert!(
        output.contains("[logger] out") && output.contains("[ansi] red"),
        "{output}"
    );
}

#[tokio::test]
#[ignore = "creates and removes a private test volume on the local Docker engine"]
async fn named_volume_lifecycle() {
    use resources::{Kind::Volumes, ResultData, Task};
    let (client, _) = connect(None, Lang::En).await.unwrap();
    let name = format!(
        "dcm-test-vol-{}-{}",
        std::process::id(),
        chrono::Utc::now().timestamp_micros()
    );
    let create = Task::Volume(name.clone());
    assert!(matches!(
        client.resources(Volumes, create.clone()).await.unwrap(),
        ResultData::Done
    ));
    let listed = client.resources(Volumes, Task::List).await;
    let duplicate = client.resources(Volumes, create).await;
    client
        .resources(Volumes, Task::Delete(name.clone()))
        .await
        .unwrap();
    assert!(
        matches!(listed,Ok(ResultData::Rows(rows)) if rows.iter().any(|r|r.name==name && r.users.is_empty()))
    );
    assert!(matches!(duplicate, Ok(ResultData::ExistingVolume)));
}

#[tokio::test]
#[ignore = "requires dcm-test stack"]
async fn service_up_preserves_other_service_id() {
    let (client, _) = connect(None, Lang::En).await.unwrap();
    let before = client.list_containers().await.unwrap();
    let other_id = before
        .iter()
        .find(|c| c.name == "dcm-test-logger-1")
        .expect("dcm-test-logger-1 must be running")
        .id
        .clone();
    let dir = std::path::Path::new("tests/fixtures/compose/dcm-test");
    let mut cmd = dcm::compose::command(
        "dcm-test",
        dir,
        &[dir.join("compose.yml")],
        dcm::jobs::Op::Up,
        None,
    );
    cmd.arg("--").arg("tty");
    let status = cmd.status().await.unwrap();
    assert!(status.success());
    let after = client.list_containers().await.unwrap();
    let other_after = after
        .iter()
        .find(|c| c.name == "dcm-test-logger-1")
        .unwrap()
        .id
        .clone();
    assert_eq!(other_id, other_after);
}

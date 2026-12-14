use super::model::*;
use bollard::models::{ContainerSummary, EventMessage};

fn health(s: &str) -> Health {
    match s {
        "healthy" => Health::Healthy,
        "unhealthy" => Health::Unhealthy,
        "starting" => Health::Starting,
        _ => Health::None,
    }
}
pub fn container(raw: ContainerSummary) -> Option<ContainerInfo> {
    let id = raw.id?;
    let name = raw
        .names
        .unwrap_or_default()
        .into_iter()
        .next()
        .unwrap_or_else(|| id.clone())
        .trim_start_matches('/')
        .to_owned();
    let labels = raw.labels.unwrap_or_default();
    let get = |k: &str| {
        labels
            .get(&format!("com.docker.compose.{k}"))
            .filter(|v| !v.is_empty())
            .cloned()
    };
    let compose = get("project").map(|project| ComposeMeta {
        project,
        service: get("service").unwrap_or_default(),
        working_dir: get("project.working_dir").map(Into::into),
        config_files: get("project.config_files")
            .unwrap_or_default()
            .split(',')
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(Into::into)
            .collect(),
        container_number: get("container-number").and_then(|n| n.parse().ok()),
        oneoff: get("oneoff").is_some_and(|v| v.eq_ignore_ascii_case("true")),
    });
    let mut ports: Vec<_> = raw
        .ports
        .unwrap_or_default()
        .into_iter()
        .map(|p| PortMapping {
            ip: p.ip,
            private: p.private_port,
            public: p.public_port,
            proto: p.typ.map(|t| t.to_string()).unwrap_or_default(),
        })
        .collect();
    ports.sort_by(|a, b| {
        (a.public, a.private, &a.proto, &a.ip).cmp(&(b.public, b.private, &b.proto, &b.ip))
    });
    ports.dedup_by(|a, b| (a.public, a.private, &a.proto) == (b.public, b.private, &b.proto));
    use ContainerState::*;
    let state = match raw.state.map(|s| s.to_string()).as_deref() {
        Some("running") => Running,
        Some("paused") => Paused,
        Some("restarting") => Restarting,
        Some("created") => Created,
        Some("removing") => Removing,
        Some("exited") => Exited,
        Some("dead") => Dead,
        _ => Unknown,
    };
    let status_text = raw.status.unwrap_or_default();
    let health = raw
        .health
        .and_then(|h| h.status)
        .map(|h| health(h.as_ref()))
        .unwrap_or_else(|| {
            health(status_text.rsplit_once('(').map_or("", |(_, h)| {
                h.trim_end_matches(')').trim_start_matches("health: ")
            }))
        });
    Some(ContainerInfo {
        id,
        name,
        compose,
        state,
        ports,
        health,
        status_text,
        image: raw.image.unwrap_or_default(),
        created: raw.created.unwrap_or_default(),
        tty: None,
    })
}

pub fn event(raw: EventMessage) -> Option<DockerEvent> {
    let action = raw.action?;
    if action.starts_with("exec_") {
        return None;
    }
    let actor = raw.actor?;
    let id = actor.id?;
    let mut attrs = actor.attributes.unwrap_or_default();
    let name = attrs.remove("name").unwrap_or_default();
    use DockerEvent::*;
    Some(match action.as_str() {
        "die" => ContainerDied {
            id,
            name,
            exit_code: attrs.get("exitCode").and_then(|v| v.parse().ok()),
        },
        "oom" => ContainerOom { id, name },
        s if s.starts_with("health_status: ") => HealthChanged {
            id,
            name,
            health: health(s.trim_start_matches("health_status: ")),
        },
        _ => ContainerChanged { id, action },
    })
}
pub fn inspect(r: bollard::models::ContainerInspectResponse) -> ContainerDetail {
    let cfg = r.config.unwrap_or_default();
    let state = r.state.unwrap_or_default();
    let host = r.host_config.unwrap_or_default();
    let net = r.network_settings.unwrap_or_default();
    let mut labels: Vec<_> = cfg.labels.unwrap_or_default().into_iter().collect();
    labels.sort();
    let mut networks: Vec<_> = net
        .networks
        .unwrap_or_default()
        .into_iter()
        .map(|(name, n)| NetInfo {
            name,
            ip: n.ip_address.unwrap_or_default(),
            gateway: n.gateway.unwrap_or_default(),
            mac: n.mac_address.unwrap_or_default(),
            aliases: n.aliases.unwrap_or_default(),
        })
        .collect();
    networks.sort_by(|a, b| a.name.cmp(&b.name));
    let mut ports = vec![];
    for (key, bindings) in net.ports.unwrap_or_default() {
        let Some((p, proto)) = key.split_once('/') else {
            continue;
        };
        let Ok(private) = p.parse() else { continue };
        let mut bindings = bindings.unwrap_or_default();
        if bindings.is_empty() {
            bindings.push(Default::default())
        }
        for b in bindings {
            ports.push(PortMapping {
                private,
                proto: proto.into(),
                ip: b.host_ip,
                public: b.host_port.and_then(|s| s.parse().ok()),
            })
        }
    }
    ports.sort_by_key(|p| (p.public, p.private));
    ContainerDetail {
        id: r.id.unwrap_or_default(),
        name: r.name.unwrap_or_default().trim_start_matches('/').into(),
        image: cfg.image.unwrap_or_default(),
        created: r.created.unwrap_or_default(),
        started_at: state.started_at,
        finished_at: state.finished_at,
        restart_policy: host
            .restart_policy
            .and_then(|v| v.name)
            .map(|v| v.to_string())
            .unwrap_or_default(),
        restart_count: r.restart_count.unwrap_or_default(),
        entrypoint: cfg.entrypoint.unwrap_or_default(),
        cmd: cfg.cmd.unwrap_or_default(),
        working_dir: cfg.working_dir.unwrap_or_default(),
        user: cfg.user.unwrap_or_default(),
        env: cfg
            .env
            .unwrap_or_default()
            .into_iter()
            .map(|s| {
                s.split_once('=')
                    .map_or_else(|| (s.clone(), String::new()), |(k, v)| (k.into(), v.into()))
            })
            .collect(),
        mounts: r
            .mounts
            .unwrap_or_default()
            .into_iter()
            .map(|m| MountInfo {
                kind: m.typ.map(|t| t.to_string()).unwrap_or_default(),
                source: m.source.unwrap_or_default(),
                destination: m.destination.unwrap_or_default(),
                mode: m.mode.unwrap_or_default(),
                rw: m.rw.unwrap_or_default(),
            })
            .collect(),
        networks,
        ports,
        labels,
        tty: cfg.tty.unwrap_or(false),
        exit_code: state.exit_code,
        oom_killed: state.oom_killed.unwrap_or_default(),
    }
}
#[test]
fn env_split() {
    let raw = bollard::models::ContainerInspectResponse {
        config: Some(bollard::models::ContainerConfig {
            env: Some(vec!["A=value=1".into()]),
            ..Default::default()
        }),
        ..Default::default()
    };
    assert_eq!(inspect(raw).env, [("A".into(), "value=1".into())])
}

#[cfg(test)]
mod tests {
    use super::*;
    use bollard::models::EventActor;
    #[test]
    fn events() {
        let e = |s: &str| {
            event(EventMessage {
                action: Some(s.into()),
                actor: Some(EventActor {
                    id: Some("a".into()),
                    attributes: Some([("exitCode".into(), "3".into())].into()),
                }),
                ..Default::default()
            })
        };
        assert!(e("exec_start: sh").is_none());
        assert!(matches!(
            e("die"),
            Some(DockerEvent::ContainerDied {
                exit_code: Some(3),
                ..
            })
        ));
        assert!(matches!(e("oom"), Some(DockerEvent::ContainerOom { .. })));
        assert!(matches!(
            e("health_status: unhealthy"),
            Some(DockerEvent::HealthChanged {
                health: Health::Unhealthy,
                ..
            })
        ));
        assert!(matches!(
            e("start"),
            Some(DockerEvent::ContainerChanged { .. })
        ));
    }
    #[test]
    fn metadata() {
        let c = container(ContainerSummary {
            id: Some("a".into()),
            names: Some(vec!["/web".into()]),
            labels: Some(
                [
                    ("com.docker.compose.project".into(), "p".into()),
                    (
                        "com.docker.compose.project.config_files".into(),
                        "/a, /b, ".into(),
                    ),
                    ("com.docker.compose.oneoff".into(), "True".into()),
                ]
                .into(),
            ),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(c.name, "web");
        let meta = c.compose.unwrap();
        assert!(meta.oneoff);
        assert_eq!(
            meta.config_files,
            [std::path::Path::new("/a"), std::path::Path::new("/b")]
        );
    }
}

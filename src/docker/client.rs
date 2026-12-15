use super::{convert, *};
use crate::i18n::{Key, Lang, trf};
use bollard::{
    Docker,
    query_parameters::{EventsOptionsBuilder, ListContainersOptionsBuilder},
};
use futures::{StreamExt, stream::BoxStream};
use serde::Deserialize;
use std::{
    collections::HashMap,
    io,
    path::{Path, PathBuf},
};

#[derive(Clone)]
pub struct BollardDocker(pub(super) Docker, pub(super) PathBuf);

#[derive(Deserialize)]
struct DockerConfig {
    #[serde(rename = "currentContext", default)]
    current_context: String,
}

#[derive(Deserialize)]
struct ContextMeta {
    #[serde(rename = "Name", default)]
    name: String,
    #[serde(rename = "Endpoints", default)]
    endpoints: HashMap<String, ContextEndpoint>,
}

#[derive(Deserialize, Default)]
struct ContextEndpoint {
    #[serde(rename = "Host", default)]
    host: String,
}

#[derive(Debug, PartialEq, Eq)]
struct SocketCandidates {
    paths: Vec<PathBuf>,
    pass_to_cli: bool,
}

fn context_socket(
    config_dir: &Path,
    context_name: &str,
    lang: Lang,
) -> Result<Option<PathBuf>, String> {
    let meta_dir = config_dir.join("contexts/meta");
    let Ok(entries) = std::fs::read_dir(&meta_dir) else {
        return Ok(None);
    };
    for entry in entries.flatten() {
        let meta_path = entry.path().join("meta.json");
        let Ok(raw) = std::fs::read_to_string(&meta_path) else {
            continue;
        };
        let Ok(meta) = serde_json::from_str::<ContextMeta>(&raw) else {
            continue;
        };
        if meta.name == context_name {
            let Some(host) = meta
                .endpoints
                .get("docker")
                .map(|e| e.host.trim())
                .filter(|h| !h.is_empty())
            else {
                return Ok(None);
            };
            let path = host
                .strip_prefix("unix://")
                .ok_or_else(|| trf(lang, Key::StartUnsupportedHost, &[("host", host)]))?;
            return Ok(Some(PathBuf::from(path)));
        }
    }
    Ok(None)
}

fn active_context(docker_context: Option<&str>, config_dir: Option<&Path>) -> Option<String> {
    if let Some(ctx) = docker_context.map(str::trim).filter(|s| !s.is_empty()) {
        return Some(ctx.to_owned());
    }
    let config_path = config_dir?.join("config.json");
    let raw = std::fs::read_to_string(config_path).ok()?;
    let cfg = serde_json::from_str::<DockerConfig>(&raw).ok()?;
    let ctx = cfg.current_context.trim();
    (!ctx.is_empty()).then(|| ctx.to_owned())
}

fn resolve_candidates(
    socket: Option<&Path>,
    docker_host: Option<&str>,
    docker_context: Option<&str>,
    docker_config_dir: Option<&Path>,
    home: Option<&Path>,
    lang: Lang,
) -> Result<SocketCandidates, String> {
    if let Some(p) = socket {
        return Ok(SocketCandidates {
            paths: vec![p.to_path_buf()],
            pass_to_cli: true,
        });
    }
    if let Some(host) = docker_host.map(str::trim).filter(|s| !s.is_empty()) {
        let path = host
            .strip_prefix("unix://")
            .ok_or_else(|| trf(lang, Key::StartUnsupportedHost, &[("host", host)]))?;
        return Ok(SocketCandidates {
            paths: vec![PathBuf::from(path)],
            pass_to_cli: false,
        });
    }
    if let Some(ctx) = active_context(docker_context, docker_config_dir)
        && ctx != "default"
        && let Some(dir) = docker_config_dir
        && let Some(path) = context_socket(dir, &ctx, lang)?
    {
        return Ok(SocketCandidates {
            paths: vec![path],
            pass_to_cli: false,
        });
    }
    let mut paths = vec![PathBuf::from("/var/run/docker.sock")];
    if let Some(home) = home {
        for rel in [
            ".docker/run/docker.sock",
            ".orbstack/run/docker.sock",
            ".colima/default/docker.sock",
            ".rd/docker.sock",
            ".docker/desktop/docker.sock",
        ] {
            paths.push(home.join(rel));
        }
    }
    Ok(SocketCandidates {
        paths,
        pass_to_cli: true,
    })
}

pub async fn connect(
    socket: Option<&Path>,
    lang: Lang,
) -> Result<(BollardDocker, EngineInfo), String> {
    let (client, info, _) = connect_with_socket(socket, lang).await?;
    Ok((client, info))
}

#[derive(Debug, thiserror::Error)]
pub enum ConnectError {
    #[error("{message}")]
    Permission { path: PathBuf, message: String },
    #[error("{0}")]
    Other(String),
}
impl From<String> for ConnectError {
    fn from(message: String) -> Self {
        Self::Other(message)
    }
}
pub async fn connect_with_socket(
    socket: Option<&Path>,
    lang: Lang,
) -> Result<(BollardDocker, EngineInfo, Option<PathBuf>), String> {
    try_connect(socket, lang).await.map_err(|e| e.to_string())
}
pub async fn try_connect(
    socket: Option<&Path>,
    lang: Lang,
) -> Result<(BollardDocker, EngineInfo, Option<PathBuf>), ConnectError> {
    let host = std::env::var("DOCKER_HOST").ok();
    let context = std::env::var("DOCKER_CONTEXT").ok();
    let home = directories::BaseDirs::new().map(|d| d.home_dir().to_path_buf());
    let docker_config = std::env::var_os("DOCKER_CONFIG")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| home.as_ref().map(|h| h.join(".docker")));
    let candidates = resolve_candidates(
        socket,
        host.as_deref(),
        context.as_deref(),
        docker_config.as_deref(),
        home.as_deref(),
        lang,
    )?;
    let failure = |err: String| trf(lang, Key::StartOther, &[("err", &err)]);
    let mut connected_path = None;
    for candidate in &candidates.paths {
        match tokio::net::UnixStream::connect(candidate).await {
            Ok(_) => {
                connected_path = Some(candidate.clone());
                break;
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => {
                let path = candidate.to_string_lossy();
                if e.kind() == io::ErrorKind::PermissionDenied {
                    #[cfg(target_os = "macos")]
                    let key = Key::StartPermissionMacos;
                    #[cfg(not(target_os = "macos"))]
                    let key = Key::StartPermission;
                    return Err(ConnectError::Permission {
                        path: candidate.clone(),
                        message: trf(lang, key, &[("path", &path)]),
                    });
                }
                return Err(failure(e.to_string()).into());
            }
        }
    }
    let Some(path) = connected_path else {
        let primary = candidates
            .paths
            .first()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| "/var/run/docker.sock".into());
        return Err(trf(lang, Key::StartSocketMissing, &[("path", &primary)]).into());
    };
    let path_str = path.to_string_lossy();
    let client = BollardDocker(
        Docker::connect_with_unix(&path_str, 120, bollard::API_DEFAULT_VERSION)
            .map_err(|e| failure(e.to_string()))?
            .negotiate_version()
            .await
            .map_err(|e| failure(e.to_string()))?,
        path.clone(),
    );
    client.ping().await.map_err(|e| failure(e.to_string()))?;
    let info = client
        .engine_info()
        .await
        .map_err(|e| failure(e.to_string()))?;
    let cli_socket = if candidates.pass_to_cli && path != Path::new("/var/run/docker.sock") {
        Some(path)
    } else {
        socket.map(Path::to_path_buf)
    };
    tracing::info!(version = info.version, "connected");
    Ok((client, info, cli_socket))
}

impl DockerApi for BollardDocker {
    async fn ping(&self) -> Response<()> {
        self.0.ping().await?;
        Ok(())
    }
    async fn control(&self, id: &str, op: crate::jobs::Op) -> Response<()> {
        use crate::jobs::Op;
        match op {
            Op::Start => self.0.start_container(id, None).await.map(|_| ())?,
            Op::Stop => self.0.stop_container(id, None).await.map(|_| ())?,
            Op::Restart => self.0.restart_container(id, None).await.map(|_| ())?,
            Op::Remove => {
                self.0
                    .remove_container(
                        id,
                        None::<bollard::query_parameters::RemoveContainerOptions>,
                    )
                    .await?
            }
            Op::Kill => {
                self.0
                    .kill_container(
                        id,
                        Some(
                            bollard::query_parameters::KillContainerOptionsBuilder::default()
                                .signal("SIGKILL")
                                .build(),
                        ),
                    )
                    .await?
            }
            _ => return Err(DockerError::Other("compose".into())),
        }
        Ok(())
    }
    async fn inspect(&self, id: &str) -> Response<ContainerDetail> {
        Ok(convert::inspect(self.0.inspect_container(id, None).await?))
    }
    async fn top(&self, id: &str) -> Response<ProcessTable> {
        let raw = self.0.top_processes(id, None).await?;
        Ok(ProcessTable {
            titles: raw.titles.unwrap_or_default(),
            rows: raw.processes.unwrap_or_default(),
        })
    }
    async fn engine_info(&self) -> Response<EngineInfo> {
        let v = self.0.version().await?;
        let i = self.0.info().await?;
        Ok(EngineInfo {
            version: v.version.unwrap_or_default(),
            api_version: v.api_version.unwrap_or_default(),
            ncpu: i.ncpu.unwrap_or_default() as u32,
            mem_total: i.mem_total.unwrap_or_default() as u64,
        })
    }
    async fn list_containers(&self) -> Response<Vec<ContainerInfo>> {
        let options = ListContainersOptionsBuilder::default().all(true).build();
        Ok(self
            .0
            .list_containers(Some(options))
            .await?
            .into_iter()
            .filter_map(convert::container)
            .collect())
    }
    fn stats(&self, id: &str) -> BoxStream<'static, Response<stats::RawStats>> {
        self.0
            .stats(
                id,
                Some(
                    bollard::query_parameters::StatsOptionsBuilder::default()
                        .stream(true)
                        .build(),
                ),
            )
            .map(|s| s.map(stats::RawStats::from).map_err(Into::into))
            .boxed()
    }
    fn logs(&self, id: &str, req: LogRequest) -> BoxStream<'static, Response<LogChunk>> {
        use bollard::{container::LogOutput, query_parameters::LogsOptionsBuilder};
        let mut opts = LogsOptionsBuilder::default()
            .stdout(true)
            .stderr(true)
            .follow(req.follow)
            .timestamps(req.timestamps)
            .tail(&req.tail.map_or_else(|| "all".into(), |n| n.to_string()));
        if let Some(end) = req.until_unix {
            opts = opts.until(end)
        }
        if let Some(since) = req.since_unix {
            opts = opts.since(since.clamp(0, i32::MAX as i64) as i32)
        }
        self.0
            .logs(id, Some(opts.build()))
            .map(|result| {
                let (stream, bytes) = match result? {
                    LogOutput::StdOut { message } => (LogStream::Stdout, message),
                    LogOutput::StdErr { message } => (LogStream::Stderr, message),
                    LogOutput::Console { message } | LogOutput::StdIn { message } => {
                        (LogStream::Console, message)
                    }
                };
                Ok(LogChunk {
                    stream,
                    bytes: bytes.to_vec(),
                })
            })
            .boxed()
    }
    fn events(&self) -> BoxStream<'static, Response<DockerEvent>> {
        let options = EventsOptionsBuilder::default()
            .filters(&HashMap::from([("type", vec!["container"])]))
            .build();
        self.0
            .events(Some(options))
            .filter_map(|e| {
                futures::future::ready(e.map(convert::event).map_err(Into::into).transpose())
            })
            .boxed()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn socket_and_host_precedence() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        assert_eq!(
            resolve_candidates(
                Some(Path::new("/tmp/cli.sock")),
                Some("unix:///tmp/env.sock"),
                Some("colima"),
                Some(home),
                Some(home),
                Lang::En,
            )
            .unwrap(),
            SocketCandidates {
                paths: vec![PathBuf::from("/tmp/cli.sock")],
                pass_to_cli: true,
            }
        );
        assert_eq!(
            resolve_candidates(
                None,
                Some("unix:///tmp/env.sock"),
                Some("colima"),
                Some(home),
                Some(home),
                Lang::En,
            )
            .unwrap(),
            SocketCandidates {
                paths: vec![PathBuf::from("/tmp/env.sock")],
                pass_to_cli: false,
            }
        );
        assert!(
            resolve_candidates(
                None,
                Some("tcp://127.0.0.1:2375"),
                None,
                None,
                None,
                Lang::En
            )
            .is_err()
        );
    }

    #[test]
    fn context_and_fallback_candidates() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        let docker_cfg = home.join(".docker");
        let meta_dir = docker_cfg.join("contexts/meta/abc123");
        std::fs::create_dir_all(&meta_dir).unwrap();
        std::fs::write(
            docker_cfg.join("config.json"),
            r#"{"currentContext":"orbstack"}"#,
        )
        .unwrap();
        std::fs::write(
            meta_dir.join("meta.json"),
            r#"{"Name":"orbstack","Endpoints":{"docker":{"Host":"unix:///Users/test/.orbstack/run/docker.sock"}}}"#,
        )
        .unwrap();

        assert_eq!(
            resolve_candidates(None, None, None, Some(&docker_cfg), Some(home), Lang::En).unwrap(),
            SocketCandidates {
                paths: vec![PathBuf::from("/Users/test/.orbstack/run/docker.sock")],
                pass_to_cli: false,
            }
        );

        let ssh_meta = docker_cfg.join("contexts/meta/def456");
        std::fs::create_dir_all(&ssh_meta).unwrap();
        std::fs::write(
            ssh_meta.join("meta.json"),
            r#"{"Name":"remote","Endpoints":{"docker":{"Host":"ssh://example"}}}"#,
        )
        .unwrap();
        assert!(
            resolve_candidates(
                None,
                None,
                Some("remote"),
                Some(&docker_cfg),
                Some(home),
                Lang::En
            )
            .is_err()
        );

        let fallback = resolve_candidates(
            None,
            None,
            Some("default"),
            Some(&docker_cfg),
            Some(home),
            Lang::En,
        )
        .unwrap();
        assert!(fallback.pass_to_cli);
        assert_eq!(
            fallback.paths,
            vec![
                PathBuf::from("/var/run/docker.sock"),
                home.join(".docker/run/docker.sock"),
                home.join(".orbstack/run/docker.sock"),
                home.join(".colima/default/docker.sock"),
                home.join(".rd/docker.sock"),
                home.join(".docker/desktop/docker.sock"),
            ]
        );
    }
}

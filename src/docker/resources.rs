use super::{DockerError, Response, client::BollardDocker};
use bollard::{models::*, query_parameters::*};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Images,
    Volumes,
    Networks,
}
#[derive(Clone, Debug, Default)]
pub struct Row {
    pub id: String,
    pub name: String,
    pub details: String,
    pub users: Vec<String>,
    pub digests: Vec<String>,
    pub compose_build: bool,
}
#[derive(Clone, Debug)]
pub enum Task {
    List,
    Prune,
    Delete(String),
    Volume(String),
    Bridge(String),
    Link(String, String, bool),
    Pull(String),
    Check(Row),
    Search(String),
    Tags(String),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TagError {
    HubOnly,
    Invalid,
}

pub fn hub_repo(name: &str) -> Result<String, TagError> {
    let trimmed = name
        .strip_prefix("docker.io/")
        .or_else(|| name.strip_prefix("index.docker.io/"))
        .unwrap_or(name);
    if super::registry::registry(trimmed) != Some("docker.io") {
        return Err(TagError::HubOnly);
    }
    let without_digest = trimmed.split_once('@').map_or(trimmed, |(left, _)| left);
    let without_tag = without_digest
        .split_once(':')
        .map_or(without_digest, |(left, _)| left);
    let full = if without_tag.contains('/') {
        without_tag.to_owned()
    } else {
        format!("library/{without_tag}")
    };
    let parts: Vec<&str> = full.split('/').collect();
    if parts.len() != 2 {
        return Err(TagError::Invalid);
    }
    static SEGMENT: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let re = SEGMENT.get_or_init(|| {
        regex::Regex::new(r"^[a-z0-9]+(?:[._-][a-z0-9]+)*$").expect("constant regex is valid")
    });
    if parts.iter().all(|part| re.is_match(part)) {
        Ok(full)
    } else {
        Err(TagError::Invalid)
    }
}

pub enum ResultData {
    Rows(Vec<Row>),
    Updated(bool),
    RegistryDenied(String),
    LocalBuild,
    NoTag,
    NoDigest,
    InvalidVolume,
    ExistingVolume,
    TagError(TagError),
    CurlMissing,
    Done,
}

pub fn valid_volume(name: &str) -> bool {
    name.len() >= 2
        && name.as_bytes()[0].is_ascii_alphanumeric()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
}

// Only infer a local build for Compose's generated repository name.
// A tagged build with an explicit registry remains eligible for remote checks.
fn generated_tag(tag: &str, labels: &std::collections::HashMap<String, String>) -> bool {
    let (Some(project), Some(service)) = (
        labels.get("com.docker.compose.project"),
        labels.get("com.docker.compose.service"),
    ) else {
        return false;
    };
    !project.is_empty() && !service.is_empty() && tag == format!("{project}-{service}:latest")
}

impl BollardDocker {
    pub async fn resources(&self, kind: Kind, task: Task) -> Response<ResultData> {
        use Kind::*;
        let api = &self.0;
        match task {
            Task::List => {
                let containers = api
                    .list_containers(Some(
                        ListContainersOptionsBuilder::default().all(true).build(),
                    ))
                    .await?;
                let mut rows = vec![];
                match kind {
                    Images => {
                        for i in api.list_images(None::<ListImagesOptions>).await? {
                            rows.push(Row {
                                compose_build: i
                                    .repo_tags
                                    .first()
                                    .is_some_and(|name| generated_tag(name, &i.labels)),
                                name: i.repo_tags.first().cloned().unwrap_or_else(|| i.id.clone()),
                                details: format!(
                                    "{} MiB   {}   {}",
                                    i.size / 1048576,
                                    i.repo_tags.join(", "),
                                    i.repo_digests.join(", ")
                                ),
                                id: i.id,
                                digests: i.repo_digests,
                                ..Default::default()
                            })
                        }
                    }
                    Volumes => {
                        for v in api
                            .list_volumes(None::<ListVolumesOptions>)
                            .await?
                            .volumes
                            .unwrap_or_default()
                        {
                            rows.push(Row {
                                name: v.name.clone(),
                                id: v.name,
                                details: format!("{}   {}", v.driver, v.mountpoint),
                                ..Default::default()
                            })
                        }
                    }
                    Networks => {
                        for n in api.list_networks(None::<ListNetworksOptions>).await? {
                            let ranges = n
                                .ipam
                                .and_then(|i| i.config)
                                .unwrap_or_default()
                                .into_iter()
                                .map(|r| {
                                    format!(
                                        "{} → {}",
                                        r.subnet.unwrap_or_default(),
                                        r.gateway.unwrap_or_default()
                                    )
                                })
                                .collect::<Vec<_>>();
                            rows.push(Row {
                                name: n.name.unwrap_or_default(),
                                id: n.id.unwrap_or_default(),
                                details: format!(
                                    "{}   {}",
                                    n.driver.unwrap_or_default(),
                                    ranges.join(", ")
                                ),
                                ..Default::default()
                            })
                        }
                    }
                }
                for row in &mut rows {
                    for c in &containers {
                        let used = match kind {
                            Images => c.image_id.as_ref() == Some(&row.id),
                            Volumes => c
                                .mounts
                                .iter()
                                .flatten()
                                .any(|m| m.name.as_ref() == Some(&row.id)),
                            Networks => c
                                .network_settings
                                .as_ref()
                                .and_then(|s| s.networks.as_ref())
                                .is_some_and(|n| n.contains_key(&row.name)),
                        };
                        if used {
                            row.users.extend(c.names.iter().flatten().cloned())
                        }
                    }
                }
                rows.sort_by(|a, b| a.name.cmp(&b.name));
                return Ok(ResultData::Rows(rows));
            }
            Task::Prune => match kind {
                Images => {
                    api.prune_images(None::<PruneImagesOptions>).await?;
                }
                Networks => {
                    api.prune_networks(None::<PruneNetworksOptions>).await?;
                }
                Volumes => {
                    api.prune_volumes(None::<PruneVolumesOptions>).await?;
                }
            },
            Task::Delete(id) => match kind {
                Images => {
                    api.remove_image(&id, None::<RemoveImageOptions>, None)
                        .await?;
                }
                Volumes => {
                    api.remove_volume(&id, None::<RemoveVolumeOptions>).await?;
                }
                Networks => api.remove_network(&id).await?,
            },
            Task::Volume(name) => {
                if !valid_volume(&name) {
                    return Ok(ResultData::InvalidVolume);
                }
                // Docker create is idempotent. Report an existing name instead of
                // presenting a pre-existing data volume as newly created.
                match api.inspect_volume(&name).await {
                    Ok(_) => return Ok(ResultData::ExistingVolume),
                    Err(bollard::errors::Error::DockerResponseServerError {
                        status_code: 404,
                        ..
                    }) => {}
                    Err(e) => return Err(e.into()),
                }
                api.create_volume(VolumeCreateRequest {
                    name: Some(name),
                    driver: Some("local".into()),
                    ..Default::default()
                })
                .await?;
            }
            Task::Bridge(name) => {
                api.create_network(NetworkCreateRequest {
                    name,
                    driver: Some("bridge".into()),
                    ..Default::default()
                })
                .await?;
            }
            Task::Link(id, container, true) => {
                api.connect_network(
                    &id,
                    NetworkConnectRequest {
                        container,
                        endpoint_config: None,
                    },
                )
                .await?
            }
            Task::Link(id, container, false) => {
                api.disconnect_network(
                    &id,
                    NetworkDisconnectRequest {
                        container,
                        force: Some(false),
                    },
                )
                .await?
            }
            Task::Check(row) => return self.check_image(row).await,
            Task::Pull(name) => return self.pull_image(&name).await,
            Task::Search(term) => {
                let hits = api
                    .search_images(
                        SearchImagesOptionsBuilder::default()
                            .term(&term)
                            .limit(30)
                            .build(),
                    )
                    .await?;
                return Ok(ResultData::Rows(
                    hits.into_iter()
                        .map(|i| Row {
                            name: i.name.unwrap_or_default(),
                            details: i.description.unwrap_or_default(),
                            ..Default::default()
                        })
                        .collect(),
                ));
            }
            Task::Tags(name) => {
                let repo = match hub_repo(&name) {
                    Ok(r) => r,
                    Err(e) => return Ok(ResultData::TagError(e)),
                };
                let url =
                    format!("https://hub.docker.com/v2/repositories/{repo}/tags?page_size=100");
                let output = match tokio::process::Command::new("curl")
                    .args(["-q", "-gfsS", "--max-time", "15", &url])
                    .kill_on_drop(true)
                    .output()
                    .await
                {
                    Ok(out) => out,
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                        return Ok(ResultData::CurlMissing);
                    }
                    Err(e) => return Err(DockerError::Other(e.to_string())),
                };
                if !output.status.success() {
                    return Err(DockerError::Other(
                        String::from_utf8_lossy(&output.stderr).into(),
                    ));
                }
                let data: serde_json::Value = serde_json::from_slice(&output.stdout)
                    .map_err(|e| DockerError::Other(e.to_string()))?;
                return Ok(ResultData::Rows(
                    data["results"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|r| {
                            Some(Row {
                                name: format!("{name}:{}", r["name"].as_str()?),
                                ..Default::default()
                            })
                        })
                        .collect(),
                ));
            }
        }
        Ok(ResultData::Done)
    }
}
#[test]
fn volume_names() {
    for good in ["v1", "db.data", "redis-cache_2"] {
        assert!(valid_volume(good))
    }
    for bad in ["", "x", "-a", "db data", "../db", "db:one", "_x"] {
        assert!(!valid_volume(bad))
    }
}

#[test]
fn hub_repo_validation() {
    assert_eq!(hub_repo("nginx"), Ok("library/nginx".into()));
    assert_eq!(hub_repo("docker.io/nginx:1.25"), Ok("library/nginx".into()));
    assert_eq!(hub_repo("org/app:1"), Ok("org/app".into()));
    assert_eq!(hub_repo("org/app@sha256:abc"), Ok("org/app".into()));
    assert_eq!(hub_repo("ghcr.io/a/b"), Err(TagError::HubOnly));
    assert_eq!(hub_repo("localhost:5000/a"), Err(TagError::HubOnly));
    for bad in ["a/b/c", "A/b", "a?x", ""] {
        assert_eq!(hub_repo(bad), Err(TagError::Invalid), "input: {bad}");
    }
}

#[test]
fn compose_default_tag_requires_both_labels() {
    let labels = std::collections::HashMap::from([
        ("com.docker.compose.project".to_owned(), "shop".to_owned()),
        (
            "com.docker.compose.service".to_owned(),
            "backend".to_owned(),
        ),
    ]);
    assert!(generated_tag("shop-backend:latest", &labels));
    assert!(!generated_tag("shop-backend:latest", &Default::default()));
    assert!(!generated_tag("example.com/shop-backend:latest", &labels));
    assert!(!generated_tag("shop-backend:stable", &labels));
}

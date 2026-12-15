use super::{DockerError, Response, client::BollardDocker};
use bollard::{models::*, query_parameters::*};
use futures::TryStreamExt;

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
}
#[derive(Clone, Debug)]
pub enum Task {
    List,
    Prune,
    Delete(String),
    Bridge(String),
    Link(String, String, bool),
    Pull(String),
    Check(Row),
    Search(String),
    Tags(String),
}
pub enum ResultData {
    Rows(Vec<Row>),
    Updated(bool),
    Done,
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
            Task::Check(row) => {
                let digest = api
                    .inspect_registry_image(&row.name, None)
                    .await?
                    .descriptor
                    .digest;
                return Ok(ResultData::Updated(!row.digests.iter().any(|d| {
                    d.split_once('@')
                        .is_some_and(|(_, v)| Some(v) == digest.as_deref())
                })));
            }
            Task::Pull(name) => {
                let (repo, tag) = name
                    .rsplit_once(':')
                    .filter(|(_, t)| !t.contains('/'))
                    .unwrap_or((&name, "latest"));
                let mut stream = api.create_image(
                    Some(
                        CreateImageOptionsBuilder::default()
                            .from_image(repo)
                            .tag(tag)
                            .build(),
                    ),
                    None,
                    None,
                );
                while let Some(info) = stream.try_next().await? {
                    if let Some(err) = info.error_detail {
                        return Err(DockerError::Other(err.message.unwrap_or_default()));
                    }
                }
            }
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
                let repo = if name.contains('/') {
                    name.clone()
                } else {
                    format!("library/{name}")
                };
                let url =
                    format!("https://hub.docker.com/v2/repositories/{repo}/tags?page_size=100");
                let output = tokio::process::Command::new("curl")
                    .args(["-q", "-gfsS", "--max-time", "15", &url])
                    .kill_on_drop(true)
                    .output()
                    .await
                    .map_err(|e| DockerError::Other(e.to_string()))?;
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

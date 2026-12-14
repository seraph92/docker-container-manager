use super::*;
use std::{
    io,
    path::{Path, PathBuf},
};
use tokio::io::AsyncReadExt;
#[derive(Clone)]
pub enum Fetch {
    Inspect(String),
    Top(String),
    Yaml(ProjectKey, Vec<PathBuf>),
}
pub struct YamlFile {
    pub path: PathBuf,
    pub content: io::Result<(Vec<String>, bool)>,
}
pub enum Data {
    Inspect(String, Response<Box<ContainerDetail>>),
    Top(String, Response<ProcessTable>),
    Yaml(ProjectKey, Vec<YamlFile>),
}
async fn read_yaml(path: &Path) -> io::Result<(Vec<String>, bool)> {
    const MAX: usize = 1024 * 1024;
    let mut bytes = vec![];
    let file = tokio::fs::File::open(path).await?;
    file.take(MAX as u64 + 1).read_to_end(&mut bytes).await?;
    let truncated = bytes.len() > MAX;
    bytes.truncate(MAX);
    Ok((
        String::from_utf8_lossy(&bytes)
            .lines()
            .map(crate::text::plain)
            .collect(),
        truncated,
    ))
}
pub async fn fetch<D: DockerApi>(api: D, req: Fetch) -> Data {
    match req {
        Fetch::Inspect(id) => {
            let result = api.inspect(&id).await.map(Box::new);
            Data::Inspect(id, result)
        }
        Fetch::Top(id) => {
            tracing::debug!("fetching top");
            let result = api.top(&id).await;
            Data::Top(id, result)
        }
        Fetch::Yaml(key, files) => {
            let mut result = vec![];
            for path in files {
                let content = read_yaml(&path).await;
                result.push(YamlFile { path, content })
            }
            Data::Yaml(key, result)
        }
    }
}
#[tokio::test]
async fn yaml_limit() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("x");
    std::fs::write(&p, vec![b'x'; 1024 * 1024 + 8]).unwrap();
    let (lines, cut) = read_yaml(&p).await.unwrap();
    assert!(cut);
    assert_eq!(lines[0].len(), 1024 * 1024)
}

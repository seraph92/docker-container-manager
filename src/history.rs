use std::{collections::VecDeque, io, path::Path};
use tokio::fs;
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
pub async fn save(path: &Path, entries: &VecDeque<String>) -> io::Result<()> {
    use tokio::io::AsyncWriteExt;
    let temp = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut data = Vec::new();
    for entry in entries.iter().take(500) {
        serde_json::to_writer(&mut data, entry)?;
        data.push(b'\n');
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).await?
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
#[tokio::test]
async fn round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.jsonl");
    let data = VecDeque::from(["a\nb".into(), "한글".into()]);
    save(&path, &data).await.unwrap();
    assert_eq!(load(&path).await.unwrap(), data)
}

use serde::Deserialize;
use std::{
    fs, io,
    os::unix::fs::{DirBuilderExt, PermissionsExt},
    path::{Path, PathBuf},
    process::Stdio,
    time::{SystemTime, UNIX_EPOCH},
};
use tokio::process::Command;

pub(crate) struct TempDir(PathBuf);

impl TempDir {
    pub(crate) fn new() -> io::Result<Self> {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("dcm-update-{}-{nanos}", std::process::id()));
        fs::DirBuilder::new().mode(0o700).create(&dir)?;
        Ok(Self(dir))
    }

    pub(crate) fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
const REPO: &str = "seraph92/docker-container-manager";

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ReleaseInfo {
    pub tag_name: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub prerelease: bool,
    #[serde(default)]
    pub draft: bool,
    #[serde(default)]
    pub published_at: String,
}

pub fn valid_tag(tag: &str) -> bool {
    !tag.is_empty()
        && tag.len() <= 64
        && !tag.contains("..")
        && tag
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

pub fn parse_semver(version: &str) -> Option<(u64, u64, u64)> {
    let clean = version.trim().strip_prefix('v').unwrap_or(version.trim());
    if clean.contains('-') {
        return None;
    }
    let mut parts = clean.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

pub fn is_newer(candidate_tag: &str, current_version: &str) -> bool {
    match (parse_semver(candidate_tag), parse_semver(current_version)) {
        (Some(cand), Some(cur)) => cand > cur,
        _ => false,
    }
}

pub fn release_target(os: &str, arch: &str) -> Option<&'static str> {
    match (os, arch) {
        ("linux", "x86_64") => Some("x86_64-unknown-linux-musl"),
        ("linux", "aarch64") => Some("aarch64-unknown-linux-musl"),
        ("macos", "aarch64") => Some("aarch64-apple-darwin"),
        ("macos", "x86_64") => Some("x86_64-apple-darwin"),
        _ => None,
    }
}

pub fn parse_checksum_for<'a>(sums: &'a str, filename: &str) -> Option<&'a str> {
    for line in sums.lines() {
        let mut parts = line.split_whitespace();
        let hash = parts.next()?;
        let file = parts.next()?;
        let file = file.strip_prefix('*').unwrap_or(file);
        if file == filename && hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Some(hash);
        }
    }
    None
}

pub(crate) async fn curl_get(
    url: &str,
    timeout_secs: u64,
    out_file: Option<&Path>,
) -> Result<Vec<u8>, String> {
    let mut cmd = Command::new("curl");
    cmd.args([
        "-fsSL",
        "--max-time",
        &timeout_secs.to_string(),
        "-H",
        "Accept: application/vnd.github+json",
    ]);
    if let Some(path) = out_file {
        cmd.arg("-o").arg(path);
    }
    cmd.arg(url)
        .stdin(Stdio::null())
        .stdout(if out_file.is_some() {
            Stdio::null()
        } else {
            Stdio::piped()
        })
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let output = cmd.output().await.map_err(|e| {
        if e.kind() == io::ErrorKind::NotFound {
            "curl is required".to_owned()
        } else {
            e.to_string()
        }
    })?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        return Err(if err.is_empty() {
            output.status.to_string()
        } else {
            err
        });
    }
    Ok(output.stdout)
}

pub async fn fetch_latest() -> Result<Option<String>, String> {
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let body = curl_get(&url, 5, None).await?;
    let info: ReleaseInfo = serde_json::from_slice(&body).map_err(|e| e.to_string())?;
    if !info.draft
        && !info.prerelease
        && valid_tag(&info.tag_name)
        && is_newer(&info.tag_name, CURRENT_VERSION)
    {
        Ok(Some(info.tag_name))
    } else {
        Ok(None)
    }
}

pub async fn fetch_releases() -> Result<Vec<ReleaseInfo>, String> {
    let url = format!("https://api.github.com/repos/{REPO}/releases?per_page=20");
    let body = curl_get(&url, 10, None).await?;
    let list: Vec<ReleaseInfo> = serde_json::from_slice(&body).map_err(|e| e.to_string())?;
    Ok(list
        .into_iter()
        .filter(|r| !r.draft && valid_tag(&r.tag_name))
        .collect())
}

pub(crate) async fn sha256_file(path: &Path) -> Result<String, String> {
    for (bin, args) in [
        ("sha256sum", Vec::<&str>::new()),
        ("shasum", vec!["-a", "256"]),
    ] {
        let out = Command::new(bin)
            .args(&args)
            .arg(path)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .output()
            .await;
        match out {
            Ok(res) if res.status.success() => {
                let text = String::from_utf8_lossy(&res.stdout);
                if let Some(hash) = text.split_whitespace().next()
                    && hash.len() == 64
                    && hash.bytes().all(|b| b.is_ascii_hexdigit())
                {
                    return Ok(hash.to_ascii_lowercase());
                }
            }
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e.to_string()),
        }
    }
    Err("sha256sum or shasum is required to verify checksum".into())
}

pub async fn install_release(tag: &str) -> Result<PathBuf, String> {
    if !valid_tag(tag) {
        return Err(format!("invalid release tag: {tag}"));
    }
    let target = release_target(std::env::consts::OS, std::env::consts::ARCH).ok_or_else(|| {
        format!(
            "unsupported platform: {} {}",
            std::env::consts::OS,
            std::env::consts::ARCH
        )
    })?;
    let exe_path = std::env::current_exe()
        .and_then(|p| p.canonicalize())
        .map_err(|e| e.to_string())?;
    let exe_dir = exe_path
        .parent()
        .ok_or_else(|| "cannot determine executable directory".to_owned())?;

    let tmp = TempDir::new().map_err(|e| e.to_string())?;
    let archive_name = format!("dcm-{tag}-{target}.tar.gz");
    let archive_path = tmp.path().join(&archive_name);
    let sums_path = tmp.path().join("SHA256SUMS.txt");

    let base_url = format!("https://github.com/{REPO}/releases/download/{tag}");
    curl_get(
        &format!("{base_url}/{archive_name}"),
        60,
        Some(&archive_path),
    )
    .await?;
    curl_get(&format!("{base_url}/SHA256SUMS.txt"), 15, Some(&sums_path)).await?;

    let sums = fs::read_to_string(&sums_path).map_err(|e| e.to_string())?;
    let expected = parse_checksum_for(&sums, &archive_name)
        .ok_or_else(|| format!("checksum entry missing for {archive_name}"))?;
    let actual = sha256_file(&archive_path).await?;
    if !expected.eq_ignore_ascii_case(&actual) {
        return Err(format!("checksum mismatch for {archive_name}"));
    }

    let member = format!("dcm-{tag}-{target}/dcm");
    let extract = Command::new("tar")
        .arg("-xzf")
        .arg(&archive_path)
        .arg("-C")
        .arg(tmp.path())
        .arg(&member)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .output()
        .await
        .map_err(|e| e.to_string())?;
    if !extract.status.success() {
        let err = String::from_utf8_lossy(&extract.stderr).trim().to_owned();
        return Err(if err.is_empty() {
            extract.status.to_string()
        } else {
            err
        });
    }

    let extracted = tmp.path().join(&member);
    if !extracted.is_file() {
        return Err("downloaded archive did not contain dcm binary".into());
    }

    let staged = exe_dir.join(format!(".dcm-update-{}.tmp", std::process::id()));
    let copy_res = (|| -> io::Result<()> {
        fs::copy(&extracted, &staged)?;
        fs::set_permissions(&staged, fs::Permissions::from_mode(0o755))?;
        fs::rename(&staged, &exe_path)?;
        Ok(())
    })();
    if let Err(e) = copy_res {
        let _ = fs::remove_file(&staged);
        return Err(format!("{}: {e}", exe_path.display()));
    }
    Ok(exe_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_and_newer() {
        assert_eq!(parse_semver("v0.3.1"), Some((0, 3, 1)));
        assert_eq!(parse_semver("0.3.0"), Some((0, 3, 0)));
        assert_eq!(parse_semver("v0.4.0-rc1"), None);
        assert!(is_newer("v0.3.1", "0.3.0"));
        assert!(is_newer("v1.0.0", "0.9.9"));
        assert!(!is_newer("v0.3.0", "0.3.0"));
        assert!(!is_newer("v0.2.0", "0.3.0"));
    }

    #[test]
    fn tag_and_checksum_validation() {
        assert!(valid_tag("v0.3.0"));
        assert!(valid_tag("v0.2.0"));
        assert!(!valid_tag(""));
        assert!(!valid_tag("../evil"));
        assert!(!valid_tag("v0.3.0/../../x"));

        let sums = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa  dcm-v0.3.0-x86_64-unknown-linux-musl.tar.gz\n\
                    bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb *dcm-v0.3.0-aarch64-apple-darwin.tar.gz\n";
        assert_eq!(
            parse_checksum_for(sums, "dcm-v0.3.0-x86_64-unknown-linux-musl.tar.gz"),
            Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
        );
        assert_eq!(
            parse_checksum_for(sums, "dcm-v0.3.0-aarch64-apple-darwin.tar.gz"),
            Some("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb")
        );
        assert_eq!(parse_checksum_for(sums, "missing.tar.gz"), None);
    }

    #[test]
    fn target_mapping() {
        assert_eq!(
            release_target("linux", "x86_64"),
            Some("x86_64-unknown-linux-musl")
        );
        assert_eq!(
            release_target("linux", "aarch64"),
            Some("aarch64-unknown-linux-musl")
        );
        assert_eq!(
            release_target("macos", "aarch64"),
            Some("aarch64-apple-darwin")
        );
        assert_eq!(
            release_target("macos", "x86_64"),
            Some("x86_64-apple-darwin")
        );
        assert_eq!(release_target("windows", "x86_64"), None);
    }
}

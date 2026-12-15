//! Keep Docker's stored credentials and credential helpers in the Docker CLI.
use super::{
    DockerError, Response,
    client::BollardDocker,
    resources::{ResultData, Row},
};
use std::{io, process::Stdio, time::Duration};
use tokio::process::Command;

pub(super) fn registry(image: &str) -> Option<&str> {
    let Some((first, _)) = image.split_once('/') else {
        return Some("docker.io");
    };
    if !(first.contains(['.', ':']) || first == "localhost") {
        return Some("docker.io");
    }
    if first.is_empty()
        || first.starts_with(['-', '.'])
        || first.contains("..")
        || !first
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b".-:[]".contains(&c))
    {
        return None;
    }
    Some(first)
}

fn denied(text: &str) -> bool {
    let text = text.to_ascii_lowercase();
    [
        "unauthorized",
        "access denied",
        "denied:",
        "requested access to the resource is denied",
        "failed to authorize",
        "forbidden",
        "authentication required",
        "insufficient_scope",
        "401 ",
        "403 ",
        "no basic auth credentials",
    ]
    .iter()
    .any(|s| text.contains(s))
}

fn compare(row: &Row, digest: &str) -> ResultData {
    if row.digests.is_empty() || !digest.starts_with("sha256:") {
        return ResultData::NoDigest;
    }
    ResultData::Updated(
        !row.digests
            .iter()
            .any(|d| d.split_once('@').is_some_and(|(_, v)| v == digest)),
    )
}

impl BollardDocker {
    fn docker_cli(&self) -> Command {
        let mut cmd = Command::new("docker");
        cmd.env_remove("DOCKER_CONTEXT")
            .arg("--host")
            .arg(format!("unix://{}", self.1.display()))
            .stdin(Stdio::null())
            .kill_on_drop(true);
        cmd
    }
    pub(super) async fn check_image(&self, row: Row) -> Response<ResultData> {
        if row.compose_build {
            return Ok(ResultData::LocalBuild);
        }
        if row.name.is_empty() || row.name.starts_with("sha256:") || row.name == "<none>:<none>" {
            return Ok(ResultData::NoTag);
        }
        let Some(host) = registry(&row.name) else {
            return Ok(ResultData::NoTag);
        };
        let error = match self.0.inspect_registry_image(&row.name, None).await {
            Ok(data) => {
                return Ok(compare(
                    &row,
                    data.descriptor.digest.as_deref().unwrap_or_default(),
                ));
            }
            Err(err) => err,
        };
        if !denied(&error.to_string())
            && !matches!(
                error,
                bollard::errors::Error::DockerResponseServerError {
                    status_code: 401 | 403,
                    ..
                }
            )
        {
            return Err(error.into());
        }
        // A read-only second lookup can use docker login, including OS keychains.
        let mut cmd = self.docker_cli();
        cmd.args([
            "buildx",
            "imagetools",
            "inspect",
            "--format",
            "{{.Manifest.Digest}}",
            "--",
        ])
        .arg(&row.name);
        let output = tokio::time::timeout(Duration::from_secs(30), cmd.output())
            .await
            .map_err(|e| DockerError::Other(e.to_string()))?
            .map_err(|e| DockerError::Other(e.to_string()))?;
        if output.status.success() {
            return Ok(compare(
                &row,
                String::from_utf8_lossy(&output.stdout).trim(),
            ));
        }
        let failure = String::from_utf8_lossy(&output.stderr);
        if !denied(&failure) {
            return Err(DockerError::Other(failure.trim().to_string()));
        }
        Ok(ResultData::RegistryDenied(host.into()))
    }
    pub(super) async fn pull_image(&self, name: &str) -> Response<ResultData> {
        let Some(host) = registry(name) else {
            return Ok(ResultData::NoTag);
        };
        let out = self
            .docker_cli()
            .args(["image", "pull", "--quiet", "--"])
            .arg(name)
            .output()
            .await
            .map_err(|e| DockerError::Other(e.to_string()))?;
        if out.status.success() {
            return Ok(ResultData::Done);
        }
        let message = String::from_utf8_lossy(&out.stderr);
        if denied(&message) {
            return Ok(ResultData::RegistryDenied(host.into()));
        }
        Err(DockerError::Other(message.trim().to_owned()))
    }
}

// Called only after pausing the input reader and leaving the alternate screen.
pub async fn login(host: &str) -> io::Result<i32> {
    let mut cmd = Command::new("docker");
    cmd.arg("login");
    if host != "docker.io" {
        cmd.arg("--").arg(host);
    }
    let status = cmd.kill_on_drop(true).status().await?;
    Ok(status.code().unwrap_or(-1))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn targets() {
        for (name, host) in [
            ("alpine:3", "docker.io"),
            ("org/web:dev", "docker.io"),
            ("localhost:5000/x", "localhost:5000"),
            ("ghcr.io/a/b", "ghcr.io"),
        ] {
            assert_eq!(registry(name), Some(host))
        }
        assert_eq!(registry("-bad.io/repo"), None);
        assert_eq!(registry("user@bad.io/repo"), None);
        assert!(denied("unauthorized: authentication required"));
        assert!(denied("pull access denied for image"));
        assert!(!denied("connect: permission denied"));
        assert!(!denied("manifest unknown"));
    }
    #[test]
    fn match_digest() {
        let mut row = Row::default();
        assert!(matches!(compare(&row, "sha256:a"), ResultData::NoDigest));
        row.digests.push("alpine@sha256:a".into());
        assert!(matches!(
            compare(&row, "sha256:a"),
            ResultData::Updated(false)
        ));
        assert!(matches!(
            compare(&row, "sha256:b"),
            ResultData::Updated(true)
        ));
    }
}

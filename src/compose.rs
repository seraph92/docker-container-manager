use crate::jobs::Op;
use std::{
    ffi::OsString,
    fs, io,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Stdio,
};
use tokio::process::Command;

pub fn command(
    name: &str,
    dir: &Path,
    files: &[PathBuf],
    op: Op,
    socket: Option<&Path>,
) -> Command {
    let mut cmd = base(name, dir, files, socket);
    cmd.arg(op.command());
    if matches!(op, Op::Up | Op::Build | Op::Recreate) {
        cmd.arg("-d");
    }
    if op == Op::Build {
        cmd.arg("--build");
    }
    if op == Op::Recreate {
        cmd.arg("--force-recreate");
    }
    cmd
}
pub fn base(name: &str, dir: &Path, files: &[PathBuf], socket: Option<&Path>) -> Command {
    let mut cmd = Command::new("docker");
    cmd.args(["compose", "--ansi", "never", "--progress", "plain", "-p"])
        .arg(name)
        .arg("--project-directory")
        .arg(dir);
    for file in files {
        cmd.arg("-f").arg(file);
    }
    if let Some(socket) = socket {
        let mut host = OsString::from("unix://");
        host.push(socket);
        cmd.env("DOCKER_HOST", host);
    }
    cmd.current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    cmd
}
pub async fn availability() -> (bool, Option<String>) {
    match Command::new("docker")
        .args(["compose", "version", "--short"])
        .stdin(Stdio::null())
        .kill_on_drop(true)
        .output()
        .await
    {
        Ok(out) if out.status.success() => (
            true,
            Some(String::from_utf8_lossy(&out.stdout).trim().into()),
        ),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (false, None),
        _ => (true, None),
    }
}

pub fn plugin_asset(os: &str, arch: &str) -> Option<&'static str> {
    match (os, arch) {
        ("linux", "x86_64") => Some("docker-compose-linux-x86_64"),
        ("linux", "aarch64") => Some("docker-compose-linux-aarch64"),
        ("macos", "aarch64") => Some("docker-compose-darwin-aarch64"),
        ("macos", "x86_64") => Some("docker-compose-darwin-x86_64"),
        _ => None,
    }
}

pub fn plugin_dir() -> Result<PathBuf, String> {
    let base = std::env::var_os("DOCKER_CONFIG")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".docker")))
        .ok_or_else(|| "HOME or DOCKER_CONFIG must be set".to_owned())?;
    Ok(base.join("cli-plugins"))
}

pub async fn install_plugin() -> Result<String, String> {
    let asset = plugin_asset(std::env::consts::OS, std::env::consts::ARCH).ok_or_else(|| {
        format!(
            "unsupported platform: {} {}",
            std::env::consts::OS,
            std::env::consts::ARCH
        )
    })?;
    let body = crate::update::curl_get(
        "https://api.github.com/repos/docker/compose/releases/latest",
        10,
        None,
    )
    .await?;
    let info: crate::update::ReleaseInfo =
        serde_json::from_slice(&body).map_err(|e| e.to_string())?;
    if !crate::update::valid_tag(&info.tag_name) {
        return Err(format!("invalid release tag: {}", info.tag_name));
    }

    let tmp = crate::update::TempDir::new().map_err(|e| e.to_string())?;
    let bin_path = tmp.path().join(asset);
    let sums_path = tmp.path().join("asset.sha256");
    let base_url = format!(
        "https://github.com/docker/compose/releases/download/{}",
        info.tag_name
    );
    crate::update::curl_get(&format!("{base_url}/{asset}"), 60, Some(&bin_path)).await?;
    crate::update::curl_get(&format!("{base_url}/{asset}.sha256"), 15, Some(&sums_path)).await?;

    let sums = fs::read_to_string(&sums_path).map_err(|e| e.to_string())?;
    let expected = sums
        .split_whitespace()
        .next()
        .filter(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or_else(|| "invalid sha256 checksum file".to_owned())?;
    let actual = crate::update::sha256_file(&bin_path).await?;
    if !expected.eq_ignore_ascii_case(&actual) {
        return Err(format!("checksum mismatch for {asset}"));
    }

    let dir = plugin_dir()?;
    fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let target = dir.join("docker-compose");
    let staged = dir.join(format!(".docker-compose-{}.tmp", std::process::id()));
    let copy_res = (|| -> io::Result<()> {
        fs::copy(&bin_path, &staged)?;
        fs::set_permissions(&staged, fs::Permissions::from_mode(0o755))?;
        fs::rename(&staged, &target)?;
        Ok(())
    })();
    if let Err(e) = copy_res {
        let _ = fs::remove_file(&staged);
        return Err(format!("{}: {e}", target.display()));
    }

    let (_, version) = availability().await;
    version.ok_or_else(|| {
        format!(
            "installed {} but docker compose version still failed",
            target.display()
        )
    })
}

#[test]
fn plugin_asset_mapping() {
    assert_eq!(
        plugin_asset("linux", "x86_64"),
        Some("docker-compose-linux-x86_64")
    );
    assert_eq!(
        plugin_asset("linux", "aarch64"),
        Some("docker-compose-linux-aarch64")
    );
    assert_eq!(
        plugin_asset("macos", "aarch64"),
        Some("docker-compose-darwin-aarch64")
    );
    assert_eq!(
        plugin_asset("macos", "x86_64"),
        Some("docker-compose-darwin-x86_64")
    );
    assert_eq!(plugin_asset("windows", "x86_64"), None);
}
#[test]
fn arguments() {
    for n in 0..=2 {
        let files = vec![PathBuf::from("a b.yml"); n];
        let cmd = command(
            "test",
            Path::new("/tmp/dir"),
            &files,
            Op::Up,
            Some(Path::new("/tmp/d.sock")),
        );
        let args: Vec<_> = cmd.as_std().get_args().collect();
        assert_eq!(args.iter().filter(|&&v| v == "-f").count(), n);
        assert_eq!(args[args.len() - 1], "-d");
        assert_eq!(
            cmd.as_std().get_envs().next().unwrap().1.unwrap(),
            "unix:///tmp/d.sock"
        )
    }
}
#[test]
fn build_and_recreate_flags() {
    for (op, flag) in [(Op::Build, "--build"), (Op::Recreate, "--force-recreate")] {
        let cmd = command("demo", Path::new("/tmp"), &[], op, None);
        let args: Vec<_> = cmd.as_std().get_args().collect();
        assert!(args.ends_with(&["up", "-d", flag].map(std::ffi::OsStr::new)))
    }
}

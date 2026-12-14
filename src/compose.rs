use crate::jobs::Op;
use std::{
    ffi::OsString,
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
    let mut cmd = Command::new("docker");
    cmd.args(["compose", "--ansi", "never", "--progress", "plain", "-p"])
        .arg(name)
        .arg("--project-directory")
        .arg(dir);
    for file in files {
        cmd.arg("-f").arg(file);
    }
    cmd.arg(op.command());
    if op == Op::Up {
        cmd.arg("-d");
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

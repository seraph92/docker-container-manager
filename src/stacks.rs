use crate::{
    app::tree::TreeSel,
    docker::{ProjectInfo, ProjectKey},
    jobs::{Op, Request},
};
use std::{
    io,
    path::{Path, PathBuf},
    process::Stdio,
};
use tokio::process::Command;

fn stack(dir: &Path) -> Option<ProjectInfo> {
    if dir.join(".dcm-ignore").exists() {
        return None;
    }
    let name = dir.file_name()?.to_str()?.to_lowercase();
    let name: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || "_-".contains(*c))
        .collect();
    let name = name.trim_start_matches(['_', '-']);
    if name.is_empty() {
        return None;
    }
    let file = [
        "compose.yaml",
        "compose.yml",
        "docker-compose.yaml",
        "docker-compose.yml",
    ]
    .map(|f| dir.join(f))
    .into_iter()
    .find(|p| p.is_file() && !p.is_symlink())?;
    Some(ProjectInfo {
        key: ProjectKey::Compose(name.into()),
        working_dir: Some(dir.into()),
        config_files: vec![file],
        files_ok: true,
        ghost: true,
        missing: vec![],
        containers: vec![],
    })
}
pub fn scan(roots: &[PathBuf]) -> Vec<ProjectInfo> {
    let mut projects = vec![];
    for root in roots {
        let Ok(root) = root.canonicalize() else {
            continue;
        };
        let Ok(entries) = root.read_dir() else {
            continue;
        };
        for entry in entries.flatten() {
            if entry.file_type().is_ok_and(|t| t.is_dir())
                && let Some(p) = stack(&entry.path())
            {
                projects.push(p)
            }
        }
    }
    projects.sort_by(|a, b| a.working_dir.cmp(&b.working_dir));
    projects
}
pub fn create(root: &Path, name: &str, web: bool) -> io::Result<Request> {
    if !valid_name(name) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let dir = root.canonicalize()?.join(name);
    std::fs::create_dir(&dir)?;
    let file = dir.join("compose.yaml");
    let mut out = std::fs::File::create_new(&file)?;
    use io::Write;
    out.write_all(if web {
        b"services:\n  web:\n    image: nginx:alpine\n    ports:\n      - '127.0.0.1::80'\n"
    } else {
        b"services:\n  cache:\n    image: redis:alpine\n"
    })?;
    let key = ProjectKey::Compose(name.into());
    Ok(Request {
        name: name.into(),
        dir: Some(dir),
        files: vec![file],
        op: Op::Up,
        service: None,
        project: Some(key.clone()),
        target: TreeSel::Project(key),
        ids: vec![],
    })
}
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with(['-', '_'])
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"-_".contains(&b))
}
pub async fn edit(req: &Request, socket: Option<&Path>) -> io::Result<i32> {
    let dir = req.dir.as_deref().ok_or(io::ErrorKind::NotFound)?;
    let file = req
        .files
        .first()
        .ok_or(io::ErrorKind::NotFound)?
        .canonicalize()?;
    for editor in std::env::var_os("EDITOR")
        .into_iter()
        .chain(["nano".into(), "vi".into()])
    {
        match Command::new(editor)
            .arg(&file)
            .kill_on_drop(true)
            .status()
            .await
        {
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Ok(s) if s.success() => {
                let mut cmd = crate::compose::base(&req.name, dir, &req.files, socket);
                let s = cmd
                    .args(["config", "--quiet"])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
                    .await?;
                return Ok(s.code().unwrap_or(-1));
            }
            Ok(_) => return Ok(-1),
            Err(e) => return Err(e),
        }
    }
    Err(io::ErrorKind::NotFound.into())
}
#[test]
fn templates() {
    let root = tempfile::tempdir().unwrap();
    for bad in ["", "../x", "-a", "a/b", "X"] {
        assert!(!valid_name(bad))
    }
    for (name, web) in [("a", true), ("b-1", false)] {
        let r = create(root.path(), name, web).unwrap();
        assert!(r.files[0].is_file());
        assert!(create(root.path(), name, web).is_err());
    }
    assert_eq!(scan(&[root.path().into()]).len(), 2);
}

pub fn unregister(roots: &[PathBuf], project: &ProjectInfo, delete: bool) -> io::Result<()> {
    let dir = project
        .working_dir
        .as_deref()
        .ok_or(io::ErrorKind::InvalidInput)?;
    if !project.ghost
        || dir.canonicalize()? != dir
        || !roots
            .iter()
            .any(|r| r.canonicalize().ok().as_deref() == dir.parent())
        || stack(dir).as_ref() != Some(project)
    {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    if delete {
        std::fs::remove_file(&project.config_files[0])?;
    } else {
        std::fs::File::create_new(dir.join(".dcm-ignore"))?;
    }
    Ok(())
}
#[test]
fn unregister_only_scanned_files() {
    let tmp = tempfile::tempdir().unwrap();
    let roots = [tmp.path().to_owned()];
    for name in ["a", "b"] {
        create(tmp.path(), name, true).unwrap();
    }
    let rows = scan(&roots);
    assert!(unregister(&[], &rows[0], true).is_err());
    unregister(&roots, &rows[0], false).unwrap();
    assert!(rows[0].config_files[0].exists());
    unregister(&roots, &rows[1], true).unwrap();
    assert!(!rows[1].config_files[0].exists());
    assert!(scan(&roots).is_empty());
}

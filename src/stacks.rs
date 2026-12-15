use crate::{
    app::tree::TreeSel,
    docker::{ProjectInfo, ProjectKey},
    jobs::{Op, Request},
};
use std::{
    ffi::{OsStr, OsString},
    io,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    process::Stdio,
};
use tokio::process::Command;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditorSource {
    Configured,
    Visual,
    Editor,
    Builtin,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditOutcome {
    pub editor_ok: bool,
    pub before: Option<String>,
    pub after: Option<String>,
    pub check: Result<(), String>,
}

fn split_ascii_whitespace(raw: &OsStr) -> Vec<OsString> {
    raw.as_bytes()
        .split(|b| b.is_ascii_whitespace())
        .filter(|part| !part.is_empty())
        .map(|part| OsStr::from_bytes(part).to_os_string())
        .collect()
}

pub fn available_editors() -> Vec<String> {
    let mut out = vec!["auto".to_owned()];
    let path_var = std::env::var_os("PATH");
    let dirs: Vec<PathBuf> = path_var
        .as_deref()
        .map(|p| std::env::split_paths(p).collect())
        .unwrap_or_default();
    for name in ["nano", "vim", "nvim", "vi"] {
        if dirs.iter().any(|d| d.join(name).is_file()) {
            out.push(name.to_owned());
        }
    }
    out
}

pub fn editor_candidates(
    configured: &str,
    visual: Option<OsString>,
    editor: Option<OsString>,
) -> Vec<(EditorSource, Vec<OsString>)> {
    let trimmed = configured.trim();
    if !trimmed.is_empty() && trimmed != "auto" {
        let argv = split_ascii_whitespace(OsStr::new(trimmed));
        if !argv.is_empty() {
            return vec![(EditorSource::Configured, argv)];
        }
    }
    let mut out = Vec::new();
    for (src, val) in [
        (EditorSource::Visual, visual),
        (EditorSource::Editor, editor),
    ] {
        if let Some(raw) = val {
            let argv = split_ascii_whitespace(&raw);
            if !argv.is_empty() {
                out.push((src, argv));
            }
        }
    }
    out.push((EditorSource::Builtin, vec![OsString::from("nano")]));
    out.push((EditorSource::Builtin, vec![OsString::from("vi")]));
    out
}

fn read_for_diff(path: &Path) -> Option<String> {
    use std::io::Read;
    let file = std::fs::File::open(path).ok()?;
    let mut buf = Vec::new();
    file.take(1024 * 1024 + 1).read_to_end(&mut buf).ok()?;
    if buf.len() > 1024 * 1024 {
        return None;
    }
    String::from_utf8(buf).ok()
}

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
pub async fn edit(
    req: &Request,
    socket: Option<&Path>,
    configured: &str,
) -> io::Result<EditOutcome> {
    let dir = req.dir.as_deref().ok_or(io::ErrorKind::NotFound)?;
    let file = req
        .files
        .first()
        .ok_or(io::ErrorKind::NotFound)?
        .canonicalize()?;
    let before = read_for_diff(&file);
    let candidates = editor_candidates(
        configured,
        std::env::var_os("VISUAL"),
        std::env::var_os("EDITOR"),
    );
    for (source, argv) in candidates {
        match Command::new(&argv[0])
            .args(&argv[1..])
            .arg(&file)
            .kill_on_drop(true)
            .status()
            .await
        {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                if source != EditorSource::Builtin {
                    tracing::warn!(?source, "editor not found");
                }
                continue;
            }
            Ok(s) if s.success() => {
                let after = read_for_diff(&file);
                let mut cmd = crate::compose::base(&req.name, dir, &req.files, socket);
                let output = cmd
                    .args(["config", "--quiet"])
                    .stdout(Stdio::null())
                    .stderr(Stdio::piped())
                    .output()
                    .await?;
                let check = if output.status.success() {
                    Ok(())
                } else {
                    let limit = output.stderr.len().min(16 * 1024);
                    let raw = String::from_utf8_lossy(&output.stderr[..limit]);
                    let cleaned: Vec<String> = raw
                        .lines()
                        .map(crate::text::plain)
                        .filter(|l| !l.trim().is_empty())
                        .collect();
                    let start = cleaned.len().saturating_sub(20);
                    Err(cleaned[start..].join("\n"))
                };
                return Ok(EditOutcome {
                    editor_ok: true,
                    before,
                    after,
                    check,
                });
            }
            Ok(_) => {
                return Ok(EditOutcome {
                    editor_ok: false,
                    before,
                    after: None,
                    check: Ok(()),
                });
            }
            Err(e) => return Err(e),
        }
    }
    Err(io::ErrorKind::NotFound.into())
}

#[test]
fn editor_candidates_order_and_split() {
    let list = editor_candidates(
        "auto",
        Some(OsString::from("code --wait")),
        Some(OsString::from("   ")),
    );
    assert_eq!(list.len(), 3);
    assert_eq!(
        list[0],
        (
            EditorSource::Visual,
            vec![OsString::from("code"), OsString::from("--wait")]
        )
    );
    assert_eq!(
        list[1],
        (EditorSource::Builtin, vec![OsString::from("nano")])
    );
    assert_eq!(list[2], (EditorSource::Builtin, vec![OsString::from("vi")]));

    let both = editor_candidates(
        "auto",
        Some(OsString::from("nvim")),
        Some(OsString::from("vim -f")),
    );
    assert_eq!(both[0].0, EditorSource::Visual);
    assert_eq!(both[1].0, EditorSource::Editor);
    assert_eq!(both[1].1, vec![OsString::from("vim"), OsString::from("-f")]);

    let chosen = editor_candidates(
        "vim -f",
        Some(OsString::from("nano")),
        Some(OsString::from("vi")),
    );
    assert_eq!(
        chosen,
        vec![(
            EditorSource::Configured,
            vec![OsString::from("vim"), OsString::from("-f")]
        )]
    );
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

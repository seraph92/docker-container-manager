use crate::{
    app::{Msg, tree::TreeSel},
    docker::{DockerApi, ProjectKey},
    i18n::Key,
};
use chrono::{DateTime, Local};
use std::{
    collections::VecDeque,
    io,
    path::{Path, PathBuf},
};
use tokio::{
    io::{AsyncBufReadExt, AsyncRead, BufReader},
    sync::mpsc,
};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Start,
    Stop,
    Restart,
    Remove,
    Build,
    Recreate,
    Kill,
    Up,
    Down,
    Pull,
}
impl Op {
    pub fn command(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Stop => "stop",
            Self::Restart => "restart",
            Self::Remove => "rm",
            Self::Build | Self::Recreate => "up",
            Self::Kill => "kill",
            Self::Up => "up",
            Self::Down => "down",
            Self::Pull => "pull",
        }
    }
    pub fn key(self) -> Key {
        match self {
            Self::Start => Key::ActStart,
            Self::Stop => Key::ActStop,
            Self::Restart => Key::ActRestart,
            Self::Remove => Key::DeleteResource,
            Self::Build => Key::Build,
            Self::Recreate => Key::Recreate,
            Self::Kill => Key::ActKill,
            Self::Up => Key::ActUp,
            Self::Down => Key::ActDown,
            Self::Pull => Key::ActPull,
        }
    }
}
#[derive(Clone, Debug)]
pub struct Request {
    pub target: TreeSel,
    pub name: String,
    pub op: Op,
    pub service: Option<String>,
    pub project: Option<ProjectKey>,
    pub ids: Vec<String>,
    pub dir: Option<PathBuf>,
    pub files: Vec<PathBuf>,
}
impl Request {
    pub fn conflicts(&self, target: &TreeSel, project: Option<&ProjectKey>) -> bool {
        &self.target == target
            || (matches!(self.target, TreeSel::Project(_)) || matches!(target, TreeSel::Project(_)))
                && self.project.is_some()
                && self.project.as_ref() == project
    }
}
#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Running,
    Succeeded,
    Failed(String),
    Cancelled,
}
pub struct Job {
    pub id: u64,
    pub req: Request,
    pub status: Status,
    pub started: DateTime<Local>,
    pub duration: Option<f64>,
    pub output: VecDeque<(String, bool)>,
    pub unread: bool,
}
pub enum JobMsg {
    Output(u64, String, bool),
    Finished(u64, Status),
}
async fn read_output<R: AsyncRead + Unpin>(
    reader: R,
    tx: &mpsc::Sender<Msg>,
    id: u64,
    err: bool,
) -> io::Result<()> {
    let mut reader = BufReader::new(reader);
    let mut buf = vec![];
    loop {
        buf.clear();
        if reader.read_until(b'\n', &mut buf).await? == 0 {
            break;
        }
        let line = crate::text::plain(&String::from_utf8_lossy(&buf));
        if tx
            .send(Msg::Job(JobMsg::Output(id, line, err)))
            .await
            .is_err()
        {
            break;
        }
    }
    Ok(())
}
async fn compose(
    req: &Request,
    socket: Option<&Path>,
    id: u64,
    tx: &mpsc::Sender<Msg>,
) -> io::Result<Status> {
    let dir = req.dir.as_deref().ok_or(io::ErrorKind::NotFound)?;
    let mut cmd = crate::compose::command(&req.name, dir, &req.files, req.op, socket);
    if let Some(service) = &req.service {
        cmd.arg("--").arg(service);
    }
    let cmdline = std::iter::once("docker".into())
        .chain(cmd.as_std().get_args().map(|a| a.to_string_lossy()))
        .collect::<Vec<_>>()
        .join(" ");
    tracing::info!(%cmdline,"compose");
    let _ = tx
        .send(Msg::Job(JobMsg::Output(id, format!("$ {cmdline}"), false)))
        .await;
    let mut child = cmd.spawn()?;
    let out = child.stdout.take().ok_or(io::ErrorKind::BrokenPipe)?;
    let err = child.stderr.take().ok_or(io::ErrorKind::BrokenPipe)?;
    let (status, _, _) = tokio::try_join!(
        child.wait(),
        read_output(out, tx, id, false),
        read_output(err, tx, id, true)
    )?;
    Ok(if status.success() {
        Status::Succeeded
    } else {
        Status::Failed(status.to_string())
    })
}
pub async fn run<D: DockerApi>(
    api: D,
    req: Request,
    socket: Option<PathBuf>,
    id: u64,
    tx: mpsc::Sender<Msg>,
) {
    tracing::info!(id,op=?req.op,target=req.name,"job started");
    let status = match &req.target {
        TreeSel::Container(cid) => match api.control(cid, req.op).await {
            Ok(()) => Status::Succeeded,
            Err(e) => Status::Failed(e.to_string()),
        },
        TreeSel::Project(_) => compose(&req, socket.as_deref(), id, &tx)
            .await
            .unwrap_or_else(|e| Status::Failed(e.to_string())),
    };
    tracing::info!(id, success = status == Status::Succeeded, "job finished");
    let _ = tx.send(Msg::Job(JobMsg::Finished(id, status))).await;
}

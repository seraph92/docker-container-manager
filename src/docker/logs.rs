#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogStream {
    Stdout,
    Stderr,
    Console,
}
pub struct LogChunk {
    pub stream: LogStream,
    pub bytes: Vec<u8>,
}
pub struct LogRequest {
    pub follow: bool,
    pub tail: Option<u32>,
    pub since_unix: Option<i64>,
    pub timestamps: bool,
}

use super::DockerApi;
use crate::{app::Msg, text::sanitize_ansi};
use chrono::{DateTime, Utc};
use futures::StreamExt;
use std::{io, path::PathBuf, time::Duration};
use tokio::{
    io::{AsyncWriteExt, BufWriter},
    sync::mpsc,
    time,
};

#[derive(Debug, Clone)]
pub struct LogLine {
    pub seq: u64,
    pub ts: Option<DateTime<Utc>>,
    pub stream: LogStream,
    pub plain: String,
    pub styled: String,
}
impl LogLine {
    pub fn parse(text: &str, stream: LogStream) -> Self {
        let (ts, body) = text
            .split_once(' ')
            .and_then(|(ts, body)| {
                DateTime::parse_from_rfc3339(ts)
                    .ok()
                    .map(|d| (Some(d.to_utc()), body))
            })
            .unwrap_or((None, text));
        let (styled, plain) = sanitize_ansi(body.rsplit('\r').next().unwrap_or_default());
        Self {
            seq: 0,
            ts,
            stream,
            plain,
            styled,
        }
    }
    pub fn saved(&self, ts: bool) -> String {
        if ts && let Some(date) = self.ts {
            format!(
                "{} {}\n",
                date.to_rfc3339_opts(chrono::SecondsFormat::AutoSi, true),
                self.plain
            )
        } else {
            format!("{}\n", self.plain)
        }
    }
}
#[derive(Default)]
struct LineAssembler {
    bytes: Vec<u8>,
    truncated: bool,
}
impl LineAssembler {
    fn finish(&mut self, kind: LogStream) -> LogLine {
        while self.bytes.last() == Some(&b'\r') {
            self.bytes.pop();
        }
        let mut line = LogLine::parse(&String::from_utf8_lossy(&self.bytes), kind);
        if self.truncated {
            line.styled.push('…');
            line.plain.push('…')
        }
        self.bytes.clear();
        self.truncated = false;
        line
    }
    fn feed(&mut self, bytes: &[u8], kind: LogStream, lines: &mut Vec<LogLine>) {
        for &b in bytes {
            if b == b'\n' {
                lines.push(self.finish(kind))
            } else if self.bytes.len() < 16384 {
                self.bytes.push(b)
            } else {
                self.truncated = true
            }
        }
    }
}
#[derive(Default)]
struct Assemblers([LineAssembler; 3]);
impl Assemblers {
    fn feed(&mut self, chunk: LogChunk, lines: &mut Vec<LogLine>) {
        self.0[chunk.stream as usize].feed(&chunk.bytes, chunk.stream, lines)
    }
    fn finish(&mut self, lines: &mut Vec<LogLine>) {
        for kind in [LogStream::Stdout, LogStream::Stderr, LogStream::Console] {
            let a = &mut self.0[kind as usize];
            if !a.bytes.is_empty() {
                lines.push(a.finish(kind))
            }
        }
    }
}
#[derive(Clone)]
pub struct Open {
    pub session: u64,
    pub id: String,
    pub tail: Option<u32>,
    pub since: Option<i64>,
}
pub enum LogMsg {
    Lines(u64, Vec<LogLine>),
    Ended(u64, Option<String>),
    Saved(io::Result<PathBuf>),
    Exists(String, bool),
}
pub async fn follow<D: DockerApi>(api: D, open: Open, tx: mpsc::Sender<Msg>) {
    time::sleep(Duration::from_millis(150)).await;
    let session = open.session;
    tracing::debug!(session, "opening log stream");
    let mut stream = api.logs(
        &open.id,
        LogRequest {
            tail: open.tail,
            since_unix: open.since,
            follow: true,
            timestamps: true,
        },
    );
    let mut parts = Assemblers::default();
    let mut lines = Vec::new();
    let mut flush = time::interval(Duration::from_millis(50));
    let error = loop {
        tokio::select! {
        _=tx.closed()=>return,
        _=flush.tick()=>{},
        chunk=stream.next()=>match chunk{
        Some(Ok(data))=>{parts.feed(data,&mut lines);if lines.len()<500{continue}},
        Some(Err(e))=>break Some(e.to_string()),
        None=>break None,
        }
        }
        if !lines.is_empty()
            && tx
                .send(Msg::Log(LogMsg::Lines(session, std::mem::take(&mut lines))))
                .await
                .is_err()
        {
            return;
        }
    };
    parts.finish(&mut lines);
    if !lines.is_empty() {
        let _ = tx.send(Msg::Log(LogMsg::Lines(session, lines))).await;
    }
    tracing::debug!(session, "log stream ended");
    let _ = tx.send(Msg::Log(LogMsg::Ended(session, error))).await;
}

pub struct Export {
    pub id: String,
    pub path: PathBuf,
    pub timestamps: bool,
    pub buffer: Option<Vec<String>>,
    pub overwrite: bool,
}
pub fn expand(path: &str) -> PathBuf {
    let p = PathBuf::from(path);
    if let Ok(rest) = p.strip_prefix("~")
        && let Some(d) = directories::BaseDirs::new()
    {
        return d.home_dir().join(rest);
    }
    p
}
pub async fn save<D: DockerApi>(api: D, req: Export) -> io::Result<PathBuf> {
    use tokio::fs;
    let dir = req.path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
        .await?;
    let temp = dir.join(format!(
        ".dcm-{}-{}.tmp",
        std::process::id(),
        Utc::now().timestamp_nanos_opt().unwrap_or_default()
    ));
    let mut out = BufWriter::new(
        fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(&temp)
            .await?,
    );
    let result = async {
        if let Some(buffer) = req.buffer {
            for line in buffer {
                out.write_all(line.as_bytes()).await?
            }
        } else {
            let mut stream = api.logs(
                &req.id,
                LogRequest {
                    follow: false,
                    timestamps: true,
                    tail: None,
                    since_unix: None,
                },
            );
            let mut parts = Assemblers::default();
            let mut lines = vec![];
            loop {
                let next = stream.next().await;
                let eof = next.is_none();
                if let Some(data) = next {
                    parts.feed(data.map_err(io::Error::other)?, &mut lines)
                } else {
                    parts.finish(&mut lines)
                }
                for line in lines.drain(..) {
                    out.write_all(line.saved(req.timestamps).as_bytes()).await?
                }
                if eof {
                    break;
                }
            }
        }
        out.flush().await?;
        if req.overwrite {
            fs::rename(&temp, &req.path).await?
        } else {
            fs::hard_link(&temp, &req.path).await?
        }
        Ok(req.path)
    }
    .await;
    let _ = fs::remove_file(temp).await;
    result
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn assemble() {
        let mut a = LineAssembler::default();
        let mut lines = vec![];
        for bytes in [b"2026-01-01T00:00:00Z a\rb\r".as_slice(), b"\npart", b"ial"] {
            a.feed(bytes, LogStream::Stderr, &mut lines)
        }
        assert_eq!(lines[0].saved(true), "2026-01-01T00:00:00Z b\n");
        assert_eq!(a.finish(LogStream::Stderr).plain, "partial");
        a.feed(&vec![b'x'; 17000], LogStream::Console, &mut lines);
        let line = a.finish(LogStream::Console);
        assert!(line.plain.ends_with('…'));
        assert_eq!(line.plain.chars().count(), 16385);
        assert_eq!(expand("/tmp/test"), PathBuf::from("/tmp/test"));
    }
}

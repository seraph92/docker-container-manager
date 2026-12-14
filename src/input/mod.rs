pub mod edit;
pub mod keymap;
pub mod mouse;
use crate::app::Msg;
use ratatui::crossterm::event;
use std::{io, sync::mpsc, thread, time::Duration};
use tokio::sync::mpsc as channel;

enum Control {
    Pause(mpsc::Sender<()>),
    Resume(mpsc::Sender<()>),
    Shutdown,
}
pub struct InputHandle {
    control: mpsc::Sender<Control>,
    join: Option<thread::JoinHandle<io::Result<()>>>,
}
impl InputHandle {
    pub fn spawn() -> io::Result<(Self, channel::Receiver<Msg>)> {
        Self::with_reader(|timeout| {
            if event::poll(timeout)? {
                event::read().map(Some)
            } else {
                Ok(None)
            }
        })
    }
    fn with_reader(
        read: impl FnMut(Duration) -> io::Result<Option<event::Event>> + Send + 'static,
    ) -> io::Result<(Self, channel::Receiver<Msg>)> {
        let (control, rx) = mpsc::channel();
        let (tx, events) = channel::channel(256);
        let join = thread::Builder::new()
            .name("InputThread".into())
            .spawn(move || run(rx, tx, read))?;
        Ok((
            Self {
                control,
                join: Some(join),
            },
            events,
        ))
    }
    fn request(&self, command: fn(mpsc::Sender<()>) -> Control) -> io::Result<()> {
        let (tx, rx) = mpsc::channel();
        self.control
            .send(command(tx))
            .map_err(|_| io::ErrorKind::BrokenPipe)?;
        rx.recv_timeout(Duration::from_millis(500))
            .map_err(|e| match e {
                mpsc::RecvTimeoutError::Timeout => io::ErrorKind::TimedOut.into(),
                _ => io::ErrorKind::BrokenPipe.into(),
            })
    }
    pub fn pause(&self) -> io::Result<()> {
        self.request(Control::Pause)
    }
    pub fn resume(&self) -> io::Result<()> {
        self.request(Control::Resume)
    }
    pub fn shutdown(&mut self) -> io::Result<()> {
        let _ = self.control.send(Control::Shutdown);
        if let Some(join) = self.join.take() {
            // Crossterm can spin in its internal read loop on EOF after a PTY
            // hangup. Never block process shutdown waiting for a dead terminal.
            let deadline = std::time::Instant::now() + Duration::from_millis(150);
            while !join.is_finished() {
                if std::time::Instant::now() >= deadline {
                    tracing::warn!("input reader did not stop before shutdown");
                    return Ok(());
                }
                thread::sleep(Duration::from_millis(2));
            }
            join.join().map_err(|_| io::ErrorKind::BrokenPipe)??
        }
        Ok(())
    }
}
impl Drop for InputHandle {
    fn drop(&mut self) {
        let _ = self.shutdown();
    }
}

fn run(
    rx: mpsc::Receiver<Control>,
    tx: channel::Sender<Msg>,
    mut read: impl FnMut(Duration) -> io::Result<Option<event::Event>>,
) -> io::Result<()> {
    let mut paused = false;
    let mut pending = None;
    loop {
        let command = if paused {
            Some(rx.recv().map_err(|_| io::ErrorKind::BrokenPipe)?)
        } else {
            rx.try_recv().ok()
        };
        match command {
            Some(Control::Shutdown) => break,
            Some(Control::Pause(ack)) => {
                if ack.send(()).is_ok() {
                    paused = true;
                    pending = None
                }
                continue;
            }
            Some(Control::Resume(ack)) => {
                while read(Duration::ZERO)?.is_some() {}
                paused = false;
                let _ = ack.send(());
                continue;
            }
            None => {}
        }
        // Keep the control channel responsive even when the app queue is full.
        if let Some(msg) = pending.take() {
            match tx.try_send(msg) {
                Ok(()) => {}
                Err(channel::error::TrySendError::Full(msg)) => {
                    pending = Some(msg);
                    thread::sleep(Duration::from_millis(5))
                }
                Err(_) => break,
            }
        } else {
            pending = read(Duration::from_millis(50))?.map(Msg::Input)
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pause_resume() {
        let (tx, rx) = mpsc::channel();
        let (mut handle, mut events) =
            InputHandle::with_reader(move |timeout| Ok(rx.recv_timeout(timeout).ok())).unwrap();
        handle.pause().unwrap();
        tx.send(event::Event::FocusLost).unwrap();
        handle.resume().unwrap();
        tx.send(event::Event::FocusGained).unwrap();
        assert!(matches!(
            events.blocking_recv(),
            Some(Msg::Input(event::Event::FocusGained))
        ));
        handle.shutdown().unwrap();
    }
}

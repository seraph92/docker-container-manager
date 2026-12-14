use ratatui::crossterm::{
    cursor::{Hide, Show},
    event::{DisableMouseCapture, EnableMouseCapture},
    execute,
    terminal::*,
};
use std::{
    io::{self, stdout},
    panic,
    sync::atomic::{AtomicBool, Ordering},
};
static ACTIVE: AtomicBool = AtomicBool::new(false);

pub fn leave() -> io::Result<()> {
    if !ACTIVE.swap(false, Ordering::SeqCst) {
        return Ok(());
    }
    let mut out = stdout();
    execute!(out, DisableMouseCapture)
        .and(execute!(out, LeaveAlternateScreen))
        .and(disable_raw_mode())
        .and(execute!(out, Show))
}
pub struct TerminalGuard;
impl TerminalGuard {
    pub fn enter(mouse: bool) -> io::Result<Self> {
        enable_raw_mode()?;
        ACTIVE.store(true, Ordering::SeqCst);
        let guard = Self;
        execute!(stdout(), EnterAlternateScreen)?;
        if mouse {
            execute!(stdout(), EnableMouseCapture)?
        }
        execute!(stdout(), Hide)?;
        Ok(guard)
    }
}
impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let _ = leave();
    }
}
pub fn install_panic_hook() {
    let previous = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        if crate::worker::MANAGED.try_with(|_| ()).is_ok() {
            return;
        }
        let _ = leave();
        previous(info)
    }))
}
pub fn capture(enabled: bool) -> io::Result<()> {
    if enabled {
        execute!(stdout(), EnableMouseCapture)
    } else {
        execute!(stdout(), DisableMouseCapture)
    }
}
pub fn redraw() -> io::Result<()> {
    execute!(
        stdout(),
        Clear(ClearType::All),
        ratatui::crossterm::cursor::MoveTo(0, 0)
    )
}

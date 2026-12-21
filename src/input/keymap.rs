use ratatui::crossterm::event::{KeyCode::*, KeyEvent, KeyModifiers};
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Menu,
    ToggleMouse,
    Log(crate::app::logbuf::LogAction),
    Op(crate::jobs::Op),
    ServiceUp,
    ServicePull,
    Versions,
    History,
    Jobs,
    Help,
    Settings,
    Shell,
    Logs,
    Yaml,
    Reveal,
    Focus,
    Zoom,
    Tab(usize),
    Cycle(isize),
    Quit,
    Move(isize),
    First,
    Last,
    Expand,
    Collapse,
    Toggle,
    Filter,
    Sort,
    Back,
}
pub fn list(key: KeyEvent, page: usize) -> Option<Action> {
    use Action::*;
    let n = page as isize;
    if key.modifiers.contains(KeyModifiers::CONTROL) {
        return match key.code {
            Char('u') => Some(Move(-n / 2)),
            Char('d') => Some(Move(n / 2)),
            _ => None,
        };
    }
    Some(match key.code {
        Char('s') => Op(crate::jobs::Op::Start),
        Char('S') => Op(crate::jobs::Op::Stop),
        Char('r') => Op(crate::jobs::Op::Restart),
        Char('B') => Op(crate::jobs::Op::Build),
        Char('R') => Op(crate::jobs::Op::Recreate),
        Char('X') => Op(crate::jobs::Op::Remove),
        Char('K') => Op(crate::jobs::Op::Kill),
        Char('u') => Op(crate::jobs::Op::Up),
        Char('U') => ServiceUp,
        Char('D') => Op(crate::jobs::Op::Down),
        Char('p') => Op(crate::jobs::Op::Pull),
        Char('P') => ServicePull,

        Char('m') => Menu,
        Char('M') => ToggleMouse,
        Char('H') => History,
        Char('J') => Jobs,
        Char('?') | F(1) => Help,
        Char(',') | F(2) => Settings,
        Char('e') => Shell,
        Char('y') => Yaml,
        Char('v') => Reveal,
        Char('q') => Quit,
        Char('a') | ratatui::crossterm::event::KeyCode::Tab => Focus,
        Char('z') => Zoom,
        Char('[') => Cycle(-1),
        Char(']') => Cycle(1),
        Char(c @ '1'..='5') => Action::Tab(c as usize - '1' as usize),
        Char('i') => Action::Tab(0),
        Char('j') | Down => Move(1),
        Char('k') | Up => Move(-1),
        Char('g') | Home => First,
        Char('G') | End => Last,
        PageDown => Move(n),
        PageUp => Move(-n),
        Char('l') | Right => Expand,
        Char('h') | Left => Collapse,
        Char(' ') | Enter => Toggle,
        Char('/') => Filter,
        Char('o') => Sort,
        Esc => Back,
        _ => return None,
    })
}
#[test]
fn mapping() {
    for (code, action) in [
        (Char('m'), Action::Menu),
        (Char('a'), Action::Focus),
        (Char('j'), Action::Move(1)),
        (Char('G'), Action::Last),
        (Char('o'), Action::Sort),
    ] {
        assert_eq!(
            list(KeyEvent::new(code, KeyModifiers::NONE), 10),
            Some(action)
        )
    }
}

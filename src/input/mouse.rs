use crate::ui::hitmap::{HitMap, HitTarget};
use ratatui::{
    crossterm::event::{MouseButton, MouseEvent, MouseEventKind},
    layout::Position,
};
use std::time::{Duration, Instant};
#[derive(Default)]
pub struct Mouse {
    last: Option<(Position, Instant)>,
}
#[derive(Debug, PartialEq)]
pub enum Gesture {
    Context(HitTarget),
    Click(HitTarget, bool),
    Wheel(HitTarget, isize),
}
impl Mouse {
    pub fn decode(&mut self, e: MouseEvent, now: Instant, hits: &HitMap) -> Option<Gesture> {
        let pos = Position::new(e.column, e.row);
        let target = hits.hit(pos)?;
        match e.kind {
            MouseEventKind::Down(MouseButton::Right) => Some(Gesture::Context(target)),
            MouseEventKind::Down(MouseButton::Left) => {
                let double = self.last.is_some_and(|(p, t)| {
                    p == pos && now.saturating_duration_since(t) <= Duration::from_millis(400)
                });
                self.last = (!double).then_some((pos, now));
                Some(Gesture::Click(target, double))
            }
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown => {
                self.last = None;
                let step = if e.kind == MouseEventKind::ScrollUp {
                    -1
                } else {
                    1
                };
                let lines = if matches!(
                    target,
                    HitTarget::List | HitTarget::ListRow(_) | HitTarget::ListToggle(_)
                ) {
                    step
                } else {
                    3 * step
                };
                Some(Gesture::Wheel(target, lines))
            }
            _ => None,
        }
    }
}
#[test]
fn gestures() {
    use ratatui::{crossterm::event::KeyModifiers, layout::Rect};
    let mut hits = HitMap::default();
    hits.register(Rect::new(0, 0, 10, 10), HitTarget::List);
    hits.register(Rect::new(0, 5, 10, 5), HitTarget::DetailScroll);
    let mut m = Mouse::default();
    let now = Instant::now();
    let mut e = MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: 2,
        row: 2,
        modifiers: KeyModifiers::NONE,
    };
    for (ms, col, double) in [
        (0, 2, false),
        (400, 2, true),
        (500, 3, false),
        (600, 4, false),
        (1001, 4, false),
    ] {
        e.column = col;
        assert_eq!(
            m.decode(e, now + Duration::from_millis(ms), &hits),
            Some(Gesture::Click(HitTarget::List, double))
        );
    }
    e.kind = MouseEventKind::ScrollUp;
    assert_eq!(
        m.decode(e, now, &hits),
        Some(Gesture::Wheel(HitTarget::List, -1))
    );
    e.row = 6;
    assert_eq!(
        m.decode(e, now, &hits),
        Some(Gesture::Wheel(HitTarget::DetailScroll, -3))
    );
}

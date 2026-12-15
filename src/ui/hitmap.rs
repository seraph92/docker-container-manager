use ratatui::layout::{Position, Rect};
#[derive(PartialEq, Debug, Clone)]
pub enum HitTarget {
    ListRow(crate::app::tree::TreeSel),
    ListToggle(crate::app::tree::TreeSel),
    List,
    Detail,
    DetailTab(usize),
    DetailScroll,
    Footer(crate::input::keymap::Action),
    MenuItem(usize),
    ModalBackdrop,
    SettingsRow(usize),
    SettingsArrow(usize, isize),
    ModalScroll,
    SaveLogField(usize),
    DialogButton(usize),
    JobRow(usize),
    SummaryAlerts,
}
#[derive(Default)]
pub struct HitMap {
    entries: Vec<(Rect, HitTarget)>,
    modal_layer_from: Option<usize>,
}
impl HitMap {
    pub fn clear(&mut self) {
        self.entries.clear();
        self.modal_layer_from = None
    }
    pub fn register(&mut self, r: Rect, t: HitTarget) {
        if t == HitTarget::ModalBackdrop {
            self.modal_layer_from = Some(self.entries.len())
        }
        self.entries.push((r, t))
    }
    pub fn hit(&self, pos: Position) -> Option<HitTarget> {
        self.entries[self.modal_layer_from.unwrap_or_default()..]
            .iter()
            .rev()
            .find(|(r, _)| r.contains(pos))
            .map(|(_, t)| t.clone())
    }
}
#[test]
fn layers() {
    let mut h = HitMap::default();
    let r = Rect::new(0, 0, 2, 2);
    let p = Position::new(0, 0);
    h.register(r, HitTarget::List);
    assert_eq!(h.hit(p), Some(HitTarget::List));
    h.register(r, HitTarget::ModalBackdrop);
    assert_eq!(h.hit(p), Some(HitTarget::ModalBackdrop));
    h.clear();
    assert_eq!(h.hit(p), None)
}

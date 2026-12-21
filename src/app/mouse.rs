use super::*;
use crate::{input::mouse::Gesture, ui::hitmap::HitTarget};
impl AppState {
    pub fn mouse(&mut self, g: Gesture) -> Vec<Effect> {
        use HitTarget::*;
        if !self.config.general.mouse {
            return vec![];
        }
        self.dirty = true;
        match g {
            Gesture::Context(target) => {
                if self.modal.is_none()
                    && let ListRow(row) | ListToggle(row) = target
                    && let Some(i) = self.tree.rows.iter().position(|r| r == &row)
                {
                    self.tree.select(i);
                    self.tree.editing = false;
                    self.detail.focus = false;
                    self.tools.menu = Some(row);
                }
            }
            Gesture::Click(target, double) => {
                if self.modal.is_some() {
                    match (self.modal.as_mut(), target) {
                        (Some(Modal::Settings(index)), SettingsRow(i)) => {
                            *index = i;
                            if i >= 16 {
                                return self.modal_key(KeyCode::Enter);
                            }
                        }
                        (Some(Modal::Settings(_)), SettingsArrow(i, d)) => {
                            return self.change(i, d);
                        }
                        (Some(Modal::Reset(cancel)), DialogButton(i)) => {
                            *cancel = i == 1;
                            return self.modal_key(KeyCode::Enter);
                        }
                        (Some(Modal::Confirm { cancel, .. }), DialogButton(i)) => {
                            *cancel = i == 1;
                            return self.modal_key(KeyCode::Enter);
                        }
                        (
                            Some(Modal::UpdatePrompt {
                                cancel, installing, ..
                            }),
                            DialogButton(i),
                        ) if !*installing => {
                            *cancel = i == 1;
                            return self.modal_key(KeyCode::Enter);
                        }
                        (Some(Modal::ComposePrompt { cancel, installing }), DialogButton(i))
                            if !*installing =>
                        {
                            *cancel = i == 1;
                            return self.modal_key(KeyCode::Enter);
                        }
                        (Some(Modal::Versions { index, .. }), JobRow(i)) => {
                            *index = i;
                            return self.modal_key(KeyCode::Enter);
                        }
                        (Some(Modal::Jobs { index, offset }), JobRow(i)) => {
                            *index = i;
                            *offset = 0
                        }
                        (Some(Modal::Save(form)), SaveLogField(i)) => {
                            form.field = i;
                            match i {
                                0 | 2 => return self.modal_key(KeyCode::Char(' ')),
                                3 | 4 => return self.modal_key(KeyCode::Enter),
                                _ => {}
                            }
                        }
                        _ => {}
                    }
                    return vec![];
                }
                if target == ModalBackdrop {
                    return vec![];
                }
                self.tree.editing = false;
                self.logs.edit = None;
                match target {
                    ListRow(ref row) | ListToggle(ref row) => {
                        let Some(i) = self.tree.rows.iter().position(|item| item == row) else {
                            return vec![];
                        };
                        self.detail.focus = false;
                        self.tree.select(i);
                        if matches!(target, ListToggle(_)) || double {
                            return self.action(
                                if matches!(self.tree.selected, Some(tree::TreeSel::Container(_))) {
                                    Action::Logs
                                } else {
                                    Action::Toggle
                                },
                            );
                        }
                    }
                    List => self.detail.focus = false,
                    Detail | DetailScroll => self.detail.focus = true,
                    DetailTab(i) => return self.action(Action::Tab(i)),
                    Footer(a) => return self.action(a),
                    SummaryAlerts => return self.action(Action::History),
                    _ => {}
                }
            }
            Gesture::Wheel(target, n) => {
                if let Some(m) = &mut self.modal {
                    if target != ModalBackdrop {
                        match m {
                            Modal::Settings(index) => {
                                *index = index.saturating_add_signed(n).min(18)
                            }
                            Modal::Help(offset) => {
                                *offset = offset.saturating_add_signed(n).min(24)
                            }
                            Modal::History { offset, filter } => {
                                let count = self
                                    .ops
                                    .history
                                    .iter()
                                    .filter(|e| filter.matches(e))
                                    .count();
                                *offset =
                                    offset.saturating_add_signed(n).min(count.saturating_sub(1))
                            }
                            Modal::Jobs { index, offset } => {
                                *offset = offset
                                    .saturating_add_signed(-n)
                                    .min(self.ops.jobs.get(*index).map_or(0, |j| j.output.len()))
                            }
                            Modal::EditError { text, scroll, .. } => {
                                *scroll = scroll
                                    .saturating_add_signed(n)
                                    .min(text.lines().count().saturating_sub(1))
                            }
                            Modal::Deploy { diff, scroll, .. } => {
                                let max = diff.as_ref().map_or(0, |d| d.len().saturating_sub(1));
                                *scroll = scroll.saturating_add_signed(n).min(max)
                            }
                            Modal::Versions {
                                releases, index, ..
                            } => {
                                *index = index
                                    .saturating_add_signed(n)
                                    .min(releases.len().saturating_sub(1))
                            }
                            _ => {}
                        }
                    }
                } else {
                    match target {
                        List | ListToggle(_) | ListRow(_) => {
                            self.tree.act(Action::Move(n), &self.config)
                        }
                        DetailScroll if self.detail.tab == Tab::Logs => self.logs.scroll(n),
                        DetailScroll => {
                            self.detail.scroll = self
                                .detail
                                .scroll
                                .saturating_add_signed(n)
                                .min(ui::max_scroll(self))
                        }
                        _ => {}
                    }
                }
            }
        }
        vec![]
    }
}

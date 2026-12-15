use super::*;
use crate::{app::tree::TreeSel, jobs::Op};
use ratatui::text::{Line, Span};
pub fn draw(f: &mut Frame, s: &AppState, hits: &mut HitMap, r: Rect) {
    let lang = s.config.general.language;
    let mut parts = vec![];
    if s.detail.focus && s.detail.tab == crate::app::detail::Tab::Logs {
        use crate::app::logbuf::LogAction::*;
        parts.extend([
            ("G", Key::ActFollow, Action::Log(Bottom)),
            ("/", Key::ActSearch, Action::Log(Search)),
            ("n/N", Key::ActNext, Action::Log(Next)),
            ("t", Key::ActTime, Action::Log(Time)),
            ("w", Key::ActWrap, Action::Log(Wrap)),
            ("s", Key::ActSave, Action::Log(Save)),
            ("x", Key::ActClear, Action::Log(Clear)),
            ("z", Key::ActZoom, Action::Zoom),
            ("Esc", Key::ActBack, Action::Back),
        ]);
    } else if s.detail.focus {
        parts.extend([
            ("a", Key::ActList, Action::Focus),
            ("[ ]", Key::ActTab, Action::Cycle(1)),
            ("z", Key::ActZoom, Action::Zoom),
            ("v", Key::ActReveal, Action::Reveal),
        ]);
    } else {
        for (k, op) in [("s", Op::Start), ("S", Op::Stop), ("r", Op::Restart)] {
            parts.push((k, op.key(), Action::Op(op)))
        }
        if matches!(s.tree.selected, Some(TreeSel::Container(_))) {
            parts.extend([
                ("e", Key::ActShell, Action::Shell),
                ("⏎", Key::ActLogs, Action::Logs),
                ("K", Key::ActKill, Action::Op(Op::Kill)),
                ("/", Key::ActFilter, Action::Filter),
                ("o", Key::ActSort, Action::Sort),
            ]);
        } else {
            for (k, op) in [("u", Op::Up), ("D", Op::Down), ("p", Op::Pull)] {
                parts.push((k, op.key(), Action::Op(op)))
            }
            parts.extend([
                ("y", Key::ActYaml, Action::Yaml),
                ("/", Key::ActFilter, Action::Filter),
            ]);
        }
        parts.push((",", Key::ActSettings, Action::Settings));
    }
    let tail = [
        ("m", Key::ActMenu, Action::Menu),
        ("?", Key::ActHelp, Action::Help),
        ("q", Key::ActQuit, Action::Quit),
    ];
    let size = |(k, key, _): &(&str, Key, Action)| k.width() + tr(lang, *key).width() + 3;
    let mut used = tail.iter().map(size).sum::<usize>();
    let take = parts
        .iter()
        .take_while(|p| {
            used += size(p);
            used <= r.width as usize
        })
        .count();
    let mut spans = vec![];
    let mut x = r.x;
    for (k, key, action) in parts.into_iter().take(take).chain(tail) {
        let width = size(&(k, key, action)) as u16;
        let disabled = match action {
            Action::Op(op) => s.request(op).is_err(),
            Action::Shell => {
                !s.ops.docker
                    || s.retry.is_some()
                    || !matches!(&s.tree.selected,Some(TreeSel::Container(id)) if s.tree.items[id].state==crate::docker::ContainerState::Running)
            }
            _ => false,
        };
        let item = Span::raw(format!(" {k} {} ", tr(lang, key)));
        spans.push(if disabled { item.dim() } else { item });
        hits.register(Rect { x, width, ..r }, HitTarget::Footer(action));
        x += width;
    }
    f.render_widget(Line::from(spans).reversed(), r)
}

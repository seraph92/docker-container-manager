use super::*;
use crate::docker::resources::Kind;
pub fn draw(f: &mut Frame, s: &AppState, hits: &mut HitMap) {
    let p = &s.tools;
    let t = |k| tr(s.config.general.language, k);
    let area = f.area();
    if let Some(selected) = p.launcher {
        use crate::app::tools::MENU;
        let body = super::modal::popup(f, hits, t(Key::ActMenu), 54, MENU.len() as u16 + 4);
        for (i, (letter, number, label)) in MENU.into_iter().enumerate() {
            let row = Rect::new(body.x, body.y + i as u16, body.width, 1);
            hits.register(row, HitTarget::MenuItem(i));
            let fkey = if number <= 12 {
                format!("F{number}")
            } else {
                String::new()
            };
            let line = Paragraph::new(format!(
                "  {letter}   {} {fkey}",
                crate::text::column(t(label), 38)
            ));
            f.render_widget(
                if i == selected {
                    line.black().on_cyan()
                } else {
                    line
                },
                row,
            );
        }
        f.render_widget(
            Paragraph::new(t(Key::MenuHint)).centered().cyan(),
            Rect::new(body.x, body.bottom() - 1, body.width, 1),
        );
        return;
    }
    hits.register(area, HitTarget::ModalBackdrop);
    let [bar, list, details, hints, status] =
        Layout::vertical([Length(2), Min(1), Length(6), Length(2), Length(5)]).areas(area);
    if let Some(row) = &p.menu {
        use crate::jobs::Op;
        let project = matches!(row, crate::app::tree::TreeSel::Project(_));
        let mut actions = vec![];
        if s.tabs().contains(&crate::app::detail::Tab::Logs) {
            actions.push((Key::ActLogs, Action::Logs));
        }
        for op in [
            Op::Start,
            Op::Stop,
            Op::Restart,
            Op::Kill,
            Op::Up,
            Op::Down,
            Op::Pull,
            Op::Build,
            Op::Recreate,
            Op::Remove,
        ] {
            if s.request(op).is_ok() {
                actions.push((op.key(), Action::Op(op)))
            }
        }
        actions.push(if project {
            (Key::ActYaml, Action::Yaml)
        } else {
            (Key::ActShell, Action::Shell)
        });
        let rect = Rect::new(area.width / 2 - 16, 3, 32, actions.len() as u16 + 2);
        f.render_widget(ratatui::widgets::Clear, rect);
        f.render_widget(Block::bordered().title(" Esc "), rect);
        for (i, (label, a)) in actions.into_iter().enumerate() {
            let line = Rect::new(rect.x + 1, rect.y + 1 + i as u16, 30, 1);
            hits.register(line, HitTarget::Footer(a));
            f.render_widget(Paragraph::new(t(label)).centered().cyan(), line)
        }
        return;
    }
    if let Some(kind) = p.kind {
        for (i, (k, title)) in [
            (Kind::Images, Key::Images),
            (Kind::Volumes, Key::Volumes),
            (Kind::Networks, Key::Networks),
        ]
        .into_iter()
        .enumerate()
        {
            let rect = Rect::new(i as u16 * 24, 0, 24, 1);
            hits.register(rect, HitTarget::DetailTab(i));
            let tab = Paragraph::new(format!(" {}  {}  F{} ", i + 1, t(title), i + 5));
            f.render_widget(
                if kind == k {
                    tab.black().on_cyan()
                } else {
                    tab.cyan()
                },
                rect,
            );
        }
        let start = p.index.saturating_sub(list.height as usize - 1);
        for (i, row) in p
            .rows
            .iter()
            .enumerate()
            .skip(start)
            .take(list.height as usize)
        {
            let rect = Rect::new(1, list.y + (i - start) as u16, list.width - 2, 1);
            hits.register(rect, HitTarget::JobRow(i));
            let usage = if p.hub != 0 {
                row.details.clone()
            } else if row.users.is_empty() {
                t(Key::UnusedResource).into()
            } else {
                row.users.join(", ")
            };
            let line = Paragraph::new(format!(
                " {}   {}",
                crate::text::column(&row.name, 42),
                usage
            ));
            f.render_widget(if i == p.index { line.reversed() } else { line }, rect)
        }
        if let Some(row) = p.rows.get(p.index) {
            f.render_widget(
                Paragraph::new(format!(
                    "{}\n{}\n{}",
                    row.id,
                    row.details,
                    row.users.join(", ")
                ))
                .wrap(Wrap { trim: true })
                .block(Block::bordered().title(row.name.as_str())),
                details,
            );
        }
        let hint = match kind {
            Kind::Networks => t(Key::NetworkKeys),
            Kind::Images => t(Key::ImageKeys),
            Kind::Volumes => t(Key::VolumeKeys),
        };
        f.render_widget(
            Paragraph::new(format!("{}\n{}", t(Key::ResourceKeys), hint)).cyan(),
            hints,
        );
    }
    let msg = if p.confirm_login
        && let Some(host) = &p.login
    {
        format!(
            "{}  {}",
            trf(s.config.general.language, Key::LoginAsk, &[("host", host)]),
            t(Key::AcceptTask)
        )
    } else if let Some((project, delete)) = &p.removal {
        format!(
            "{} {}
{}",
            t(if *delete {
                Key::DeleteResource
            } else {
                Key::Forget
            }),
            project.config_files[0].display(),
            t(Key::AcceptTask)
        )
    } else if let Some((key, field)) = &p.field {
        let root = if matches!(key, Key::NewWeb | Key::NewCache) {
            s.config
                .general
                .stack_roots
                .get(p.root)
                .map(|r| format!(" [↑↓ / Tab] {}\n", r.display()))
                .unwrap_or_default()
        } else {
            String::new()
        };
        let (left, right) = field.split();
        format!("{root}{} › {left}▏{right}  [Enter / Esc]", t(*key))
    } else if let Some((_, label)) = &p.pending {
        format!("{}   {}", label, t(Key::AcceptTask))
    } else if p.busy {
        t(Key::InfoLoading).into()
    } else {
        p.status.clone()
    };
    let dst = if p.kind.is_some() {
        status
    } else {
        Rect::new(2, bar.y + area.height / 2 - 2, area.width - 4, 5)
    };
    f.render_widget(ratatui::widgets::Clear, dst);
    f.render_widget(
        Paragraph::new(msg)
            .wrap(Wrap { trim: true })
            .yellow()
            .block(Block::bordered()),
        dst,
    );
}

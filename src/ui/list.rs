use super::*;
use crate::{app::tree::TreeSel, docker::*, text::column};
use ratatui::{
    style::Color,
    text::{Line, Span},
};

pub fn short_image(image: &str) -> String {
    let without_digest = image.split_once('@').map_or(image, |(left, _)| left);
    if let Some((first, rest)) = without_digest.split_once('/')
        && (first.contains(['.', ':']) || first == "localhost")
    {
        return rest.to_owned();
    }
    without_digest.to_owned()
}

pub fn draw(f: &mut Frame, s: &AppState, hits: &mut HitMap, rect: Rect) {
    let l = s.config.general.language;
    let t = &s.tree;
    let block = Block::bordered()
        .title(format!(
            "{} {} ",
            if s.detail.focus { "" } else { "▶" },
            tr(l, Key::ListTitle)
        ))
        .border_style(if s.detail.focus {
            Color::Reset
        } else {
            Color::Cyan
        });
    let block = if s.no_color && !s.detail.focus {
        block.border_type(ratatui::widgets::BorderType::Thick)
    } else {
        block
    };
    let area = block.inner(rect);
    f.render_widget(block, rect);
    hits.register(rect, HitTarget::List);
    let ports = if f.area().width >= 140 { 18 } else { 0 };
    let image_col = if f.area().width >= 160 { 24 } else { 0 };
    let w = (area.width as usize).saturating_sub(32 + ports + image_col);
    let header = format!(
        "{}{}{}{}{}{}",
        column(tr(l, Key::ListColName), w),
        column(tr(l, Key::ListColState), 15),
        column(tr(l, Key::ListColCpu), 7),
        column(tr(l, Key::ListColMem), 10),
        column(tr(l, Key::ListColPorts), ports),
        column(tr(l, Key::ListColImage), image_col),
    );
    f.render_widget(Line::from(header).dark_gray().bold(), area);
    let line = |y| Rect::new(area.x, area.y + 1 + y, area.width, 1);
    if t.rows.is_empty() {
        let text = if t.filter.text.is_empty() {
            tr(l, Key::ListEmpty).into()
        } else {
            trf(l, Key::ListNoMatch, &[("q", &t.filter.text)])
        };
        f.render_widget(Line::from(text).centered().dark_gray(), line(0));
    }
    for (i, row) in t
        .rows
        .iter()
        .enumerate()
        .skip(t.offset)
        .take(area.height.saturating_sub(1) as usize)
    {
        let r = line((i - t.offset) as u16);
        hits.register(r, HitTarget::ListRow(row.clone()));
        let mut spans = vec![];
        let (cpu, mem) = super::detail::values(t.totals(t.ids(row).iter()));
        let metrics = format!("{cpu:>7}{mem:>10}");
        let busy = s.ops.running().any(|j| &j.req.target == row);
        match row {
            TreeSel::Project(k) => {
                let Some(p) = t.project(k) else { continue };
                hits.register(Rect { width: 2, ..r }, HitTarget::ListToggle(row.clone()));
                let icon = if busy {
                    s.ops.spinner()
                } else if t.collapsed.contains(k) {
                    "▸"
                } else {
                    "▾"
                };
                let name = match k {
                    ProjectKey::Compose(n) => n,
                    ProjectKey::Standalone => tr(l, Key::ListStandalone),
                };
                let suffix = if p.ghost {
                    format!(" {}", tr(l, Key::ListDown))
                } else {
                    String::new()
                };
                let running = p
                    .containers
                    .iter()
                    .filter(|id| {
                        t.items
                            .get(*id)
                            .is_some_and(|c| c.state == ContainerState::Running)
                    })
                    .count();
                spans.push(Span::raw(column(&format!("{icon} {name}{suffix}"), w)).bold());
                spans.push(
                    Span::raw(column(&format!("{running}/{}", p.containers.len()), 15)).bold(),
                );
                spans.push(Span::raw(metrics));
            }
            TreeSel::Container(id) => {
                let c = &t.items[id];
                let symbol = if busy {
                    s.ops.spinner().cyan()
                } else {
                    match c.state {
                        ContainerState::Running => "●".green(),
                        ContainerState::Exited => "○".dark_gray(),
                        ContainerState::Dead => "✕".red(),
                        _ => "◐".yellow(),
                    }
                };
                let mut name = c.name.clone();
                if let Some(m) = &c.compose {
                    if !m.service.is_empty() && m.service != name {
                        name.push_str(&format!(" [{}]", m.service))
                    }
                    if m.oneoff {
                        name.push_str(&format!(" {}", tr(l, Key::ListOneoff)))
                    }
                }
                let health = match c.health {
                    Health::Healthy => " ✓".green(),
                    Health::Unhealthy => " ✗".red(),
                    Health::Starting => " …".yellow(),
                    Health::None => "".white(),
                };
                let loop_badge = match s.ops.loop_count(id) {
                    Some(n) => format!(" ↻{n}").yellow(),
                    None => "".white(),
                };
                let badges_w = health.width() + loop_badge.width();
                let name = crate::text::truncate_width(&name, w.saturating_sub(5 + badges_w));
                let padding = w.saturating_sub(4 + name.width() + badges_w);
                spans.extend([
                    Span::raw("  "),
                    symbol,
                    Span::raw(format!(" {name}")),
                    health,
                    loop_badge,
                    Span::raw(" ".repeat(padding)),
                    Span::raw(column(&c.status_text, 15)),
                    Span::raw(metrics),
                ]);
                if ports > 0 {
                    let port_text = if let Some(p) = c.ports.first() {
                        let mapping = p.public.map_or_else(
                            || p.private.to_string(),
                            |n| format!("{n}→{}", p.private),
                        );
                        let extra = if c.ports.len() > 1 {
                            format!(" +{}", c.ports.len() - 1)
                        } else {
                            String::new()
                        };
                        format!(" {mapping}/{}{extra}", p.proto)
                    } else {
                        String::new()
                    };
                    if image_col > 0 {
                        spans.push(Span::raw(column(&port_text, ports)));
                        spans.push(Span::raw(column(&short_image(&c.image), image_col)));
                    } else if !port_text.is_empty() {
                        spans.push(Span::raw(port_text));
                    }
                }
            }
        }
        let mut text = Line::from(spans);
        if t.selected.as_ref() == Some(row) {
            text = text.reversed().bold()
        }
        if s.retry.is_some() {
            text = text.dim()
        }
        f.render_widget(text, r)
    }
}

#[test]
fn short_image_names() {
    assert_eq!(short_image("nginx:1.25"), "nginx:1.25");
    assert_eq!(short_image("ghcr.io/org/app:1.0"), "org/app:1.0");
    assert_eq!(short_image("localhost:5000/web@sha256:deadbeef"), "web");
    assert_eq!(
        short_image("docker.io/library/redis:7-alpine"),
        "library/redis:7-alpine"
    );
}

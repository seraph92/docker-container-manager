use super::*;
use crate::{
    app::{detail::Tab, tree::TreeSel},
    text::fmt_bytes,
};
use ratatui::{style::Color, text::Line};

pub fn draw(f: &mut Frame, s: &AppState, hits: &mut HitMap, r: Rect) {
    let l = s.config.general.language;
    let title = tr(l, Key::DetailTitle);
    let block = if s.detail.focus {
        Block::bordered()
            .title(format!("▶ {title} "))
            .border_style(Color::Cyan)
    } else {
        Block::bordered().title(format!(" {title} "))
    };
    let block = if s.detail.tab == Tab::Logs {
        let mut b = Block::bordered().title(logs::title(s));
        if s.detail.focus {
            b = b.border_style(Color::Cyan)
        }
        b
    } else {
        block
    };
    let block = if s.no_color && s.detail.focus {
        block.border_type(ratatui::widgets::BorderType::Thick)
    } else {
        block
    };
    let area = block.inner(r);
    f.render_widget(block, r);
    hits.register(r, HitTarget::Detail);
    let [header, content] = Layout::vertical([Length(1), Min(0)]).areas(area);
    let mut x = area.x;
    for (i, &tab) in s.tabs().iter().enumerate() {
        let label = tr(l, tab.key());
        let rect = Rect {
            x,
            width: label.width() as u16 + 2,
            ..header
        };
        hits.register(rect, HitTarget::DetailTab(i));
        let text = if tab == s.detail.tab {
            Line::from(format!("[{label}]")).cyan().bold()
        } else {
            Line::from(format!(" {label} "))
        };
        f.render_widget(text, rect);
        x += rect.width + 1;
    }
    hits.register(content, HitTarget::DetailScroll);
    let Some(row) = &s.tree.selected else { return };
    if s.detail.tab == Tab::Logs {
        logs::draw(f, s, content)
    } else {
        let lines = if s.detail.tab == Tab::Stats {
            stats(s, row, content.width as usize)
        } else {
            info::lines(s, row, content.width as usize)
        };
        let scroll = s
            .detail
            .scroll
            .min(lines.len().saturating_sub(content.height as usize));
        f.render_widget(
            Paragraph::new(
                lines
                    .into_iter()
                    .skip(scroll)
                    .take(content.height as usize)
                    .collect::<Vec<_>>(),
            ),
            content,
        )
    }
}
fn graph(data: &[f64], width: usize) -> String {
    let chars = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
    let max = data.iter().copied().fold(0., f64::max).max(0.01);
    data.iter()
        .skip(data.len().saturating_sub(width))
        .map(|&v| chars[((v / max * 7.).round() as usize).min(7)])
        .collect()
}
pub(super) fn stats(s: &AppState, row: &TreeSel, width: usize) -> Vec<Line<'static>> {
    let l = s.config.general.language;
    let t = &s.tree;
    if !s.config.refresh.stats_enabled {
        return vec![tr(l, Key::StatsDisabled).into()];
    }
    let ids = t.ids(row);
    let Some((cpu, mem)) = t.totals(ids.iter()) else {
        return vec![
            tr(
                l,
                if ids
                    .iter()
                    .any(|id| t.items[id].state == crate::docker::ContainerState::Running)
                {
                    Key::InfoLoading
                } else {
                    Key::StatsNotRunning
                },
            )
            .into(),
        ];
    };
    let mut cpus = [0.; 120];
    let mut memory = [0.; 120];
    for h in ids.iter().filter_map(|id| t.stats.get(id)) {
        for (v, x) in cpus.iter_mut().rev().zip(h.cpu.iter().rev()) {
            *v += x
        }
        for (v, x) in memory.iter_mut().rev().zip(h.mem.iter().rev()) {
            *v += *x as f64
        }
    }
    let mut lines = vec![
        Line::from(format!("{}  {cpu:.1}%", tr(l, Key::StatsCpu))).bold(),
        Line::from(graph(&cpus, width)).cyan(),
    ];
    let mut label = format!("{}  {}", tr(l, Key::StatsMem), fmt_bytes(mem));
    if let TreeSel::Container(id) = row {
        let h = t.stats[id].latest;
        label.push_str(&format!(
            " / {} ({:.1}%)",
            fmt_bytes(h.mem_limit),
            h.mem_pct
        ));
    }
    lines.extend([
        Line::from(label).bold(),
        Line::from(graph(&memory, width)).green(),
    ]);
    let rate_line = |key, rin: Option<f64>, rout: Option<f64>, tin: u64, tout: u64| {
        let fmt = |v: Option<f64>| v.map_or_else(|| "-".into(), |r| fmt_bytes(r as u64));
        Line::from(trf(
            l,
            key,
            &[
                ("rin", &fmt(rin)),
                ("rout", &fmt(rout)),
                ("tin", &fmt_bytes(tin)),
                ("tout", &fmt_bytes(tout)),
            ],
        ))
    };
    match row {
        TreeSel::Container(id) => {
            let entry = &t.stats[id];
            let h = entry.latest;
            let r = entry.rate;
            lines.push(rate_line(
                Key::StatsNetRate,
                r.map(|v| v.net_rx),
                r.map(|v| v.net_tx),
                h.net_rx,
                h.net_tx,
            ));
            lines.push(rate_line(
                Key::StatsBlockRate,
                r.map(|v| v.blk_read),
                r.map(|v| v.blk_write),
                h.blk_read,
                h.blk_write,
            ));
            lines.push(Line::from(format!(
                "{}  {}",
                tr(l, Key::StatsPids),
                h.pids.map_or("-".into(), |n| n.to_string())
            )))
        }
        TreeSel::Project(_) => {
            let mut has_rate = false;
            let (mut nr, mut nt, mut br, mut bw) = (0.0, 0.0, 0.0, 0.0);
            let (mut tnr, mut tnt, mut tbr, mut tbw) = (0u64, 0u64, 0u64, 0u64);
            for h in ids.iter().filter_map(|id| t.stats.get(id)) {
                tnr += h.latest.net_rx;
                tnt += h.latest.net_tx;
                tbr += h.latest.blk_read;
                tbw += h.latest.blk_write;
                if let Some(r) = h.rate {
                    has_rate = true;
                    nr += r.net_rx;
                    nt += r.net_tx;
                    br += r.blk_read;
                    bw += r.blk_write;
                }
            }
            lines.push(rate_line(
                Key::StatsNetRate,
                has_rate.then_some(nr),
                has_rate.then_some(nt),
                tnr,
                tnt,
            ));
            lines.push(rate_line(
                Key::StatsBlockRate,
                has_rate.then_some(br),
                has_rate.then_some(bw),
                tbr,
                tbw,
            ));
            for id in ids {
                let (cpu, mem) = values(
                    t.stats
                        .get(id)
                        .map(|h| (h.latest.cpu_pct, h.latest.mem_used)),
                );
                lines.push(Line::from(format!(
                    "{} {cpu:>7} {mem:>10}",
                    crate::text::column(&t.items[id].name, width.saturating_sub(19))
                )))
            }
        }
    }
    lines
}
pub fn values(value: Option<(f64, u64)>) -> (String, String) {
    value.map_or_else(
        || ("-".into(), "-".into()),
        |(cpu, mem)| (format!("{cpu:.1}%"), fmt_bytes(mem)),
    )
}
#[test]
fn graphs() {
    assert_eq!(graph(&[0., 1., 2.], 2), "▅█");
    assert_eq!(values(None).0, "-")
}

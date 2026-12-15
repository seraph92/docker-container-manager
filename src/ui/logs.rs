use super::*;
use crate::docker::{LogStream, logs::LogLine};
use ansi_to_tui::IntoText;
use ratatui::text::{Line, Span};

pub fn title(s: &AppState) -> Line<'static> {
    let l = s.config.general.language;
    let log = &s.logs;
    let name = log
        .id
        .as_ref()
        .and_then(|id| s.tree.items.get(id))
        .map_or_else(
            || log.id.as_deref().unwrap_or_default(),
            |c| c.name.as_str(),
        );
    let label = trf(l, Key::LogsTitle, &[("name", name)]);
    let status = if log.period != (None, None) {
        format!(
            "{}…{}",
            log.period.0.unwrap_or(0),
            log.period.1.unwrap_or(0)
        )
        .cyan()
    } else if log.paused.is_some() {
        trf(l, Key::LogsPaused, &[("n", &log.added.to_string())]).yellow()
    } else {
        tr(l, Key::LogsFollow).green()
    };
    Line::from(vec![
        Span::raw(format!(
            "{} {label} │ ",
            if s.detail.focus { "▶" } else { "" }
        )),
        status,
        Span::raw(format!(
            " {} {} {}/{} ",
            if log.wrap { tr(l, Key::LogsWrap) } else { "" },
            if log.timestamps {
                tr(l, Key::LogsTime)
            } else {
                ""
            },
            log.buf.lines.len(),
            log.buf.cap
        )),
    ])
}
fn line<'a>(s: &AppState, item: &'a LogLine) -> Line<'a> {
    let log = &s.logs;
    let mut spans = vec![if item.stream == LogStream::Stderr {
        "▌".red()
    } else {
        " ".white()
    }];
    if log.timestamps {
        spans.push(
            Span::raw(item.ts.map_or_else(
                || " ".repeat(20),
                |ts| {
                    format!(
                        "{} ",
                        ts.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M:%S")
                    )
                },
            ))
            .dark_gray(),
        )
    }
    let matches = log.buf.highlights(&item.plain);
    if !matches.is_empty() {
        let current = log.buf.current.and_then(|i| log.buf.matches.get(i)) == Some(&item.seq);
        let mut start = 0;
        for r in matches {
            spans.push(Span::raw(&item.plain[start..r.start]));
            let part = Span::raw(&item.plain[r.clone()]);
            spans.push(if current {
                part.black().on_yellow()
            } else {
                part.reversed()
            });
            start = r.end
        }
        spans.push(Span::raw(&item.plain[start..]));
    } else if !s.no_color
        && s.config.logs.ansi == "render"
        && item.styled.contains('\x1b')
        && let Ok(text) = item.styled.as_bytes().into_text()
    {
        for row in text.lines {
            spans.extend(row.spans)
        }
    } else {
        spans.push(Span::raw(&item.plain))
    }
    Line::from(spans)
}
pub fn draw(f: &mut Frame, s: &AppState, area: Rect) {
    let log = &s.logs;
    let l = s.config.general.language;
    let mut lines: Vec<_> = log
        .buf
        .lines
        .iter()
        .skip(log.top())
        .take(area.height as usize)
        .map(|item| line(s, item))
        .collect();
    if log.loading {
        lines.push(Line::from(tr(l, Key::LogsLoading)).dark_gray())
    }
    if log.ended {
        lines.push(Line::from(format!("── {} ──", tr(l, Key::LogsEnded))).yellow())
    }
    let widget = Paragraph::new(lines);
    f.render_widget(
        if log.wrap {
            widget.wrap(Wrap { trim: false })
        } else {
            widget.scroll((0, log.horizontal))
        },
        area,
    )
}

mod detail;
mod footer;
pub mod hitmap;
mod info;
mod list;
mod logs;
mod modal;
mod settings;
mod summary;
mod tools;
pub use settings::help_lines;
pub fn panels(body: Rect) -> [Rect; 2] {
    if body.width < 120 {
        Layout::vertical([Percentage(45), Percentage(55)]).areas(body)
    } else {
        Layout::horizontal([Percentage(50), Percentage(50)]).areas(body)
    }
}
use crate::{
    app::AppState,
    i18n::{Key, tr, trf},
    input::keymap::Action,
};
use hitmap::{HitMap, HitTarget};
use ratatui::{
    Frame,
    layout::{Constraint::*, Layout, Rect},
    style::Stylize,
    widgets::{Block, Paragraph, Wrap},
};
use unicode_width::UnicodeWidthStr;

pub fn draw(f: &mut Frame, s: &AppState, hits: &mut HitMap) {
    render(f, s, hits);
    if s.no_color {
        use ratatui::style::{Color, Modifier};
        for cell in &mut f.buffer_mut().content {
            if cell.bg == Color::Yellow {
                cell.modifier
                    .insert(Modifier::REVERSED | Modifier::UNDERLINED)
            }
            cell.fg = Color::Reset;
            cell.bg = Color::Reset;
        }
    }
}
fn render(f: &mut Frame, s: &AppState, hits: &mut HitMap) {
    hits.clear();
    let area = f.area();
    let lang = s.config.general.language;
    if area.width < 80 || area.height < 24 {
        let text = trf(
            lang,
            Key::UiTooSmall,
            &[
                ("w", &area.width.to_string()),
                ("h", &area.height.to_string()),
            ],
        );
        f.render_widget(
            Paragraph::new(text)
                .centered()
                .wrap(Wrap { trim: true })
                .yellow(),
            area,
        );
        return;
    }
    if s.tools.kind.is_some() {
        return tools::draw(f, s, hits);
    }
    let [bar, body, status, footer] =
        Layout::vertical([Length(1), Min(0), Length(1), Length(1)]).areas(area);
    f.render_widget(
        Paragraph::new(summary::summary(s, bar.width as usize))
            .cyan()
            .bold(),
        bar,
    );
    if s.ops.unseen > 0 || s.ops.jobs.iter().any(|j| j.unread) {
        let label = format!(
            " ⚠ {} ",
            s.ops.unseen + s.ops.jobs.iter().filter(|j| j.unread).count()
        );
        let width = label.width() as u16;
        let r = Rect::new(bar.right() - width, bar.y, width, 1);
        f.render_widget(Paragraph::new(label).black().on_yellow(), r);
        hits.register(r, HitTarget::SummaryAlerts);
    }
    let [left, right] = panels(body);
    if !s.detail.zoom {
        list::draw(f, s, hits, left);
    }
    detail::draw(f, s, hits, if s.detail.zoom { body } else { right });
    let mut scroll = 0;
    let text = if let Some(edit) = &s.logs.edit {
        let prefix = format!(" / {} ", tr(lang, Key::SearchPrompt));
        let col = (prefix.width() + edit.width()) as u16;
        scroll = col.saturating_sub(status.width - 1);
        f.set_cursor_position((status.x + col - scroll, status.y));
        format!("{prefix}{}", edit.text)
    } else if s.tree.editing {
        let prefix = format!(" / {} ", tr(lang, Key::FilterPrompt));
        let col = (prefix.width() + s.tree.filter.width()) as u16;
        scroll = col.saturating_sub(status.width - 1);
        f.set_cursor_position((status.x + col - scroll, status.y));
        format!("{prefix}{}", s.tree.filter.text)
    } else if let Some(n) = s.retry {
        trf(lang, Key::ConnRetrying, &[("s", &n.to_string())])
    } else if let Some((msg, _)) = &s.toast {
        format!(" {msg}")
    } else if s.logs.active && !s.logs.buf.query.is_empty() {
        let b = &s.logs.buf;
        if b.matches.is_empty() {
            tr(lang, Key::SearchNoMatch).into()
        } else {
            trf(
                lang,
                Key::SearchMatches,
                &[
                    ("i", &b.current.map_or(0, |i| i + 1).to_string()),
                    ("n", &b.matches.len().to_string()),
                ],
            )
        }
    } else if !s.tree.filter.text.is_empty() {
        trf(lang, Key::FilterActive, &[("q", &s.tree.filter.text)])
    } else {
        String::new()
    };
    f.render_widget(Paragraph::new(text).scroll((0, scroll)).yellow(), status);
    footer::draw(f, s, hits, footer);
    if s.tools.open() {
        tools::draw(f, s, hits)
    } else if let Some(m) = &s.modal {
        modal::draw(f, s, hits, m)
    }
}
#[test]
fn layouts() {
    use crate::{config::Config, i18n::Lang};
    use ratatui::{Terminal, backend::TestBackend};
    for (w, h, lang, expected) in [
        (79, 24, Lang::En, "79×24"),
        (80, 23, Lang::Ko, "80×23"),
        (80, 24, Lang::Ko, "q 종 료"),
        (80, 24, Lang::En, "q Quit"),
    ] {
        let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
        let mut s = AppState {
            config: Config::default(),
            ..Default::default()
        };
        s.config.general.language = lang;
        term.draw(|f| draw(f, &s, &mut HitMap::default())).unwrap();
        // Wide glyphs occupy two cells, with a blank continuation cell.
        let text: String = term
            .backend()
            .buffer()
            .content
            .iter()
            .map(|c| c.symbol())
            .collect();
        assert!(text.contains(expected), "{text}");
    }
}
pub fn max_scroll(s: &AppState) -> usize {
    let Some(row) = s.tree.selected.as_ref() else {
        return 0;
    };
    let len = if s.detail.tab == crate::app::detail::Tab::Stats {
        detail::stats(s, row, s.detail.width).len()
    } else {
        info::lines(s, row, s.detail.width).len()
    };
    len.saturating_sub(s.detail.height)
}

use super::*;
use crate::{app::settings::FIELDS, text::column};
use ratatui::text::Line;

pub fn draw(f: &mut Frame, s: &AppState, hits: &mut HitMap, index: usize) {
    let lang = s.config.general.language;
    let area = modal::popup(f, hits, tr(lang, Key::SettingsTitle), 76, 24);
    let row = |y: u16| {
        Rect::new(
            area.x,
            area.y + y.min(area.height.saturating_sub(1)),
            area.width,
            1,
        )
    };
    let values = s.setting_values();
    let max_rows = area.height.saturating_sub(5) as usize;
    let skip = index
        .saturating_sub(max_rows.saturating_sub(1))
        .min(16usize.saturating_sub(max_rows));
    for (i, &key) in FIELDS.iter().enumerate() {
        if i < skip || i >= skip + max_rows {
            continue;
        }
        let r = row((i - skip) as u16);
        let text = Line::from(format!(
            " {} {} ◀ {} ▶",
            if index == i { "▶" } else { " " },
            column(tr(lang, key), 27),
            column(&values[i], r.width.saturating_sub(36) as usize)
        ));
        f.render_widget(if index == i { text.reversed() } else { text }, r);
        hits.register(r, HitTarget::SettingsRow(i));
        hits.register(
            Rect {
                x: r.x + 31,
                width: 2,
                ..r
            },
            HitTarget::SettingsArrow(i, -1),
        );
        hits.register(
            Rect {
                x: r.right() - 2,
                width: 2,
                ..r
            },
            HitTarget::SettingsArrow(i, 1),
        );
    }
    if 15 >= skip && 15 < skip + max_rows {
        let roots_r = row((15 - skip) as u16);
        let roots_label = trf(
            lang,
            Key::SettingsRoots,
            &[("n", &s.config.general.stack_roots.len().to_string())],
        );
        let roots_text = Line::from(format!(
            " {} {}   Enter",
            if index == 15 { "▶" } else { " " },
            column(&roots_label, 27),
        ));
        f.render_widget(
            if index == 15 {
                roots_text.reversed()
            } else {
                roots_text
            },
            roots_r,
        );
        hits.register(roots_r, HitTarget::SettingsRow(15));
    }
    let hook_val = tr(
        lang,
        if s.config.alerts.command.is_empty() {
            Key::ValueUnset
        } else {
            Key::ValueSet
        },
    );
    f.render_widget(
        Line::from(format!(
            "   {}   {hook_val}",
            column(tr(lang, Key::SettingsHook), 27)
        ))
        .dark_gray(),
        row(area.height.saturating_sub(4)),
    );
    let btn_y = area.y + area.height.saturating_sub(3);
    for (i, label) in [(16, Key::SettingsReset), (17, Key::CommonClose)] {
        let r = Rect::new(
            area.x + if i == 16 { 1 } else { area.width - 25 },
            btn_y,
            24,
            1,
        );
        let text = Line::from(format!("[ {} ]", tr(lang, label))).centered();
        f.render_widget(if i == index { text.reversed() } else { text }, r);
        hits.register(r, HitTarget::SettingsRow(i));
    }
    if let Some(result) = &s.settings.result {
        f.render_widget(
            Line::from(result.as_str()).cyan(),
            row(area.height.saturating_sub(2)),
        )
    }
    f.render_widget(
        Line::from(tr(lang, Key::SettingsHint))
            .centered()
            .dark_gray(),
        row(area.height.saturating_sub(1)),
    );
}
pub fn help_lines(s: &AppState) -> Vec<Line<'static>> {
    use Key::*;
    let l = s.config.general.language;
    let mut out = vec![];
    for (keys, k) in [
        ("", HelpGlobal),
        ("m  a", HelpMenu),
        ("? F1  , F2  H J M", HelpPanels),
        ("Tab z 1–5 [ ] Esc", HelpTabs),
        ("q  Ctrl+C", HelpQuit),
        ("", HelpList),
        ("j/k ↑↓ g/G PgUp/Dn Ctrl+u/d", HelpNav),
        ("h/l ←→ Space Enter", HelpExpand),
        ("/ o i", HelpFind),
        ("s S r K e", HelpControl),
        ("u D p y", HelpProject),
        ("U / P", ActServiceUp),
        ("B R X", HelpMore),
        ("m t / m x", HelpAdvanced),
        ("m u / m d", HelpDown),
        ("m e  m w/r  m i/v/n", HelpStacks),
        ("", HelpDetail),
        ("j/k ↑↓ g/G PgUp/Dn", HelpScroll),
        ("v L", HelpLabels),
        ("", HelpLogs),
        ("G f x", HelpFollow),
        ("/ n/N", HelpSearch),
        ("t w h/l s", HelpLogOptions),
        ("S r K e", HelpLogControl),
        ("", SettingsTitle),
        ("j/k ←/→ Esc", HelpSettings),
        ("y n Tab", HelpConfirm),
        ("J", JobHint),
        ("", HelpMouse),
        ("•", HelpMouseActions),
        ("•", HelpWheel),
        ("•", HelpMouseSelectTip),
    ] {
        out.push(if keys.is_empty() {
            Line::from(format!("── {} ──", tr(l, k))).cyan().bold()
        } else if keys == "•" {
            Line::from(format!("• {}", tr(l, k)))
        } else {
            Line::from(format!("{}  {}", column(keys, 28), tr(l, k)))
        })
    }
    for (key, path) in [
        (HelpConfigPath, &s.settings.config_path),
        (HelpLogPath, &s.settings.log_path),
    ] {
        out.push(Line::from(trf(
            l,
            key,
            &[("path", &path.display().to_string())],
        )))
    }
    out
}
pub fn help(f: &mut Frame, s: &AppState, hits: &mut HitMap, offset: usize) {
    let l = s.config.general.language;
    let r = f.area();
    let area = modal::popup(
        f,
        hits,
        tr(l, Key::HelpTitle),
        r.width * 9 / 10,
        r.height * 9 / 10,
    );
    let [body, hint] = Layout::vertical([Min(0), Length(1)]).areas(area);
    let lines = help_lines(s);
    let offset = offset.min(lines.len().saturating_sub(body.height as usize));
    f.render_widget(
        Paragraph::new(lines)
            .scroll((offset as u16, 0))
            .wrap(Wrap { trim: false }),
        body,
    );
    f.render_widget(
        Line::from(tr(l, Key::ScrollHint)).centered().dark_gray(),
        hint,
    )
}

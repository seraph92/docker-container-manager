use super::*;
use crate::{
    app::{operations::Modal, tree::TreeSel},
    jobs::{Op, Request, Status},
};
use ratatui::{style::Color, text::Line, widgets::Clear};
pub fn popup(f: &mut Frame, hits: &mut HitMap, title: &str, w: u16, h: u16) -> Rect {
    let area = f.area();
    let w = w.min(area.width - 4);
    let h = h.min(area.height - 4);
    let r = Rect::new((area.width - w) / 2, (area.height - h) / 2, w, h);
    let block = Block::bordered()
        .title(format!(" {title} "))
        .border_style(Color::Cyan);
    let inner = block.inner(r);
    // Do not leave half of a wide glyph under a modal border.
    for y in r.y..r.bottom() {
        for x in [r.x - 1, r.right() - 1] {
            let cell = &mut f.buffer_mut()[(x, y)];
            if cell.symbol().width() > 1 {
                cell.reset()
            }
        }
    }
    f.render_widget(Clear, r);
    f.render_widget(block, r);
    hits.register(area, HitTarget::ModalBackdrop);
    hits.register(inner, HitTarget::ModalScroll);
    inner
}
fn prompt(s: &AppState, req: Option<&Request>) -> (String, String) {
    let l = s.config.general.language;
    let Some(req) = req else {
        return (
            tr(l, Key::ActQuit).into(),
            trf(
                l,
                Key::ConfirmQuitJobs,
                &[("n", &s.ops.running().count().to_string())],
            ),
        );
    };
    let label = tr(l, req.op.key());
    let key = match (&req.target, req.op) {
        (_, Op::Recreate) => Key::ConfirmRecreate,
        (_, Op::Remove) => Key::ConfirmRemove,
        (_, Op::Kill) => Key::ConfirmKillContainer,
        (_, Op::Up) => Key::ConfirmUp,
        (_, Op::Down) => Key::ConfirmDown,
        (_, Op::Pull) => Key::ConfirmPull,
        (TreeSel::Project(_), _) => Key::ConfirmProjectOp,
        (_, Op::Restart) => Key::ConfirmRestartContainer,
        _ => Key::ConfirmStopContainer,
    };
    let display_name = match &req.service {
        Some(service) => format!("{}/{service}", req.name),
        None => req.name.clone(),
    };
    let mut text = trf(l, key, &[("op", label), ("name", &display_name)]);
    if matches!(req.target, TreeSel::Project(_)) {
        let mut names = req
            .ids
            .iter()
            .take(5)
            .filter_map(|id| s.tree.items.get(id).map(|c| c.name.clone()))
            .collect::<Vec<_>>();
        if req.ids.len() > 5 {
            names.push(trf(
                l,
                Key::ConfirmMore,
                &[("n", &(req.ids.len() - 5).to_string())],
            ))
        }
        text.push('\n');
        text.push_str(&trf(
            l,
            Key::ConfirmProjectList,
            &[
                ("n", &req.ids.len().to_string()),
                ("list", &names.join(", ")),
            ],
        ));
    }
    (label.into(), text)
}
pub fn draw(f: &mut Frame, s: &AppState, hits: &mut HitMap, modal: &Modal) {
    let l = s.config.general.language;
    match modal {
        Modal::Settings(index) => settings::draw(f, s, hits, *index),
        Modal::Help(offset) => settings::help(f, s, hits, *offset),
        Modal::Reset(cancel) => {
            let area = popup(f, hits, tr(l, Key::SettingsTitle), 66, 8);
            f.render_widget(
                Line::from(tr(l, Key::ConfirmResetSettings)).centered(),
                area,
            );
            for (i, k) in [Key::CommonYes, Key::CommonCancel].into_iter().enumerate() {
                let r = Rect::new(area.x + 12 + i as u16 * 20, area.y + 3, 20, 1);
                let label = Line::from(format!("[ {} ]", tr(l, k))).centered();
                f.render_widget(
                    if *cancel == (i == 1) {
                        label.reversed()
                    } else {
                        label
                    },
                    r,
                );
                hits.register(r, HitTarget::DialogButton(i));
            }
        }

        Modal::Save(form) => {
            let area = popup(f, hits, tr(l, Key::SaveTitle), 80, 12);
            let row = |i: u16| Rect::new(area.x, area.y + i, area.width, 1);
            f.render_widget(
                Line::from(format!("{}  {}", tr(l, Key::SaveContainer), form.name)),
                row(0),
            );
            let buffer = trf(
                l,
                Key::SaveBuffer,
                &[("n", &s.logs.buf.lines.len().to_string())],
            );
            let choices = [
                format!(
                    "{}  ({}) {}   ({}) {}",
                    tr(l, Key::SaveSource),
                    if form.full { " " } else { "●" },
                    buffer,
                    if form.full { "●" } else { " " },
                    if form.id.starts_with('@') {
                        "—"
                    } else {
                        tr(l, Key::SaveFull)
                    }
                ),
                format!("{}  {}", tr(l, Key::SavePath), form.path.text),
                format!(
                    "{}  [{}]",
                    tr(l, Key::SaveTimestamps),
                    if form.timestamps { "x" } else { " " }
                ),
                format!(
                    "[ {} ]",
                    tr(
                        l,
                        if form.exists {
                            Key::SaveOverwrite
                        } else {
                            Key::SaveSave
                        }
                    )
                ),
                format!("[ {} ]", tr(l, Key::CommonCancel)),
            ];
            for (i, text) in choices.into_iter().enumerate() {
                let r = row(i as u16 + 2);
                let mut widget = Paragraph::new(text);
                if form.field == i {
                    widget = widget.reversed();
                    if i == 1 {
                        let pos = (form.path.width() + tr(l, Key::SavePath).width() + 2) as u16;
                        let scroll = pos.saturating_sub(r.width - 1);
                        widget = widget.scroll((0, scroll));
                        f.set_cursor_position((r.x + pos - scroll, r.y));
                    }
                }
                hits.register(r, HitTarget::SaveLogField(i));
                f.render_widget(widget, r)
            }
            f.render_widget(Line::from(tr(l, Key::SaveHint)).centered(), row(9));
        }

        Modal::Confirm { request, cancel } => {
            let (title, text) = prompt(s, request.as_ref());
            let area = popup(f, hits, &title, 80, 11);
            let [body, buttons, hint] =
                Layout::vertical([Min(1), Length(2), Length(1)]).areas(area);
            f.render_widget(Paragraph::new(text).wrap(Wrap { trim: true }), body);
            let mut x = buttons.x + buttons.width / 2 - 17;
            for (i, label) in [title.as_str(), tr(l, Key::CommonCancel)]
                .iter()
                .enumerate()
            {
                let rect = Rect::new(x, buttons.y, 16, 1);
                let text = Line::from(format!("[ {label} ]")).centered();
                f.render_widget(
                    if *cancel == (i == 1) {
                        text.reversed()
                    } else {
                        text
                    },
                    rect,
                );
                hits.register(rect, HitTarget::DialogButton(i));
                x += 18;
            }
            f.render_widget(
                Line::from(tr(l, Key::DialogHint)).centered().dark_gray(),
                hint,
            )
        }
        Modal::History {
            offset: start,
            filter,
        } => {
            let filtered: Vec<_> = s.ops.history.iter().filter(|e| filter.matches(e)).collect();
            let filter_name = tr(l, filter.label());
            let title = format!("{} [{}]", tr(l, Key::HistoryTitle), filter_name);
            let area = popup(f, hits, &title, 80, filtered.len().min(500) as u16 + 5);
            let [body, hint] = Layout::vertical([Min(1), Length(1)]).areas(area);
            let mut lines: Vec<_> = filtered
                .iter()
                .skip((*start).min(filtered.len().saturating_sub(body.height as usize)))
                .map(|entry| Line::from(entry.display(l)))
                .collect();
            if lines.is_empty() {
                lines.push(Line::from(tr(l, Key::HistoryEmpty)))
            }
            f.render_widget(Paragraph::new(lines), body);
            let hint_text = format!(
                "{}  ·  {}",
                tr(l, Key::ScrollHint),
                trf(l, Key::HistFilterKey, &[("name", filter_name)])
            );
            f.render_widget(Line::from(hint_text).centered().dark_gray(), hint)
        }
        Modal::Jobs { index, offset } => {
            let r = f.area();
            let area = popup(
                f,
                hits,
                tr(l, Key::JobTitle),
                r.width * 9 / 10,
                r.height * 9 / 10,
            );
            let [list, output, hint] =
                Layout::vertical([Percentage(40), Min(1), Length(1)]).areas(area);
            let skip = (index + 1).saturating_sub(list.height as usize);
            for (i, j) in s
                .ops
                .jobs
                .iter()
                .enumerate()
                .skip(skip)
                .take(list.height as usize)
            {
                let (icon, key) = match j.status {
                    Status::Running => (s.ops.spinner(), Key::JobRunning),
                    Status::Succeeded => ("✔", Key::JobOk),
                    Status::Cancelled => ("–", Key::JobCancelled),
                    Status::Failed(_) => ("✖", Key::JobFailed),
                };
                let dur = j
                    .duration
                    .unwrap_or_else(|| (s.now - j.started).num_milliseconds() as f64 / 1000.);
                let text = Line::from(format!(
                    " {icon} {}  {}  {}  {}  {:.1}s",
                    j.started.format("%H:%M:%S"),
                    tr(l, j.req.op.key()),
                    j.req.name,
                    tr(l, key),
                    dur
                ));
                let row = Rect::new(list.x, list.y + (i - skip) as u16, list.width, 1);
                f.render_widget(if i == *index { text.reversed() } else { text }, row);
                hits.register(row, HitTarget::JobRow(i));
            }
            if let Some(job) = s.ops.jobs.get(*index) {
                let block = Block::new().borders(ratatui::widgets::Borders::TOP);
                let inner = block.inner(output);
                f.render_widget(block, output);
                let start = job
                    .output
                    .len()
                    .saturating_sub(inner.height as usize + offset);
                let lines: Vec<_> = job
                    .output
                    .iter()
                    .skip(start)
                    .map(|(line, err)| {
                        if *err {
                            Line::from(line.as_str()).yellow()
                        } else {
                            Line::from(line.as_str())
                        }
                    })
                    .collect();
                f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
            } else {
                f.render_widget(Line::from(tr(l, Key::JobEmpty)), list)
            }
            f.render_widget(Line::from(tr(l, Key::JobHint)).centered().dark_gray(), hint)
        }
        Modal::EditError { text, scroll, .. } => {
            let area = popup(f, hits, tr(l, Key::EditInvalid), 76, 18);
            let [body, hint] = Layout::vertical([Min(0), Length(1)]).areas(area);
            let lines: Vec<_> = text
                .lines()
                .skip(*scroll)
                .map(|line| Line::from(line.to_owned()).red())
                .collect();
            f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), body);
            f.render_widget(
                Line::from(tr(l, Key::EditInvalidKeys))
                    .centered()
                    .dark_gray(),
                hint,
            );
        }
        Modal::Deploy {
            req,
            file,
            diff,
            no_changes,
            reveal,
            scroll,
        } => {
            let title = trf(l, Key::DeployTitle, &[("name", &req.name), ("file", file)]);
            let area = popup(f, hits, &title, 76, 20);
            let [body, hint] = Layout::vertical([Min(0), Length(1)]).areas(area);
            let mask = s.config.security.mask_env && !*reveal;
            let patterns = &s.config.security.mask_patterns;
            let lines: Vec<Line<'static>> = if *no_changes {
                vec![Line::from(tr(l, Key::EditNoChanges)).dark_gray()]
            } else if let Some(items) = diff {
                use crate::diff::DiffLine;
                items
                    .iter()
                    .skip(*scroll)
                    .map(|item| match item {
                        DiffLine::Same(text) => {
                            let shown = if mask {
                                crate::diff::mask_line(text, patterns)
                            } else {
                                text.clone()
                            };
                            Line::from(format!("  {shown}"))
                        }
                        DiffLine::Add(text) => {
                            let shown = if mask {
                                crate::diff::mask_line(text, patterns)
                            } else {
                                text.clone()
                            };
                            Line::from(format!("+ {shown}")).green()
                        }
                        DiffLine::Del(text) => {
                            let shown = if mask {
                                crate::diff::mask_line(text, patterns)
                            } else {
                                text.clone()
                            };
                            Line::from(format!("- {shown}")).red()
                        }
                        DiffLine::Skip(n) => Line::from(format!("⋯ {n}")).dark_gray(),
                    })
                    .collect()
            } else {
                vec![Line::from(tr(l, Key::DiffTooLarge)).yellow()]
            };
            f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), body);
            f.render_widget(
                Line::from(tr(l, Key::DeployKeys)).centered().dark_gray(),
                hint,
            );
        }
        Modal::Roots {
            index,
            add,
            confirm_remove,
        } => {
            let area = popup(f, hits, tr(l, Key::RootsTitle), 72, 16);
            let [list, prompt_area, hint] =
                Layout::vertical([Min(0), Length(2), Length(1)]).areas(area);
            let roots = &s.config.general.stack_roots;
            if roots.is_empty() {
                f.render_widget(Line::from(tr(l, Key::CommonNone)).dark_gray(), list);
            } else {
                let skip = index.saturating_sub(list.height.saturating_sub(1) as usize);
                for (i, root) in roots
                    .iter()
                    .enumerate()
                    .skip(skip)
                    .take(list.height as usize)
                {
                    let r = Rect::new(list.x, list.y + (i - skip) as u16, list.width, 1);
                    let line = Line::from(format!(
                        " {} {}",
                        if i == *index { "▶" } else { " " },
                        root.display()
                    ));
                    f.render_widget(if i == *index { line.reversed() } else { line }, r);
                }
            }
            if let Some(edit) = add {
                let prefix = format!("{}: ", tr(l, Key::RootAdd));
                let col = (prefix.width() + edit.width()) as u16;
                let scroll = col.saturating_sub(prompt_area.width.saturating_sub(1));
                f.set_cursor_position((prompt_area.x + col - scroll, prompt_area.y));
                f.render_widget(
                    Paragraph::new(format!("{prefix}{}", edit.text))
                        .scroll((0, scroll))
                        .yellow(),
                    prompt_area,
                );
            } else if *confirm_remove && let Some(path) = roots.get(*index) {
                let ask = trf(
                    l,
                    Key::RootRemoveAsk,
                    &[("path", &path.display().to_string())],
                );
                f.render_widget(
                    Paragraph::new(format!("{ask}  {}", tr(l, Key::AcceptTask)))
                        .wrap(Wrap { trim: true })
                        .yellow(),
                    prompt_area,
                );
            }
            f.render_widget(
                Line::from(tr(l, Key::RootsKeys)).centered().dark_gray(),
                hint,
            );
        }
        Modal::UpdatePrompt {
            tag,
            is_switch,
            cancel,
            installing,
        } => {
            let title = tr(
                l,
                if *is_switch {
                    Key::UpdateSwitchTitle
                } else {
                    Key::UpdateAvailableTitle
                },
            );
            let area = popup(f, hits, title, 72, 10);
            let [body, buttons, hint] =
                Layout::vertical([Min(1), Length(1), Length(1)]).areas(area);
            let text = if *installing {
                trf(l, Key::UpdateDownloading, &[("tag", tag)])
            } else {
                trf(
                    l,
                    if *is_switch {
                        Key::UpdateSwitchBody
                    } else {
                        Key::UpdatePromptBody
                    },
                    &[("tag", tag), ("cur", crate::update::CURRENT_VERSION)],
                )
            };
            f.render_widget(Paragraph::new(text).wrap(Wrap { trim: true }), body);
            if !*installing {
                for (i, k) in [Key::UpdateNow, Key::UpdateLater].into_iter().enumerate() {
                    let r = Rect::new(area.x + 6 + i as u16 * 30, buttons.y, 26, 1);
                    let label = Line::from(format!("[ {} ]", tr(l, k))).centered();
                    f.render_widget(
                        if *cancel == (i == 1) {
                            label.reversed()
                        } else {
                            label
                        },
                        r,
                    );
                    hits.register(r, HitTarget::DialogButton(i));
                }
                f.render_widget(
                    Line::from(tr(l, Key::AcceptTask)).centered().dark_gray(),
                    hint,
                );
            }
        }
        Modal::ComposePrompt { cancel, installing } => {
            let area = popup(f, hits, tr(l, Key::ComposeMissingTitle), 72, 10);
            let [body, buttons, hint] =
                Layout::vertical([Min(1), Length(1), Length(1)]).areas(area);
            let text = tr(
                l,
                if *installing {
                    Key::ComposeInstalling
                } else {
                    Key::ComposeMissingBody
                },
            );
            f.render_widget(Paragraph::new(text).wrap(Wrap { trim: true }), body);
            if !*installing {
                for (i, k) in [Key::ComposeInstallNow, Key::UpdateLater]
                    .into_iter()
                    .enumerate()
                {
                    let r = Rect::new(area.x + 6 + i as u16 * 30, buttons.y, 26, 1);
                    let label = Line::from(format!("[ {} ]", tr(l, k))).centered();
                    f.render_widget(
                        if *cancel == (i == 1) {
                            label.reversed()
                        } else {
                            label
                        },
                        r,
                    );
                    hits.register(r, HitTarget::DialogButton(i));
                }
                f.render_widget(
                    Line::from(tr(l, Key::AcceptTask)).centered().dark_gray(),
                    hint,
                );
            }
        }
        Modal::Versions {
            loading,
            releases,
            index,
            error,
        } => {
            let title = trf(
                l,
                Key::VersionsTitle,
                &[("cur", crate::update::CURRENT_VERSION)],
            );
            let area = popup(f, hits, &title, 72, 18);
            let [body, hint] = Layout::vertical([Min(1), Length(1)]).areas(area);
            if *loading {
                f.render_widget(Line::from(tr(l, Key::VersionsLoading)), body);
            } else if let Some(err) = error {
                f.render_widget(
                    Paragraph::new(err.as_str()).wrap(Wrap { trim: true }).red(),
                    body,
                );
            } else if releases.is_empty() {
                f.render_widget(Line::from(tr(l, Key::VersionsEmpty)).dark_gray(), body);
            } else {
                let cur_tag = format!("v{}", crate::update::CURRENT_VERSION);
                let skip = index.saturating_sub(body.height.saturating_sub(1) as usize);
                for (i, rel) in releases
                    .iter()
                    .enumerate()
                    .skip(skip)
                    .take(body.height as usize)
                {
                    let r = Rect::new(body.x, body.y + (i - skip) as u16, body.width, 1);
                    let date = rel.published_at.get(..10).unwrap_or("");
                    let badge = if rel.tag_name == cur_tag {
                        format!(" ({})", tr(l, Key::VersionsCurrent))
                    } else {
                        String::new()
                    };
                    let line = Line::from(format!(
                        " {} {:<14} {:<12}{badge}",
                        if i == *index { "▶" } else { " " },
                        rel.tag_name,
                        date
                    ));
                    f.render_widget(if i == *index { line.reversed() } else { line }, r);
                    hits.register(r, HitTarget::JobRow(i));
                }
            }
            f.render_widget(
                Line::from(tr(l, Key::VersionsHint)).centered().dark_gray(),
                hint,
            );
        }
    }
}

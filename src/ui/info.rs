use super::*;
use crate::{
    app::{detail::Tab, tree::TreeSel},
    docker::{ContainerState, ProjectKey},
    text::{column, plain},
};
use ratatui::text::Line;
fn masked(key: &str, patterns: &[String]) -> bool {
    let key = key.to_uppercase();
    patterns.iter().any(|p| key.contains(&p.to_uppercase()))
}
fn section(label: &str) -> Line<'static> {
    Line::from(format!("── {label} ──")).cyan().bold()
}
pub fn lines(s: &AppState, row: &TreeSel, width: usize) -> Vec<Line<'static>> {
    let l = s.config.general.language;
    let label = |k| tr(l, k);
    let field = |k, v: &str| Line::from(format!("{}  {}", column(label(k), 16), plain(v)));
    let error = |e: &crate::docker::DockerError| {
        vec![Line::from(trf(l, Key::InfoError, &[("err", &plain(&e.to_string()))])).red()]
    };
    let loading = || vec![Line::from(label(Key::InfoLoading))];
    let mut out = vec![];
    match row {
        TreeSel::Project(k) => {
            let Some(p) = s.tree.project(k) else {
                return out;
            };
            if s.detail.tab == Tab::Yaml {
                let Some(files) = &s.detail.yaml else {
                    return loading();
                };
                for file in files {
                    let path = file.path.display().to_string();
                    out.push(section(&path));
                    match &file.content {
                        Ok((lines, cut)) => {
                            out.extend(
                                lines
                                    .iter()
                                    .enumerate()
                                    .map(|(i, line)| Line::from(format!("{:>5}  {line}", i + 1))),
                            );
                            if *cut {
                                out.push(Line::from(label(Key::YamlTruncated)).yellow())
                            }
                        }
                        Err(e) => out.push(
                            Line::from(trf(
                                l,
                                Key::YamlReadError,
                                &[("path", &path), ("err", &e.to_string())],
                            ))
                            .red(),
                        ),
                    }
                }
                if out.is_empty() {
                    out.push(Line::from(label(Key::CommonNone)))
                }
                return out;
            }
            if k != &ProjectKey::Standalone {
                if let Some(dir) = &p.working_dir {
                    out.push(field(Key::ProjWorkdir, &dir.display().to_string()))
                }
                out.push(section(label(Key::ProjFiles)));
                for path in &p.config_files {
                    let line = path.display().to_string();
                    out.push(if p.missing.contains(path) {
                        Line::from(format!("{line}  {}", label(Key::ProjMissing))).red()
                    } else {
                        Line::from(line)
                    })
                }
                out.push(match s.request(crate::jobs::Op::Up) {
                    Ok(_) => Line::from(label(Key::ProjComposeOk)).green(),
                    Err(reason) => {
                        Line::from(trf(l, Key::ProjComposeUnavailable, &[("reason", &reason)]))
                            .yellow()
                    }
                })
            }
            out.push(section(label(Key::ProjServices)));
            for id in &p.containers {
                let c = &s.tree.items[id];
                let service = c.compose.as_ref().map_or("", |m| m.service.as_str());
                let (cpu, mem) = detail::values(
                    s.tree
                        .stats
                        .get(id)
                        .map(|h| (h.latest.cpu_pct, h.latest.mem_used)),
                );
                let w = width.saturating_sub(33);
                out.push(Line::from(format!(
                    "{} {} {} {cpu:>7} {mem:>10}",
                    column(service, w / 3),
                    column(&c.name, w - w / 3),
                    column(&c.status_text, 12)
                )))
            }
        }
        TreeSel::Container(id) => {
            let c = &s.tree.items[id];
            if s.detail.tab == Tab::Procs {
                if c.state != ContainerState::Running {
                    return vec![Line::from(label(Key::ProcsNotRunning))];
                }
                let table = match &s.detail.top {
                    Some(Ok(t)) => t,
                    Some(Err(e)) => return error(e),
                    None => return loading(),
                };
                let widths: Vec<_> = table
                    .titles
                    .iter()
                    .enumerate()
                    .map(|(i, t)| {
                        table
                            .rows
                            .iter()
                            .filter_map(|r| r.get(i))
                            .map(|v| v.width())
                            .fold(t.width(), usize::max)
                            .min(22)
                            + 1
                    })
                    .collect();
                for (i, r) in std::iter::once(&table.titles)
                    .chain(&table.rows)
                    .enumerate()
                {
                    let mut row = String::new();
                    for (j, item) in r.iter().enumerate() {
                        if j + 1 == r.len() {
                            row.push_str(&plain(item))
                        } else {
                            row.push_str(&column(
                                &plain(item),
                                widths.get(j).copied().unwrap_or(12),
                            ))
                        }
                    }
                    out.push(if i == 0 {
                        Line::from(row).cyan().bold()
                    } else {
                        Line::from(row)
                    });
                }
                return out;
            }
            let Some((_, result)) = s.detail.cache.iter().find(|(key, _)| key == id) else {
                return loading();
            };
            let d = match result {
                Ok(d) => d,
                Err(e) => return error(e),
            };
            out.extend([
                field(Key::InfoName, &d.name),
                field(Key::InfoImage, &d.image),
                field(Key::InfoStatus, &c.status_text),
                field(Key::InfoId, id),
                field(Key::InfoCreated, &d.created),
                field(Key::InfoStarted, d.started_at.as_deref().unwrap_or("-")),
            ]);
            if c.state != ContainerState::Running {
                out.push(field(
                    Key::InfoFinished,
                    d.finished_at.as_deref().unwrap_or("-"),
                ));
                if let Some(code) = d.exit_code {
                    out.push(field(Key::InfoExit, &code.to_string()))
                }
                if d.oom_killed {
                    out.push(Line::from(label(Key::InfoOom)).red())
                }
            }
            if let Some(meta) = &c.compose {
                out.push(field(
                    Key::InfoProject,
                    &format!("{} / {}", meta.project, meta.service),
                ))
            }
            out.push(field(
                Key::InfoRestart,
                &format!("{} ({})", d.restart_policy, d.restart_count),
            ));
            out.push(field(
                Key::InfoCommand,
                &format!("{} {}", d.entrypoint.join(" "), d.cmd.join(" ")),
            ));
            out.push(field(Key::InfoWorkdir, &d.working_dir));
            out.push(field(Key::InfoUser, &d.user));
            out.push(section(label(Key::InfoPorts)));
            for port in &d.ports {
                let public = port.public.map_or_else(String::new, |n| {
                    format!("{}:{n}→", port.ip.as_deref().unwrap_or_default())
                });
                out.push(Line::from(format!(
                    "{public}{}/{}",
                    port.private, port.proto
                )))
            }
            out.push(section(label(Key::InfoMounts)));
            for m in &d.mounts {
                out.push(Line::from(plain(&format!(
                    "{}  {} → {}  {} {}",
                    m.kind,
                    m.source,
                    m.destination,
                    m.mode,
                    if m.rw { "rw" } else { "ro" }
                ))))
            }
            out.push(section(label(Key::InfoNetworks)));
            for n in &d.networks {
                out.push(Line::from(plain(&format!(
                    "{}  {}  {}  {}  {}",
                    n.name,
                    n.ip,
                    n.gateway,
                    n.mac,
                    n.aliases.join(", ")
                ))))
            }
            let hide = s.config.security.mask_env != s.detail.reveal;
            out.push(section(&format!(
                "{} {}",
                label(Key::InfoEnv),
                label(if hide {
                    Key::InfoEnvHint
                } else {
                    Key::InfoHide
                })
            )));
            for (k, v) in &d.env {
                let value = if hide && masked(k, &s.config.security.mask_patterns) {
                    "••••••"
                } else {
                    v
                };
                out.push(Line::from(plain(&format!("{k}={value}"))))
            }
            out.push(section(&format!(
                "{} {}",
                label(Key::InfoLabels),
                label(if s.detail.labels {
                    Key::InfoCollapse
                } else {
                    Key::InfoLabelsHint
                })
            )));
            if s.detail.labels {
                for (k, v) in &d.labels {
                    out.push(Line::from(plain(&format!("{k}={v}"))))
                }
            }
        }
    }
    out
}
#[test]
fn masking() {
    let patterns = vec!["Pass".into()];
    assert!(masked("db_password", &patterns));
    assert!(!masked("DB_HOST", &patterns))
}

#[test]
fn connection_secrets_are_masked_by_default() {
    let patterns = crate::config::Config::default().security.mask_patterns;
    for key in [
        "database_url",
        "REDIS_URL",
        "MONGODB_URI",
        "CONNECTION_STRING",
        "SENTRY_DSN",
        "AUTHORIZATION",
    ] {
        assert!(masked(key, &patterns));
    }
    assert!(!masked("PORT", &patterns));
}

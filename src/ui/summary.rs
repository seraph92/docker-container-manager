use super::*;
use crate::docker::{ContainerState, ProjectKey};
pub fn summary(s: &AppState, width: usize) -> String {
    let lang = s.config.general.language;
    let projects = s
        .tree
        .projects
        .iter()
        .filter(|p| p.key != ProjectKey::Standalone)
        .count();
    let running = s
        .tree
        .items
        .values()
        .filter(|c| c.state == ContainerState::Running)
        .count();
    let base = format!(
        " dcm  {} │ {} │ {}",
        trf(lang, Key::SumEngine, &[("ver", &s.engine.version)]),
        trf(lang, Key::SumProjects, &[("n", &projects.to_string())]),
        trf(
            lang,
            Key::SumRunning,
            &[
                ("r", &running.to_string()),
                ("t", &s.tree.items.len().to_string())
            ]
        )
    );
    let (cpu, mem) = detail::values(s.tree.totals(s.tree.items.keys()));
    let full = format!(
        "{base} │ {} │ {}",
        trf(
            lang,
            Key::SumCpu,
            &[("pct", &cpu), ("cores", &s.engine.ncpu.to_string())]
        ),
        trf(
            lang,
            Key::SumMem,
            &[
                ("used", &mem),
                ("total", &crate::text::fmt_bytes(s.engine.mem_total))
            ]
        )
    );
    if full.width() <= width {
        full
    } else {
        format!(
            "{base} │ {} {cpu} │ {} {mem}",
            tr(lang, Key::ListColCpu),
            tr(lang, Key::ListColMem)
        )
    }
}

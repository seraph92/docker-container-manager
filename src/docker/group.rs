use super::*;
use std::{collections::BTreeMap, path::Path};

pub trait PathCheck {
    fn exists(&self, path: &Path) -> bool;
}
pub struct Local;
impl PathCheck for Local {
    fn exists(&self, p: &Path) -> bool {
        p.exists()
    }
}
pub fn group(
    containers: &[ContainerInfo],
    ghosts: &[ProjectInfo],
    fs: &dyn PathCheck,
) -> Vec<ProjectInfo> {
    let mut groups = BTreeMap::new();
    for c in containers {
        let key = c.compose.as_ref().map_or(ProjectKey::Standalone, |m| {
            ProjectKey::Compose(m.project.clone())
        });
        groups.entry(key).or_insert_with(Vec::new).push(c);
    }
    let mut projects = BTreeMap::new();
    for (key, mut members) in groups {
        members.sort_by_key(|c| {
            (
                c.compose.as_ref().map(|m| (&m.service, m.container_number)),
                &c.name,
            )
        });
        let meta = members
            .iter()
            .filter_map(|c| c.compose.as_ref().map(|m| (c.created, m)))
            .max_by_key(|(created, m)| (!m.oneoff, *created))
            .map(|(_, m)| m);
        let working_dir = meta.and_then(|m| m.working_dir.clone());
        let config_files = meta.map(|m| m.config_files.clone()).unwrap_or_default();
        projects.insert(
            key.clone(),
            ProjectInfo {
                key,
                working_dir,
                config_files,
                files_ok: false,
                missing: vec![],
                ghost: false,
                containers: members.iter().map(|c| c.id.clone()).collect(),
            },
        );
    }
    for g in ghosts {
        if g.working_dir.is_some() && g.key != ProjectKey::Standalone {
            projects
                .entry(g.key.clone())
                .or_insert_with(|| ProjectInfo {
                    ghost: true,
                    containers: vec![],
                    ..g.clone()
                });
        }
    }
    for p in projects.values_mut() {
        p.missing = p
            .working_dir
            .iter()
            .chain(p.config_files.iter())
            .filter(|p| !fs.exists(p))
            .cloned()
            .collect();
        p.files_ok = p.working_dir.is_some() && p.missing.is_empty();
    }
    projects.into_values().collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    struct Paths;
    impl PathCheck for Paths {
        fn exists(&self, p: &Path) -> bool {
            p != Path::new("/missing")
        }
    }
    #[test]
    fn prefer_regular_and_merge_ghost() {
        let c = |id: &str, oneoff, created, dir: &str| ContainerInfo {
            id: id.into(),
            name: id.into(),
            image: String::new(),
            state: ContainerState::Running,
            status_text: String::new(),
            health: Health::None,
            created,
            ports: vec![],
            tty: None,
            compose: Some(ComposeMeta {
                project: "test".into(),
                service: id.into(),
                working_dir: Some(dir.into()),
                config_files: vec!["/a".into(), "/missing".into()],
                container_number: None,
                oneoff,
            }),
        };
        let items = [
            c("z", true, 3, "/run"),
            c("b", false, 1, "/old"),
            c("a", false, 2, "/new"),
        ];
        let p = group(&items, &[], &Paths);
        assert_eq!(p[0].containers, ["a", "b", "z"]);
        assert!(!p[0].files_ok);
        assert_eq!(p[0].working_dir.as_deref(), Some(Path::new("/new")));
        let gone = group(&[], &p, &Paths);
        assert!(gone[0].ghost && gone[0].containers.is_empty());
        assert_eq!(group(&items, &gone, &Paths), p);
        assert_eq!(
            group(&items[..1], &[], &Paths)[0].working_dir.as_deref(),
            Some(Path::new("/run"))
        );
    }
}

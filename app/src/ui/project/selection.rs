use std::collections::HashSet;
use std::path::Path;

use crate::engine::{Map, Project};

pub struct Selection {
    pub project: Project,
    /// `None` enquanto carrega.
    pub maps: Option<Vec<Map>>,
    pub chosen: HashSet<String>,
    pub fresh: bool,
}

/// `None` se não há mapa escolhido.
pub fn convert_args(selection: &Selection, base: &Path, briefing_only: bool) -> Option<Vec<String>> {
    let maps = selection.maps.as_ref()?;
    let chosen: Vec<_> = maps.iter().filter(|map| selection.chosen.contains(&map.id)).collect();
    if chosen.is_empty() {
        return None;
    }
    let mut args = vec!["convert".to_string(), selection.project.id.clone()];
    args.extend(["--base".to_string(), base.display().to_string()]);
    if chosen.len() < maps.len() {
        args.extend(chosen.into_iter().flat_map(|map| ["--map".to_string(), map.id.clone()]));
    }
    if briefing_only {
        args.push("--briefing-only".into());
    } else if selection.fresh {
        args.push("--fresh".into());
    }
    Some(args)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn selection(chosen: &[&str]) -> Selection {
        let map = |id: &str| Map { id: id.into(), title: id.into() };
        Selection {
            project: Project { id: "p".into(), title: "P".into(), lab: "L".into() },
            maps: Some(vec![map("a"), map("b")]),
            chosen: chosen.iter().map(|id| id.to_string()).collect(),
            fresh: true,
        }
    }

    #[test]
    fn builds_the_cli_arguments() {
        let args = |chosen: &[&str], briefing| {
            convert_args(&selection(chosen), Path::new("/x y"), briefing).map(|args| args.join(" "))
        };
        assert_eq!(args(&["a", "b"], false).unwrap(), "convert p --base /x y --fresh");
        assert_eq!(args(&["b"], true).unwrap(), "convert p --base /x y --map b --briefing-only");
        assert_eq!(args(&[], false), None);
    }
}

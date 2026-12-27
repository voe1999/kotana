use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use regex::Regex;

use crate::deployment::{manifests, nearest};
use crate::source::Project;

static IMPORT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?m)^[ \t]*(?:@\w+(?:\([^)\n]*\))?[ \t]+)*(?:(?:public|package|internal|fileprivate|private)[ \t]+)?import[ \t]+(?:(?:typealias|struct|class|enum|protocol|let|var|func)[ \t]+)?(\w+)",
    )
    .expect("static regex")
});

const TARGET_DIRECTORIES: &[&str] = &["Sources", "Tests"];

#[derive(Default)]
struct Module {
    name: Option<String>,
    imports: BTreeSet<String>,
}

pub(crate) struct SwiftModules {
    packages: BTreeSet<String>,
    projects: BTreeMap<String, ()>,
    modules: BTreeMap<String, Module>,
}

impl SwiftModules {
    pub(crate) fn read(project: &Project, paths: &[String]) -> SwiftModules {
        let manifests = manifests(project, paths);
        let projects: BTreeMap<String, ()> = manifests
            .iter()
            .filter_map(|manifest| manifest.directory())
            .map(|directory| (directory, ()))
            .collect();
        let packages = manifests
            .iter()
            .filter(|manifest| manifest.describes_a_package())
            .map(|manifest| parent(&manifest.path).to_string())
            .collect();
        let mut modules = SwiftModules {
            packages,
            projects,
            modules: BTreeMap::new(),
        };
        for path in paths.iter().filter(|path| path.ends_with(".swift")) {
            let Ok(text) = std::fs::read_to_string(project.root.join(path)) else {
                continue;
            };
            let (directory, name) = modules.module_of(path);
            let module = modules.modules.entry(directory).or_default();
            module.name = name;
            module
                .imports
                .extend(IMPORT.captures_iter(&text).map(|capture| capture[1].to_string()));
        }
        modules
    }

    fn module_of(&self, path: &str) -> (String, Option<String>) {
        let components: Vec<&str> = path.split('/').collect();
        let target = (0..components.len().saturating_sub(2)).rev().find(|index| {
            TARGET_DIRECTORIES.contains(&components[*index]) && self.packages.contains(&components[..*index].join("/"))
        });
        match target {
            Some(index) => {
                let name = (components[index] == "Sources").then(|| components[index + 1].to_string());
                (components[..=index + 1].join("/"), name)
            }
            None => (nearest(&self.projects, path).unwrap_or_default().to_string(), None),
        }
    }

    pub(crate) fn importing(&self, list: &[String]) -> BTreeSet<String> {
        let mut by_name: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for (directory, module) in &self.modules {
            if let Some(name) = &module.name {
                by_name.entry(name).or_default().push(directory);
            }
        }
        let mut pending: Vec<&str> = self
            .modules
            .iter()
            .filter(|(_, module)| list.iter().any(|wanted| module.imports.contains(wanted)))
            .map(|(directory, _)| directory.as_str())
            .collect();
        let mut governed = BTreeSet::new();
        while let Some(directory) = pending.pop() {
            if !governed.insert(directory.to_string()) {
                continue;
            }
            for imported in &self.modules[directory].imports {
                pending.extend(by_name.get(imported.as_str()).into_iter().flatten());
            }
        }
        governed
    }

    pub(crate) fn holds(&self, governed: &BTreeSet<String>, path: &str) -> bool {
        governed.contains(&self.module_of(path).0)
    }
}

fn parent(path: &str) -> &str {
    path.rfind('/').map_or("", |slash| &path[..slash])
}

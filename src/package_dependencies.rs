use std::collections::{BTreeMap, BTreeSet};

use regex::Regex;
use serde_json::Value;

use crate::deployment::nearest;
use crate::source::Project;
use crate::swift_modules::SwiftModules;

const RUNTIME_SECTIONS: &[&str] = &["dependencies", "peerDependencies", "optionalDependencies"];
const DEVELOPMENT_SECTION: &str = "devDependencies";

struct Package {
    name: Option<String>,
    declared: BTreeSet<String>,
    runtime: BTreeSet<String>,
}

pub(crate) struct PackageDependencies {
    packages: BTreeMap<String, Package>,
    governed: BTreeMap<Vec<String>, (BTreeSet<String>, Regex)>,
    swift: SwiftModules,
    swift_governed: BTreeMap<Vec<String>, BTreeSet<String>>,
}

impl PackageDependencies {
    pub(crate) fn read<'list>(
        project: &Project,
        paths: &[String],
        lists: impl Iterator<Item = &'list Vec<String>>,
    ) -> PackageDependencies {
        let packages: BTreeMap<String, Package> = paths
            .iter()
            .filter_map(|path| {
                let directory = match path.strip_suffix("package.json")? {
                    "" => "",
                    parent => parent.strip_suffix('/')?,
                };
                let text = std::fs::read_to_string(project.root.join(path)).ok()?;
                Some((directory.to_string(), read_package(&text)?))
            })
            .collect();
        let mut dependencies = PackageDependencies {
            packages,
            governed: BTreeMap::new(),
            swift: SwiftModules::read(project, paths),
            swift_governed: BTreeMap::new(),
        };
        for list in lists {
            if !dependencies.governed.contains_key(list) {
                let governed = dependencies.reached_from(list);
                dependencies.governed.insert(list.clone(), (governed, import_of(list)));
                let importing = dependencies.swift.importing(list);
                dependencies.swift_governed.insert(list.clone(), importing);
            }
        }
        dependencies
    }

    fn reached_from(&self, list: &[String]) -> BTreeSet<String> {
        let by_name: BTreeMap<&str, &str> = self
            .packages
            .iter()
            .filter_map(|(directory, package)| Some((package.name.as_deref()?, directory.as_str())))
            .collect();
        let mut pending: Vec<&str> = self
            .packages
            .iter()
            .filter(|(_, package)| list.iter().any(|wanted| package.declared.contains(wanted)))
            .map(|(directory, _)| directory.as_str())
            .collect();
        let mut governed = BTreeSet::new();
        while let Some(directory) = pending.pop() {
            if !governed.insert(directory.to_string()) {
                continue;
            }
            pending.extend(
                self.packages[directory]
                    .runtime
                    .iter()
                    .filter_map(|name| by_name.get(name.as_str()).copied()),
            );
        }
        governed
    }

    pub(crate) fn governs(&self, path: &str, text: &str, list: &[String]) -> bool {
        if path.ends_with(".swift") {
            return self
                .swift_governed
                .get(list)
                .is_some_and(|governed| self.swift.holds(governed, path));
        }
        let Some((governed, import)) = self.governed.get(list) else {
            return false;
        };
        nearest(&self.packages, path).is_some_and(|directory| governed.contains(directory)) || import.is_match(text)
    }
}

fn read_package(text: &str) -> Option<Package> {
    let package = serde_json::from_str::<Value>(text).ok()?;
    let names_in = |section: &str| package[section].as_object().map(|declared| declared.keys().cloned());
    let runtime: Vec<_> = RUNTIME_SECTIONS
        .iter()
        .filter_map(|section| names_in(section))
        .collect();
    let development = names_in(DEVELOPMENT_SECTION);
    let name = package["name"].as_str().map(str::to_string);
    if name.is_none() && runtime.is_empty() && development.is_none() {
        return None;
    }
    let runtime: BTreeSet<String> = runtime.into_iter().flatten().collect();
    let declared = runtime
        .iter()
        .cloned()
        .chain(development.into_iter().flatten())
        .collect();
    Some(Package {
        name,
        declared,
        runtime,
    })
}

fn import_of(list: &[String]) -> Regex {
    let names: Vec<String> = list.iter().map(|name| regex::escape(name)).collect();
    Regex::new(&format!(
        r#"(?:\bfrom|\bimport|\brequire\s*\()\s*['"](?:{})(?:/[^'"]*)?['"]"#,
        names.join("|")
    ))
    .expect("escaped package names")
}

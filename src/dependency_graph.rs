use std::collections::{BTreeMap, BTreeSet};
use std::process::Command;

use regex::Regex;
use serde_json::Value;

use crate::imports::{Guard, imports};
use crate::rule::{DevDependencies, Rule, TypeReferences, UnitSettings};
use crate::rust_modules::module_references;
use crate::script_aliases::{ScriptAliases, normalize};
use crate::source::{Project, SourceFile, SyntaxNode, line_of};

pub(crate) struct Unit {
    pub name: String,
    pub directory: String,
    pub manifest: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum EdgeKind {
    Regular,
    Development,
    Conditional,
}

pub(crate) struct Dependency {
    pub from: String,
    pub to: String,
    pub path: String,
    pub line: usize,
    pub kind: EdgeKind,
    pub through_type: Option<String>,
}

impl Dependency {
    pub(crate) fn target(&self) -> String {
        match &self.through_type {
            Some(name) => format!("`{}` (type `{name}`)", self.to),
            None => format!("`{}`", self.to),
        }
    }
}

#[derive(Default)]
pub(crate) struct DependencyGraph {
    pub units: Vec<Unit>,
    pub dependencies: Vec<Dependency>,
    pub package_graph: BTreeMap<String, BTreeSet<String>>,
    pub development_graph: BTreeMap<String, BTreeSet<String>>,
    pub notes: Vec<String>,
}

struct Scan<'scan> {
    project: &'scan Project,
    paths: Vec<&'scan String>,
    layers: &'scan UnitSettings,
}

pub(crate) fn dependency_graph(
    rule: &Rule,
    layers: &UnitSettings,
    project: &Project,
    paths: &[String],
) -> DependencyGraph {
    let paths: Vec<&String> = paths
        .iter()
        .filter(|path| !rule.exclude.is_match(path.as_str()))
        .collect();
    let scan = Scan { project, paths, layers };
    let paths = &scan.paths;
    let mut graph = DependencyGraph::default();
    load_cargo(&scan, &mut graph);
    load_swift_units(paths, &mut graph);
    load_npm_units(&scan, &mut graph);
    load_imports(&scan, &mut graph);
    if !layers.path_units.is_empty() {
        load_rust_modules(&scan, &mut graph);
    }
    if layers.type_references == TypeReferences::Include {
        load_type_references(&scan, &mut graph);
    }
    for unit in layers
        .path_units
        .iter()
        .filter(|unit| !paths.iter().any(|path| unit.globs.is_match(path.as_str())))
    {
        let hint = if unit.pattern.contains('*') {
            String::new()
        } else {
            format!("; a directory needs `{}/**`", unit.pattern.trim_end_matches('/'))
        };
        graph.notes.push(format!(
            "unit `{}` = \"{}\" matches no files{hint}, so it checks nothing",
            unit.name, unit.pattern
        ));
    }
    graph
}

fn load_cargo(scan: &Scan, graph: &mut DependencyGraph) {
    let Scan { project, paths, layers } = scan;
    let development = layers.dev_dependencies;
    let mut manifests: Vec<&String> = paths
        .iter()
        .copied()
        .filter(|path| path.as_str() == "Cargo.toml" || path.ends_with("/Cargo.toml"))
        .collect();
    manifests.sort_by_key(|path| path.matches('/').count());
    let mut covered_roots: Vec<String> = Vec::new();
    let mut member_manifests: BTreeSet<String> = BTreeSet::new();
    for manifest in manifests {
        if member_manifests.contains(manifest.as_str()) {
            continue;
        }
        let directory = manifest.trim_end_matches("Cargo.toml").trim_end_matches('/');
        let inside_loaded_workspace = covered_roots
            .iter()
            .any(|root| root.is_empty() || directory == root || directory.starts_with(&format!("{root}/")));
        if inside_loaded_workspace && !declares_workspace(project, manifest) {
            continue;
        }
        let Some(metadata) = cargo_metadata(project, manifest) else {
            graph.notes.push(format!("cargo metadata failed for {manifest}"));
            continue;
        };
        if let Some(root) = metadata["workspace_root"]
            .as_str()
            .and_then(|root| project.relative(std::path::Path::new(root)))
        {
            covered_roots.push(root);
        } else {
            covered_roots.push(directory.to_string());
        }
        member_manifests.extend(read_cargo_metadata(project, &metadata, development, graph));
    }
}

fn declares_workspace(project: &Project, manifest: &str) -> bool {
    std::fs::read_to_string(project.root.join(manifest))
        .ok()
        .and_then(|text| text.parse::<toml::Table>().ok())
        .is_some_and(|table| table.contains_key("workspace"))
}

fn cargo_metadata(project: &Project, manifest: &str) -> Option<Value> {
    let run = |extra: &[&str]| {
        Command::new("cargo")
            .args(["metadata", "--format-version", "1", "--manifest-path"])
            .arg(project.root.join(manifest))
            .args(extra)
            .output()
            .ok()
            .filter(|output| output.status.success())
            .and_then(|output| serde_json::from_slice::<Value>(&output.stdout).ok())
    };
    run(&["--offline"]).or_else(|| run(&[])).or_else(|| run(&["--no-deps"]))
}

fn read_cargo_metadata(
    project: &Project,
    metadata: &Value,
    development: DevDependencies,
    graph: &mut DependencyGraph,
) -> Vec<String> {
    let mut manifests = Vec::new();
    let empty = Vec::new();
    let packages = metadata["packages"].as_array().unwrap_or(&empty);
    let members: BTreeSet<&str> = metadata["workspace_members"]
        .as_array()
        .unwrap_or(&empty)
        .iter()
        .filter_map(Value::as_str)
        .collect();
    let names_by_id: BTreeMap<&str, &str> = packages
        .iter()
        .filter_map(|package| Some((package["id"].as_str()?, package["name"].as_str()?)))
        .collect();
    for package in packages
        .iter()
        .filter(|package| package["id"].as_str().is_some_and(|id| members.contains(id)))
    {
        let name = package["name"].as_str().unwrap_or_default().to_string();
        let manifest = package["manifest_path"]
            .as_str()
            .and_then(|path| project.relative(std::path::Path::new(path)))
            .unwrap_or_default();
        let manifest_text = std::fs::read_to_string(project.root.join(&manifest)).unwrap_or_default();
        for dependency in package["dependencies"].as_array().unwrap_or(&empty) {
            let kind = dependency["kind"].as_str();
            let is_development = kind == Some("dev");
            if is_development && development == DevDependencies::Ignore {
                continue;
            }
            let dependency_name = dependency["name"].as_str().unwrap_or_default().to_string();
            graph.dependencies.push(Dependency {
                from: name.clone(),
                to: dependency_name.clone(),
                line: manifest_line(&manifest_text, &dependency_name),
                path: manifest.clone(),
                kind: if is_development {
                    EdgeKind::Development
                } else {
                    EdgeKind::Regular
                },
                through_type: None,
            });
        }
        let directory = manifest
            .trim_end_matches("Cargo.toml")
            .trim_end_matches('/')
            .to_string();
        manifests.push(manifest.clone());
        graph.units.push(Unit {
            name,
            directory,
            manifest: Some(manifest),
        });
    }
    for node in metadata["resolve"]["nodes"].as_array().unwrap_or(&empty) {
        let Some(from) = node["id"].as_str().and_then(|id| names_by_id.get(id)) else {
            continue;
        };
        graph.package_graph.entry(from.to_string()).or_default();
        for dependency in node["deps"].as_array().unwrap_or(&empty) {
            let Some(to) = dependency["pkg"].as_str().and_then(|id| names_by_id.get(id)) else {
                continue;
            };
            let kinds = dependency["dep_kinds"].as_array().unwrap_or(&empty);
            let built_by_dependents = kinds.iter().any(|kind| kind["kind"].as_str() != Some("dev"));
            let target = if built_by_dependents {
                &mut graph.package_graph
            } else if development == DevDependencies::Include {
                &mut graph.development_graph
            } else {
                continue;
            };
            target.entry(from.to_string()).or_default().insert(to.to_string());
        }
    }
    manifests
}

fn manifest_line(manifest_text: &str, dependency: &str) -> usize {
    let pattern = Regex::new(&format!(r#"^\s*"?{}"?\s*[=.]"#, regex::escape(dependency))).expect("escaped regex");
    manifest_text
        .lines()
        .position(|line| pattern.is_match(line))
        .map_or(0, |index| index + 1)
}

fn load_swift_units(paths: &[&String], graph: &mut DependencyGraph) {
    let mut seen = BTreeSet::new();
    for path in paths.iter().filter(|path| path.ends_with(".swift")) {
        let components: Vec<&str> = path.split('/').collect();
        let Some(index) = components.iter().position(|component| *component == "Sources") else {
            continue;
        };
        let Some(module) = components.get(index + 1).filter(|_| index + 2 < components.len()) else {
            continue;
        };
        let directory = components[..=index + 1].join("/");
        if seen.insert(directory.clone()) {
            graph.units.push(Unit {
                name: module.to_string(),
                directory,
                manifest: None,
            });
        }
    }
}

fn load_npm_units(scan: &Scan, graph: &mut DependencyGraph) {
    let Scan { project, paths, .. } = scan;
    for manifest in paths
        .iter()
        .filter(|path| path.as_str() == "package.json" || path.ends_with("/package.json"))
    {
        let Ok(text) = std::fs::read_to_string(project.root.join(manifest.as_str())) else {
            continue;
        };
        let Ok(package) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        let Some(name) = package["name"].as_str() else { continue };
        graph.units.push(Unit {
            name: name.to_string(),
            directory: manifest
                .trim_end_matches("package.json")
                .trim_end_matches('/')
                .to_string(),
            manifest: Some(manifest.to_string()),
        });
    }
}

fn unit_of(path: &str, layers: &UnitSettings, graph: &DependencyGraph) -> Option<String> {
    if let Some(unit) = layers.path_units.iter().find(|unit| unit.globs.is_match(path)) {
        return Some(unit.name.clone());
    }
    graph
        .units
        .iter()
        .filter(|unit| unit.directory.is_empty() || path.starts_with(&format!("{}/", unit.directory)))
        .max_by_key(|unit| unit.directory.len())
        .map(|unit| unit.name.clone())
}

fn load_imports(scan: &Scan, graph: &mut DependencyGraph) {
    let Scan { project, paths, layers } = scan;
    let files: BTreeSet<&str> = paths.iter().map(|path| path.as_str()).collect();
    let aliases = ScriptAliases::load(&files, |path| project.read(path).map(|file| file.text));
    let mut found = Vec::new();
    for path in paths {
        let Some(file) = project.read(path) else { continue };
        let Some(language) = file
            .language
            .filter(|language| *language != ast_grep_language::SupportLang::Rust)
        else {
            continue;
        };
        let Some(from) = unit_of(path, layers, graph) else {
            continue;
        };
        let Some(tree) = file.parse() else { continue };
        for import in imports(&tree, language) {
            let target = if language == ast_grep_language::SupportLang::Swift {
                Some(import.target.clone())
            } else {
                script_target(&file, &import.target, &aliases, layers, graph)
            };
            if let Some(to) = target.filter(|to| *to != from) {
                found.push(Dependency {
                    from: from.clone(),
                    to,
                    path: path.to_string(),
                    line: import.line,
                    kind: match import.guard {
                        Guard::Always => EdgeKind::Regular,
                        Guard::Conditional => EdgeKind::Conditional,
                    },
                    through_type: None,
                });
            }
        }
    }
    record(graph, found);
}

fn load_rust_modules(scan: &Scan, graph: &mut DependencyGraph) {
    let Scan { project, paths, layers } = scan;
    let files: BTreeSet<&str> = paths.iter().map(|path| path.as_str()).collect();
    let mut found = Vec::new();
    for path in paths.iter().filter(|path| path.ends_with(".rs")) {
        let Some(from) = unit_of(path, layers, graph) else {
            continue;
        };
        let Some(file) = project.read(path) else { continue };
        let Some(tree) = file.parse() else { continue };
        for reference in module_references(path, &tree, &files) {
            if let Some(to) = unit_of(&reference.target, layers, graph).filter(|to| *to != from) {
                found.push(Dependency {
                    from: from.clone(),
                    to,
                    path: path.to_string(),
                    line: reference.line,
                    kind: EdgeKind::Regular,
                    through_type: None,
                });
            }
        }
    }
    record(graph, found);
}

fn record(graph: &mut DependencyGraph, found: Vec<Dependency>) {
    for dependency in &found {
        graph
            .package_graph
            .entry(dependency.from.clone())
            .or_default()
            .insert(dependency.to.clone());
    }
    graph.dependencies.extend(found);
}

struct TypeUses {
    path: String,
    unit: String,
    first_lines: BTreeMap<String, usize>,
}

fn load_type_references(scan: &Scan, graph: &mut DependencyGraph) {
    let Scan { project, paths, layers } = scan;
    let mut owners: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut uses: Vec<TypeUses> = Vec::new();
    for path in paths.iter().filter(|path| path.ends_with(".swift")) {
        let Some(unit) = unit_of(path, layers, graph) else {
            continue;
        };
        let Some(file) = project.read(path) else { continue };
        let Some(tree) = file.parse() else { continue };
        let root = tree.root();
        for declaration in root.children() {
            if let Some(name) = top_level_type_name(&declaration) {
                owners.entry(name).or_default().insert(unit.clone());
            }
        }
        let mut first_lines: BTreeMap<String, usize> = BTreeMap::new();
        for node in root.dfs() {
            if let Some(name) = referenced_type_name(&node) {
                first_lines.entry(name).or_insert_with(|| line_of(&node));
            }
        }
        uses.push(TypeUses {
            path: path.to_string(),
            unit,
            first_lines,
        });
    }
    let mut found: Vec<Dependency> = Vec::new();
    for file in uses {
        for (name, line) in file.first_lines {
            let Some(units) = owners.get(&name) else { continue };
            if units.contains(&file.unit) {
                continue;
            }
            for owner in units {
                found.push(Dependency {
                    from: file.unit.clone(),
                    to: owner.clone(),
                    path: file.path.clone(),
                    line,
                    kind: EdgeKind::Regular,
                    through_type: Some(name.clone()),
                });
            }
        }
    }
    record(graph, found);
}

fn top_level_type_name(node: &SyntaxNode) -> Option<String> {
    let declares_type = match node.kind().as_ref() {
        "class_declaration" => !node.children().any(|child| child.kind() == "extension"),
        "protocol_declaration" | "typealias_declaration" => true,
        _ => false,
    };
    declares_type
        .then(|| node.field("name"))
        .flatten()
        .map(|name| name.text().to_string())
}

fn referenced_type_name(node: &SyntaxNode) -> Option<String> {
    let kind = node.kind();
    let is_reference = kind == "type_identifier"
        || kind == "simple_identifier" && node.parent().is_none_or(|parent| parent.kind() != "navigation_suffix");
    if !is_reference {
        return None;
    }
    let name = node.text().to_string();
    if !name.starts_with(|first: char| first.is_uppercase()) {
        return None;
    }
    if node.ancestors().any(|ancestor| ancestor.kind() == "import_declaration") {
        return None;
    }
    Some(name)
}

fn script_target(
    file: &SourceFile,
    specifier: &str,
    aliases: &ScriptAliases,
    layers: &UnitSettings,
    graph: &DependencyGraph,
) -> Option<String> {
    if specifier.starts_with('.') {
        let directory = file.path.rsplit_once('/').map_or("", |(directory, _)| directory);
        let resolved = normalize(&format!("{directory}/{specifier}"));
        return unit_of(&resolved, layers, graph);
    }
    if let Some(resolved) = aliases.resolve(&file.path, specifier) {
        return unit_of(&resolved, layers, graph);
    }
    let specifier = specifier.strip_prefix("node:").unwrap_or(specifier);
    let mut segments = specifier.split('/');
    let first = segments.next()?;
    if first.starts_with('@') {
        Some(format!("{first}/{}", segments.next().unwrap_or_default()))
    } else {
        Some(first.to_string())
    }
}

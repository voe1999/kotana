use std::collections::{BTreeMap, BTreeSet};

use globset::GlobSet;

use crate::imports::{Guard, imports};
use crate::manifests::{load_cargo, load_npm_units};
use crate::rule::{Rule, TypeReferences, UnitSettings};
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

pub(crate) struct Scan<'scan> {
    pub project: &'scan Project,
    pub paths: Vec<&'scan String>,
    pub layers: &'scan UnitSettings,
    pub include: Option<&'scan GlobSet>,
}

impl Scan<'_> {
    pub(crate) fn reads_edges_of(&self, path: &str) -> bool {
        self.include.is_none_or(|include| include.is_match(path))
    }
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
    let scan = Scan {
        project,
        paths,
        layers,
        include: rule.include.as_ref(),
    };
    let paths = &scan.paths;
    let mut graph = DependencyGraph::default();
    load_units(&scan, &mut graph);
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

pub(crate) fn discovered_units(
    rule: &Rule,
    layers: &UnitSettings,
    project: &Project,
    paths: &[String],
) -> DependencyGraph {
    let scan = Scan {
        project,
        paths: paths
            .iter()
            .filter(|path| !rule.exclude.is_match(path.as_str()))
            .collect(),
        layers,
        include: rule.include.as_ref(),
    };
    let mut graph = DependencyGraph::default();
    load_units(&scan, &mut graph);
    graph
}

fn load_units(scan: &Scan, graph: &mut DependencyGraph) {
    load_cargo(scan, graph);
    load_swift_units(&scan.paths, graph);
    load_npm_units(scan, graph);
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

pub(crate) fn unit_of(path: &str, layers: &UnitSettings, graph: &DependencyGraph) -> Option<String> {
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
    let Scan {
        project, paths, layers, ..
    } = scan;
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
    record(scan, graph, found);
}

fn load_rust_modules(scan: &Scan, graph: &mut DependencyGraph) {
    let Scan {
        project, paths, layers, ..
    } = scan;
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
    record(scan, graph, found);
}

pub(crate) fn record(scan: &Scan, graph: &mut DependencyGraph, mut found: Vec<Dependency>) {
    found.retain(|dependency| scan.reads_edges_of(&dependency.path));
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
    let Scan {
        project, paths, layers, ..
    } = scan;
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
    record(scan, graph, found);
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

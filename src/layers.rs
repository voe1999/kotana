use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::dependency_graph::{Dependency, DependencyGraph, EdgeKind, dependency_graph};
use crate::finding::Finding;
use crate::rule::{
    Check, ConditionalImports, DevDependencies, ForbidCheck, ForbiddenModules, LayersCheck, Rule, Siblings,
    UnitSettings, Unlisted,
};
use crate::source::Project;

pub(crate) fn check_dependencies(rule: &Rule, project: &Project, paths: &[String]) -> Vec<Finding> {
    match &rule.check {
        Check::Layers(layers) => {
            let graph = dependency_graph(rule, &layers.units, project, paths);
            judge_layers(rule, layers, &graph)
        }
        Check::Forbid(forbid) => {
            let graph = dependency_graph(rule, &forbid.units, project, paths);
            judge_forbid(rule, forbid, &graph)
        }
        _ => Vec::new(),
    }
}

fn finding_at(rule: &Rule, path: &str, line: usize, message: String) -> Finding {
    Finding {
        rule: rule.id.clone(),
        path: path.to_string(),
        line,
        message,
        excerpt: String::new(),
    }
}

fn unit_names<'graph>(units: &'graph UnitSettings, graph: &'graph DependencyGraph) -> BTreeSet<&'graph str> {
    graph
        .units
        .iter()
        .map(|unit| unit.name.as_str())
        .chain(units.path_units.iter().map(|unit| unit.name.as_str()))
        .collect()
}

fn graph_notes(rule: &Rule, graph: &DependencyGraph, unit_names: &BTreeSet<&str>) -> Vec<Finding> {
    let mut findings: Vec<Finding> = graph
        .notes
        .iter()
        .map(|note| finding_at(rule, &rule.source_path, 0, note.clone()))
        .collect();
    if unit_names.is_empty() {
        findings.push(finding_at(
            rule,
            &rule.source_path,
            0,
            "found no units (Cargo crates, Swift `Sources/<Module>` targets, package.json packages or `units`); the rule checks nothing".to_string(),
        ));
    }
    findings
}

fn counts(dependency: &Dependency, development: DevDependencies) -> bool {
    dependency.kind != EdgeKind::Development || development == DevDependencies::Include
}

fn judge_layers(rule: &Rule, layers: &LayersCheck, graph: &DependencyGraph) -> Vec<Finding> {
    let finding = |path: &str, line: usize, message: String| finding_at(rule, path, line, message);
    let unit_names = unit_names(&layers.units, graph);
    let mut findings = graph_notes(rule, graph, &unit_names);
    if unit_names.is_empty() {
        return findings;
    }
    let declared: BTreeSet<&str> = layers
        .order
        .iter()
        .flatten()
        .map(String::as_str)
        .chain(layers.may_use.keys().map(String::as_str))
        .chain(layers.may_use.values().flatten().map(String::as_str))
        .collect();
    let layer_of: BTreeMap<&str, usize> = layers
        .order
        .iter()
        .enumerate()
        .flat_map(|(index, names)| names.iter().map(move |name| (name.as_str(), index)))
        .collect();
    for name in declared.iter().filter(|name| !unit_names.contains(*name)) {
        let known: Vec<&str> = unit_names.iter().copied().take(30).collect();
        findings.push(finding(
            &rule.source_path,
            0,
            format!(
                "the order names `{name}`, but no unit has that name. Units found: {}",
                known.join(", ")
            ),
        ));
    }
    if layers.unlisted == Unlisted::Error {
        let linked: BTreeSet<&str> = graph
            .dependencies
            .iter()
            .filter(|dependency| counts(dependency, layers.units.dev_dependencies))
            .filter(|dependency| {
                dependency.from != dependency.to
                    && unit_names.contains(dependency.from.as_str())
                    && unit_names.contains(dependency.to.as_str())
            })
            .flat_map(|dependency| [dependency.from.as_str(), dependency.to.as_str()])
            .collect();
        let mut reported = BTreeSet::new();
        for unit in graph
            .units
            .iter()
            .filter(|unit| !declared.contains(unit.name.as_str()) && linked.contains(unit.name.as_str()))
        {
            if reported.insert(unit.name.clone()) {
                let location = unit.manifest.clone().unwrap_or_else(|| unit.directory.clone());
                findings.push(finding(
                    &location,
                    0,
                    format!(
                        "`{}` is not in any layer; add it to the order or `may_use` in {}",
                        unit.name, rule.source_path
                    ),
                ));
            }
        }
    }
    for dependency in &graph.dependencies {
        if counts(dependency, layers.units.dev_dependencies) {
            findings.extend(layer_violations(rule, layers, &layer_of, &unit_names, dependency));
        }
    }
    findings
}

fn layer_violations(
    rule: &Rule,
    layers: &LayersCheck,
    layer_of: &BTreeMap<&str, usize>,
    unit_names: &BTreeSet<&str>,
    dependency: &Dependency,
) -> Vec<Finding> {
    let finding = |path: &str, line: usize, message: String| finding_at(rule, path, line, message);
    let mut findings = Vec::new();
    if let (Some(&from), Some(&to)) = (
        layer_of.get(dependency.from.as_str()),
        layer_of.get(dependency.to.as_str()),
    ) {
        if to > from {
            findings.push(finding(
                &dependency.path,
                dependency.line,
                format!(
                    "`{}` depends on {}, which sits in a higher layer. {}",
                    dependency.from,
                    dependency.target(),
                    rule.message
                ),
            ));
        } else if to == from && layers.siblings == Siblings::Forbidden && dependency.from != dependency.to {
            findings.push(finding(
                &dependency.path,
                dependency.line,
                format!(
                    "`{}` depends on {} in the same layer. {}",
                    dependency.from,
                    dependency.target(),
                    rule.message
                ),
            ));
        }
    }
    if let Some(allowed) = layers.may_use.get(&dependency.from)
        && unit_names.contains(dependency.to.as_str())
        && !allowed.contains(&dependency.to)
    {
        findings.push(finding(
            &dependency.path,
            dependency.line,
            format!(
                "`{}` may use only {}, not {}. {}",
                dependency.from,
                if allowed.is_empty() {
                    "no other unit".to_string()
                } else {
                    allowed
                        .iter()
                        .map(|name| format!("`{name}`"))
                        .collect::<Vec<_>>()
                        .join(", ")
                },
                dependency.target(),
                rule.message
            ),
        ));
    }
    findings
}

fn judge_forbid(rule: &Rule, forbid: &ForbidCheck, graph: &DependencyGraph) -> Vec<Finding> {
    let finding = |path: &str, line: usize, message: String| finding_at(rule, path, line, message);
    let unit_names = unit_names(&forbid.units, graph);
    let mut findings = graph_notes(rule, graph, &unit_names);
    if unit_names.is_empty() {
        return findings;
    }
    if !unit_names.iter().any(|name| forbid.from.matches(name)) {
        let known: Vec<&str> = unit_names.iter().copied().take(30).collect();
        findings.push(finding(
            &rule.source_path,
            0,
            format!("`from` matches no unit. Units found: {}", known.join(", ")),
        ));
    }
    for dependency in graph
        .dependencies
        .iter()
        .filter(|dependency| counts(dependency, forbid.units.dev_dependencies))
    {
        let guarded_and_allowed =
            dependency.kind == EdgeKind::Conditional && forbid.conditional_imports == ConditionalImports::Allowed;
        if forbid.from.matches(&dependency.from) && forbid.modules.covers(&dependency.to) && !guarded_and_allowed {
            let verdict = match forbid.modules {
                ForbiddenModules::Listed(_) => "must not depend on",
                ForbiddenModules::Unlisted(_) => "may depend only on what `only` lists, not on",
            };
            findings.push(finding(
                &dependency.path,
                dependency.line,
                format!(
                    "`{}` {verdict} {}. {}",
                    dependency.from,
                    dependency.target(),
                    rule.message
                ),
            ));
        }
    }
    if !forbid.transitive {
        return findings;
    }
    for from in unit_names.iter().filter(|name| forbid.from.matches(name)) {
        for chain in forbidden_chains(graph, from, |name| forbid.modules.covers(name)) {
            if chain.len() <= 2 {
                continue;
            }
            let location = graph
                .units
                .iter()
                .find(|unit| unit.name == *from)
                .map(|unit| unit.manifest.clone().unwrap_or_else(|| unit.directory.clone()))
                .unwrap_or_else(|| rule.source_path.clone());
            let to = chain.last().cloned().unwrap_or_default();
            findings.push(finding(
                &location,
                0,
                format!(
                    "`{from}` reaches `{to}` through {}. {}",
                    chain.join(" -> "),
                    rule.message
                ),
            ));
        }
    }
    findings
}

fn forbidden_chains(graph: &DependencyGraph, from: &str, is_forbidden: impl Fn(&str) -> bool) -> Vec<Vec<String>> {
    let mut chains = Vec::new();
    let mut previous: BTreeMap<&str, &str> = BTreeMap::new();
    let mut queue = VecDeque::from([from]);
    let mut visited = BTreeSet::from([from]);
    while let Some(current) = queue.pop_front() {
        if current != from && is_forbidden(current) {
            let mut chain = vec![current.to_string()];
            let mut cursor = current;
            while let Some(&before) = previous.get(cursor) {
                chain.push(before.to_string());
                cursor = before;
            }
            chain.reverse();
            chains.push(chain);
            continue;
        }
        let own_development = (current == from)
            .then(|| graph.development_graph.get(current))
            .flatten();
        for next in graph
            .package_graph
            .get(current)
            .into_iter()
            .chain(own_development)
            .flatten()
        {
            if visited.insert(next.as_str()) {
                previous.insert(next.as_str(), current);
                queue.push_back(next.as_str());
            }
        }
    }
    chains
}

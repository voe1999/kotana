use std::collections::{BTreeMap, BTreeSet};
use std::process::Command;

use regex::Regex;
use serde_json::Value;

use crate::dependency_graph::{Dependency, DependencyGraph, EdgeKind, Scan, Unit, record};
use crate::rule::DevDependencies;
use crate::source::Project;

pub(crate) fn load_cargo(scan: &Scan, graph: &mut DependencyGraph) {
    let Scan { project, paths, .. } = scan;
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
        member_manifests.extend(read_cargo_metadata(scan, &metadata, graph));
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

fn read_cargo_metadata(scan: &Scan, metadata: &Value, graph: &mut DependencyGraph) -> Vec<String> {
    let project = scan.project;
    let development = scan.layers.dev_dependencies;
    let mut manifests = Vec::new();
    let mut unread: BTreeSet<String> = BTreeSet::new();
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
        let declared = if scan.reads_edges_of(&manifest) {
            package["dependencies"].as_array().unwrap_or(&empty)
        } else {
            unread.insert(name.clone());
            &empty
        };
        for dependency in declared {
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
        if unread.contains(*from) {
            continue;
        }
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

pub(crate) fn load_npm_units(scan: &Scan, graph: &mut DependencyGraph) {
    let Scan {
        project, paths, layers, ..
    } = scan;
    let mut found = Vec::new();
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
        let mut sections = vec![("dependencies", EdgeKind::Regular)];
        if layers.dev_dependencies == DevDependencies::Include {
            sections.push(("devDependencies", EdgeKind::Development));
        }
        for (section, kind) in sections {
            let Some(declared) = package[section].as_object() else {
                continue;
            };
            for dependency in declared.keys().filter(|dependency| dependency.as_str() != name) {
                found.push(Dependency {
                    from: name.to_string(),
                    to: dependency.clone(),
                    path: manifest.to_string(),
                    line: package_line(&text, dependency),
                    kind,
                    through_type: None,
                });
            }
        }
        graph.units.push(Unit {
            name: name.to_string(),
            directory: manifest
                .trim_end_matches("package.json")
                .trim_end_matches('/')
                .to_string(),
            manifest: Some(manifest.to_string()),
        });
    }
    let (development, regular): (Vec<Dependency>, Vec<Dependency>) = found
        .into_iter()
        .filter(|dependency| scan.reads_edges_of(&dependency.path))
        .partition(|dependency| dependency.kind == EdgeKind::Development);
    for dependency in &development {
        graph
            .development_graph
            .entry(dependency.from.clone())
            .or_default()
            .insert(dependency.to.clone());
    }
    graph.dependencies.extend(development);
    record(scan, graph, regular);
}

fn package_line(manifest_text: &str, dependency: &str) -> usize {
    let key = format!("\"{dependency}\"");
    manifest_text
        .lines()
        .position(|line| {
            line.trim_start()
                .strip_prefix(&key)
                .is_some_and(|rest| rest.trim_start().starts_with(':'))
        })
        .map_or(0, |index| index + 1)
}

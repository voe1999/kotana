use std::collections::{BTreeMap, BTreeSet};

use ast_grep_language::SupportLang;

use crate::dependency_graph::{discovered_units, unit_of};
use crate::finding::Finding;
use crate::outline::{EntryKind, file_outline};
use crate::rule::{Rule, UniqueCheck};
use crate::source::{Project, SourceFile};

const SWIFT_DECLARATION_WORDS: &[&str] = &[
    "func",
    "class",
    "struct",
    "enum",
    "protocol",
    "actor",
    "typealias",
    "var",
    "let",
];

struct Export {
    unit: String,
    file: usize,
    line: usize,
}

pub(crate) fn check_unique(rule: &Rule, unique: &UniqueCheck, project: &Project, paths: &[String]) -> Vec<Finding> {
    let graph = discovered_units(rule, &unique.units, project, paths);
    let mut files: Vec<SourceFile> = Vec::new();
    let mut exports: BTreeMap<String, Vec<Export>> = BTreeMap::new();
    for path in paths.iter().filter(|path| rule.governs(path)) {
        let Some(unit) = unit_of(path, &unique.units, &graph) else {
            continue;
        };
        let Some(file) = project.read(path) else { continue };
        let (Some(outline), Some(language)) = (file_outline(&file), file.language) else {
            continue;
        };
        for entry in outline.entries.iter().filter(|entry| {
            entry.depth == 0
                && matches!(
                    entry.kind,
                    EntryKind::Type | EntryKind::Contract | EntryKind::Function | EntryKind::Property
                )
                && is_exported(language, &entry.signature)
                && !unique.allowed.contains(&entry.name)
        }) {
            exports.entry(entry.name.clone()).or_default().push(Export {
                unit: unit.clone(),
                file: files.len(),
                line: entry.line,
            });
        }
        files.push(file);
    }
    let mut findings = Vec::new();
    for (name, places) in &exports {
        let units: BTreeSet<&str> = places.iter().map(|place| place.unit.as_str()).collect();
        if units.len() < 2 {
            continue;
        }
        let listed: Vec<String> = places
            .iter()
            .map(|place| format!("`{}` at {}:{}", place.unit, files[place.file].path, place.line))
            .collect();
        for place in places {
            let message = format!(
                "`{name}` is exported from {} units: {}. {}",
                units.len(),
                listed.join(", "),
                rule.message
            );
            findings.push(Finding::at_line(&rule.id, &files[place.file], place.line, message));
        }
    }
    findings
}

fn is_exported(language: SupportLang, signature: &str) -> bool {
    match language {
        SupportLang::Rust => signature.starts_with("pub "),
        SupportLang::Swift => signature
            .split_whitespace()
            .take_while(|word| !SWIFT_DECLARATION_WORDS.contains(word))
            .any(|word| matches!(word, "public" | "open")),
        _ => signature.starts_with("export ") && !signature.starts_with("export default"),
    }
}

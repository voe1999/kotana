use std::collections::{BTreeMap, BTreeSet};

use ast_grep_language::SupportLang;

use crate::function_shapes::{ShapedFile, shape_signals};
use crate::outline::{EntryKind, FileOutline, SEAM_DIRECTIVE};
use crate::source::{is_test_path, language_of_path};
use crate::string_literals::{LiteralFile, literal_signals};

pub(crate) struct Signals {
    pub found: Vec<String>,
    pub seams: Vec<String>,
}

pub(crate) struct SignalLimits {
    pub max_lines: usize,
    pub max_members: usize,
}

pub(crate) struct TypeSize<'outline> {
    pub name: &'outline str,
    pub root: String,
    pub members: usize,
    pub places: Vec<TypePlace<'outline>>,
}

pub(crate) struct TypePlace<'outline> {
    pub path: &'outline str,
    pub line: usize,
    pub declares: bool,
}

pub(crate) fn type_sizes(outlines: &[FileOutline]) -> Vec<TypeSize<'_>> {
    let mut sizes: BTreeMap<(&str, String), TypeSize> = BTreeMap::new();
    for outline in outlines {
        for (index, item) in outline.entries.iter().enumerate() {
            if !matches!(item.kind, EntryKind::Type | EntryKind::Conformance) {
                continue;
            }
            let count = outline.entries[index + 1..]
                .iter()
                .take_while(|member| member.depth > item.depth)
                .filter(|member| member.depth == item.depth + 1)
                .count();
            let root = module_root(&outline.path);
            let size = sizes
                .entry((item.name.as_str(), root.clone()))
                .or_insert_with(|| TypeSize {
                    name: &item.name,
                    root,
                    members: 0,
                    places: Vec::new(),
                });
            size.members += count;
            size.places.push(TypePlace {
                path: &outline.path,
                line: item.line,
                declares: item.kind == EntryKind::Type,
            });
        }
    }
    let mut sizes: Vec<TypeSize> = sizes.into_values().collect();
    sizes.sort_by_key(|size| std::cmp::Reverse(size.members));
    sizes
}

impl TypeSize<'_> {
    pub(crate) fn files(&self) -> usize {
        self.places
            .iter()
            .map(|place| place.path)
            .collect::<BTreeSet<_>>()
            .len()
    }
}

pub(crate) fn signals(outlines: &[FileOutline], limits: &SignalLimits) -> Signals {
    let mut found: Vec<String> = outlines
        .iter()
        .filter(|outline| outline.lines > limits.max_lines)
        .map(|outline| format!("{}: {} lines (over {})", outline.path, outline.lines, limits.max_lines))
        .collect();
    let mut seams = Vec::new();
    for (signal, reason) in single_implementations(outlines) {
        match reason {
            Some("") => found.push(format!("{signal}; `kotana-allow: {SEAM_DIRECTIVE}` needs a reason")),
            Some(reason) => seams.push(format!("{signal}: {reason}")),
            None => found.push(signal),
        }
    }
    for size in type_sizes(outlines)
        .into_iter()
        .filter(|size| size.members > limits.max_members)
    {
        found.push(format!(
            "`{}` in `{}`: {} members across {} file(s) (over {})",
            size.name,
            size.root,
            size.members,
            size.files(),
            limits.max_members
        ));
    }
    let shaped: Vec<ShapedFile> = outlines
        .iter()
        .map(|outline| ShapedFile {
            path: &outline.path,
            functions: &outline.functions,
        })
        .collect();
    found.extend(shape_signals(&shaped));
    found.extend(repeated_functions(outlines));
    let literals: Vec<LiteralFile> = outlines
        .iter()
        .map(|outline| LiteralFile {
            path: &outline.path,
            literals: &outline.literals,
        })
        .collect();
    found.extend(literal_signals(&literals));
    Signals { found, seams }
}

fn single_implementations(outlines: &[FileOutline]) -> Vec<(String, Option<&str>)> {
    let mut contracts: BTreeMap<&str, &FileOutline> = BTreeMap::new();
    let mut implementers: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for outline in outlines {
        for item in &outline.entries {
            if item.kind == EntryKind::Contract {
                contracts.insert(item.name.as_str(), outline);
            }
            for contract in &item.implemented {
                implementers
                    .entry(contract.as_str())
                    .or_default()
                    .insert(item.name.as_str());
            }
        }
    }
    contracts
        .into_iter()
        .filter_map(|(contract, outline)| {
            let users = implementers.get(contract)?;
            let only = users.first().filter(|_| users.len() == 1)?;
            let signal = format!("{}: `{contract}` has one implementation (`{only}`)", outline.path);
            Some((signal, outline.seam_reasons.get(contract).map(String::as_str)))
        })
        .collect()
}

struct Definition<'outline> {
    path: &'outline str,
    line: usize,
    file_private: bool,
}

fn repeated_functions(outlines: &[FileOutline]) -> Vec<String> {
    let mut definitions: BTreeMap<(String, &str), Vec<Definition>> = BTreeMap::new();
    for outline in outlines.iter().filter(|outline| !is_test_path(&outline.path)) {
        let package = package_root(&outline.path).unwrap_or_default();
        let mut seen = BTreeSet::new();
        for item in &outline.entries {
            if item.depth > 0 || item.kind != EntryKind::Function || item.name == "main" || !seen.insert(&item.name) {
                continue;
            }
            definitions
                .entry((package.clone(), item.name.as_str()))
                .or_default()
                .push(Definition {
                    path: &outline.path,
                    line: item.line,
                    file_private: is_file_private(&outline.path, &item.signature),
                });
        }
    }
    definitions
        .into_iter()
        .filter(|(_, copies)| copies.len() > 1 && copies.iter().any(|copy| copy.file_private))
        .map(|((_, name), copies)| {
            let places: Vec<String> = copies
                .iter()
                .map(|copy| format!("{}:{}", copy.path, copy.line))
                .collect();
            format!("`{name}` is defined in {} files: {}", copies.len(), places.join(", "))
        })
        .collect()
}

fn is_file_private(path: &str, signature: &str) -> bool {
    match language_of_path(path) {
        Some(SupportLang::Rust) => !signature.starts_with("pub"),
        Some(SupportLang::Swift) => signature
            .split_whitespace()
            .take_while(|word| *word != "func")
            .any(|word| matches!(word, "private" | "fileprivate")),
        _ => !signature.starts_with("export"),
    }
}

fn package_root(path: &str) -> Option<String> {
    let components: Vec<&str> = path.split('/').collect();
    if let Some(index) = components.iter().position(|component| *component == "Sources")
        && index + 2 < components.len()
    {
        return Some(components[..=index + 1].join("/"));
    }
    let index = components.iter().rposition(|component| *component == "src")?;
    Some(components[..index].join("/"))
}

fn module_root(path: &str) -> String {
    package_root(path).unwrap_or_else(|| {
        let components: Vec<&str> = path.split('/').collect();
        components[..components.len().saturating_sub(1)].join("/")
    })
}

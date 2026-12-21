use std::collections::BTreeSet;

use crate::source::{SyntaxNode, SyntaxTree, line_of};

pub(crate) struct ModuleReference {
    pub target: String,
    pub line: usize,
}

struct CrateSource {
    root: String,
    module: Vec<String>,
}

fn crate_source(path: &str, files: &BTreeSet<&str>) -> Option<CrateSource> {
    let mut directory = path;
    while let Some((parent, _)) = directory.rsplit_once('/') {
        directory = parent;
        let manifest = format!("{directory}/Cargo.toml");
        if files.contains(manifest.as_str()) {
            return source_below(path, &format!("{directory}/src"));
        }
    }
    files
        .contains("Cargo.toml")
        .then(|| source_below(path, "src"))
        .flatten()
}

fn source_below(path: &str, root: &str) -> Option<CrateSource> {
    let relative = path.strip_prefix(&format!("{root}/"))?.strip_suffix(".rs")?;
    if relative.starts_with("bin/") {
        return None;
    }
    let mut module: Vec<String> = relative.split('/').map(str::to_string).collect();
    if module.last().is_some_and(|last| last == "mod") || matches!(relative, "lib" | "main") {
        module.pop();
    }
    Some(CrateSource {
        root: root.to_string(),
        module,
    })
}

pub(crate) fn module_references(path: &str, tree: &SyntaxTree, files: &BTreeSet<&str>) -> Vec<ModuleReference> {
    let Some(source) = crate_source(path, files) else {
        return Vec::new();
    };
    let mut references = Vec::new();
    for node in tree.root().dfs() {
        let paths = match node.kind().as_ref() {
            "use_declaration" => node
                .field("argument")
                .map(|argument| use_paths(&argument, &[]))
                .unwrap_or_default(),
            "scoped_identifier" | "scoped_type_identifier" if is_outermost_path(&node) => {
                vec![path_segments(&node.text())]
            }
            _ => continue,
        };
        let module = enclosing_module(&source.module, &node);
        for segments in paths {
            if let Some(target) = resolve(&segments, &module, &source.root, files) {
                references.push(ModuleReference {
                    target,
                    line: line_of(&node),
                });
            }
        }
    }
    references
}

fn is_outermost_path(node: &SyntaxNode) -> bool {
    let inside = |kind: &str| matches!(kind, "scoped_identifier" | "scoped_type_identifier" | "use_declaration");
    !node.ancestors().any(|ancestor| inside(ancestor.kind().as_ref()))
}

fn path_segments(text: &str) -> Vec<String> {
    text.split("::")
        .map(str::trim)
        .take_while(|segment| !segment.starts_with('<'))
        .map(|segment| segment.split('<').next().unwrap_or(segment).trim().to_string())
        .filter(|segment| !segment.is_empty())
        .collect()
}

fn use_paths(node: &SyntaxNode, prefix: &[String]) -> Vec<Vec<String>> {
    let joined = |more: Vec<String>| prefix.iter().cloned().chain(more).collect::<Vec<_>>();
    match node.kind().as_ref() {
        "scoped_use_list" => {
            let inner = joined(
                node.field("path")
                    .map(|path| path_segments(&path.text()))
                    .unwrap_or_default(),
            );
            node.field("list")
                .map(|list| use_paths(&list, &inner))
                .unwrap_or_default()
        }
        "use_list" => node
            .children()
            .filter(|child| child.is_named())
            .flat_map(|child| use_paths(&child, prefix))
            .collect(),
        "use_as_clause" => node
            .field("path")
            .map(|path| use_paths(&path, prefix))
            .unwrap_or_default(),
        "use_wildcard" => vec![joined(path_segments(node.text().trim_end_matches('*')))],
        _ => vec![joined(path_segments(&node.text()))],
    }
}

fn enclosing_module(file_module: &[String], node: &SyntaxNode) -> Vec<String> {
    let mut inline: Vec<String> = node
        .ancestors()
        .filter(|ancestor| ancestor.kind() == "mod_item")
        .filter_map(|ancestor| ancestor.field("name").map(|name| name.text().to_string()))
        .collect();
    inline.reverse();
    file_module.iter().cloned().chain(inline).collect()
}

fn resolve(segments: &[String], module: &[String], root: &str, files: &BTreeSet<&str>) -> Option<String> {
    let (mut base, rest, shortest) = match segments.first().map(String::as_str) {
        Some("crate") => (Vec::new(), &segments[1..], 1),
        Some("self") => (module.to_vec(), &segments[1..], 1),
        Some("super") => {
            let climbs = segments.iter().take_while(|segment| *segment == "super").count();
            let kept = module.len().checked_sub(climbs)?;
            (module[..kept].to_vec(), &segments[climbs..], 1)
        }
        Some(_) => (module.to_vec(), segments, module.len() + 1),
        None => return None,
    };
    base.extend(rest.iter().cloned());
    (shortest.max(1)..=base.len()).rev().find_map(|length| {
        let stem = format!("{root}/{}", base[..length].join("/"));
        [format!("{stem}.rs"), format!("{stem}/mod.rs")]
            .into_iter()
            .find(|candidate| files.contains(candidate.as_str()))
    })
}

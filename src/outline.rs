use std::collections::BTreeMap;

use ast_grep_language::SupportLang;

use crate::finding::AllowDirectives;
use crate::function_shapes::{FunctionShape, function_shapes, held_function};
use crate::source::{SourceFile, SyntaxNode, SyntaxTree, collapse_whitespace, line_of};
use crate::string_literals::{StringLiteral, string_literals};

const SIGNATURE_LIMIT: usize = 180;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum EntryKind {
    Type,
    Contract,
    Conformance,
    Function,
    Property,
    Module,
}

pub(crate) struct OutlineEntry {
    pub depth: usize,
    pub line: usize,
    pub kind: EntryKind,
    pub name: String,
    pub signature: String,
    pub implemented: Vec<String>,
}

pub(crate) fn outline(tree: &SyntaxTree, language: SupportLang) -> Vec<OutlineEntry> {
    let mut entries = Vec::new();
    let root = tree.root();
    match language {
        SupportLang::Rust => rust_items(&root, 0, &mut entries),
        SupportLang::Swift => swift_items(&root, 0, &mut entries),
        _ => script_items(&root, 0, &mut entries),
    }
    entries
}

fn signature(node: &SyntaxNode, cut_fields: &[&str], cut_kinds: &[&str]) -> String {
    let cut = cut_fields
        .iter()
        .filter_map(|field| node.field(field))
        .chain(
            node.children()
                .filter(|child| cut_kinds.contains(&child.kind().as_ref())),
        )
        .map(|child| child.range().start)
        .min()
        .unwrap_or(node.range().end);
    head_text(node, cut)
}

fn head_text(node: &SyntaxNode, cut: usize) -> String {
    head_eliding(node, cut, None)
}

fn head_eliding(node: &SyntaxNode, cut: usize, shape: Option<&SyntaxNode>) -> String {
    let start = node.range().start;
    let text = node.text();
    let end = cut.saturating_sub(start).min(text.len());
    let mut skips: Vec<(usize, usize, &str)> = node
        .dfs()
        .filter(|child| child.kind().contains("comment"))
        .map(|comment| (comment.range().start, comment.range().end, ""))
        .chain(shape.map(|shape| (shape.range().start, shape.range().end, "{…}")))
        .map(|(from, to, replacement)| (from - start, (to - start).min(end), replacement))
        .collect();
    skips.sort_unstable();
    let mut head = String::new();
    let mut copied = 0;
    for (from, to, replacement) in skips {
        if from < copied || from >= end {
            continue;
        }
        head.push_str(&text[copied..from]);
        head.push_str(replacement);
        copied = to;
    }
    head.push_str(&text[copied.min(end)..end]);
    let mut collapsed = collapse_whitespace(head.trim_end_matches([';', '{', '=', ' ', '\n']));
    if collapsed.chars().count() > SIGNATURE_LIMIT {
        collapsed = collapsed.chars().take(SIGNATURE_LIMIT).collect::<String>() + "…";
    }
    collapsed
}

fn entry(node: &SyntaxNode, depth: usize, kind: EntryKind, name: String, signature: String) -> OutlineEntry {
    OutlineEntry {
        depth,
        line: line_of(node),
        kind,
        name,
        signature,
        implemented: Vec::new(),
    }
}

fn last_segment(text: &str) -> String {
    let without_generics = text.split('<').next().unwrap_or(text);
    without_generics
        .rsplit("::")
        .next()
        .unwrap_or(without_generics)
        .rsplit('.')
        .next()
        .unwrap_or(without_generics)
        .trim()
        .to_string()
}

fn text_of(node: Option<SyntaxNode>) -> String {
    node.map(|node| node.text().to_string()).unwrap_or_default()
}

fn rust_items(parent: &SyntaxNode, depth: usize, entries: &mut Vec<OutlineEntry>) {
    for node in parent.children() {
        let kind = node.kind();
        let name = text_of(node.field("name"));
        match kind.as_ref() {
            "struct_item" | "enum_item" | "union_item" | "type_item" => {
                entries.push(entry(
                    &node,
                    depth,
                    EntryKind::Type,
                    name,
                    signature(&node, &["body"], &["where_clause"]),
                ));
            }
            "trait_item" => {
                entries.push(entry(
                    &node,
                    depth,
                    EntryKind::Contract,
                    name,
                    signature(&node, &["body"], &[]),
                ));
                if let Some(body) = node.field("body") {
                    rust_items(&body, depth + 1, entries);
                }
            }
            "impl_item" => {
                let implemented_type = last_segment(&text_of(node.field("type")));
                let mut item = entry(
                    &node,
                    depth,
                    EntryKind::Conformance,
                    implemented_type,
                    signature(&node, &["body"], &["where_clause"]),
                );
                if let Some(contract) = node.field("trait") {
                    item.implemented.push(last_segment(&contract.text()));
                }
                entries.push(item);
                if let Some(body) = node.field("body") {
                    rust_items(&body, depth + 1, entries);
                }
            }
            "function_item" | "function_signature_item" => {
                entries.push(entry(
                    &node,
                    depth,
                    EntryKind::Function,
                    name,
                    signature(&node, &["body"], &["where_clause"]),
                ));
            }
            "mod_item" => {
                entries.push(entry(
                    &node,
                    depth,
                    EntryKind::Module,
                    name,
                    signature(&node, &["body"], &[]),
                ));
                if let Some(body) = node.field("body") {
                    rust_items(&body, depth + 1, entries);
                }
            }
            "const_item" | "static_item" | "macro_definition" => {
                entries.push(entry(
                    &node,
                    depth,
                    EntryKind::Property,
                    name,
                    signature(&node, &["value"], &["macro_rule"]),
                ));
            }
            _ => {}
        }
    }
}

fn swift_items(parent: &SyntaxNode, depth: usize, entries: &mut Vec<OutlineEntry>) {
    for node in parent.children() {
        match node.kind().as_ref() {
            "class_declaration" | "protocol_declaration" => {
                let is_extension = node.children().any(|child| child.kind() == "extension");
                let kind = if node.kind() == "protocol_declaration" {
                    EntryKind::Contract
                } else if is_extension {
                    EntryKind::Conformance
                } else {
                    EntryKind::Type
                };
                let name = last_segment(&text_of(node.field("name")));
                let mut item = entry(
                    &node,
                    depth,
                    kind,
                    name,
                    signature(&node, &["body"], &["type_constraints"]),
                );
                item.implemented = node
                    .children()
                    .filter(|child| child.kind() == "inheritance_specifier")
                    .map(|child| last_segment(&child.text()))
                    .collect();
                entries.push(item);
                if let Some(body) = node.field("body") {
                    swift_items(&body, depth + 1, entries);
                }
            }
            "function_declaration" | "protocol_function_declaration" | "init_declaration" | "subscript_declaration" => {
                let name = text_of(node.field("name"));
                entries.push(entry(
                    &node,
                    depth,
                    EntryKind::Function,
                    name,
                    signature(&node, &["body"], &["computed_property"]),
                ));
            }
            "property_declaration" | "protocol_property_declaration" => {
                let name = text_of(node.field("name"));
                entries.push(entry(
                    &node,
                    depth,
                    EntryKind::Property,
                    name,
                    signature(
                        &node,
                        &["value", "computed_value"],
                        &["computed_property", "protocol_property_requirements"],
                    ),
                ));
            }
            "typealias_declaration" => {
                let name = text_of(node.field("name"));
                entries.push(entry(&node, depth, EntryKind::Type, name, signature(&node, &[], &[])));
            }
            "enum_entry" => {
                let name = text_of(node.field("name"));
                entries.push(entry(
                    &node,
                    depth,
                    EntryKind::Property,
                    name,
                    signature(&node, &[], &[]),
                ));
            }
            _ => {}
        }
    }
}

fn script_items(parent: &SyntaxNode, depth: usize, entries: &mut Vec<OutlineEntry>) {
    for node in parent.children() {
        match node.kind().as_ref() {
            "export_statement" => {
                if node.field("declaration").is_some() || node.children().any(|child| is_script_declaration(&child)) {
                    let before = entries.len();
                    script_items(&node, depth, entries);
                    let prefix = if node.children().any(|child| child.kind() == "default") {
                        "export default"
                    } else {
                        "export"
                    };
                    for item in entries.iter_mut().skip(before).filter(|item| item.depth == depth) {
                        item.signature = format!("{prefix} {}", item.signature);
                    }
                }
            }
            "class_declaration" | "abstract_class_declaration" | "interface_declaration" => {
                let shape = heritage_shape(&node);
                entries.push(script_type(&node, depth, shape.as_ref()));
                if let Some(shape) = shape {
                    script_items(&shape, depth + 1, entries);
                }
                if let Some(body) = node.field("body") {
                    script_items(&body, depth + 1, entries);
                }
            }
            "type_alias_declaration" | "enum_declaration" => {
                let name = text_of(node.field("name"));
                let members = node.field("value").filter(|value| value.kind() == "object_type");
                let cut: &[&str] = if members.is_some() {
                    &["body", "value"]
                } else {
                    &["body"]
                };
                entries.push(entry(&node, depth, EntryKind::Type, name, signature(&node, cut, &[])));
                if let Some(members) = members {
                    script_items(&members, depth + 1, entries);
                }
            }
            "function_declaration"
            | "generator_function_declaration"
            | "function_signature"
            | "method_definition"
            | "method_signature"
            | "abstract_method_signature" => {
                let name = text_of(node.field("name"));
                entries.push(entry(
                    &node,
                    depth,
                    EntryKind::Function,
                    name,
                    signature(&node, &["body"], &[]),
                ));
            }
            "public_field_definition" | "field_definition" | "property_signature" => {
                let name = text_of(node.field("name").or_else(|| node.field("property")));
                entries.push(entry(
                    &node,
                    depth,
                    EntryKind::Property,
                    name,
                    signature(&node, &["value"], &[]),
                ));
            }
            "pair" | "index_signature" => {
                let name = text_of(node.field("key"));
                let cut = node
                    .text()
                    .find('\n')
                    .map_or(node.range().end, |newline| node.range().start + newline);
                entries.push(entry(&node, depth, EntryKind::Property, name, head_text(&node, cut)));
            }
            "lexical_declaration" | "variable_declaration" if depth == 0 => {
                script_variables(&node, depth, entries);
            }
            "internal_module" | "module" => {
                let name = text_of(node.field("name"));
                entries.push(entry(
                    &node,
                    depth,
                    EntryKind::Module,
                    name,
                    signature(&node, &["body"], &[]),
                ));
                if let Some(body) = node.field("body") {
                    script_items(&body, depth + 1, entries);
                }
            }
            "expression_statement" => script_items(&node, depth, entries),
            _ => {}
        }
    }
}

fn heritage_shape<'tree>(node: &SyntaxNode<'tree>) -> Option<SyntaxNode<'tree>> {
    node.children()
        .find(|child| child.kind() == "class_heritage")?
        .dfs()
        .find(|child| matches!(child.kind().as_ref(), "object_type" | "object"))
}

fn script_type(node: &SyntaxNode, depth: usize, shape: Option<&SyntaxNode>) -> OutlineEntry {
    let kind = if node.kind() == "interface_declaration" {
        EntryKind::Contract
    } else {
        EntryKind::Type
    };
    let name = text_of(node.field("name"));
    let cut = node.field("body").map_or(node.range().end, |body| body.range().start);
    let mut item = entry(node, depth, kind, name, head_eliding(node, cut, shape));
    item.implemented = node
        .dfs()
        .filter(|child| child.kind() == "implements_clause")
        .flat_map(|clause| {
            clause
                .children()
                .filter(|child| child.is_named())
                .map(|child| last_segment(&child.text()))
                .collect::<Vec<_>>()
        })
        .collect();
    item
}

fn script_variables(node: &SyntaxNode, depth: usize, entries: &mut Vec<OutlineEntry>) {
    for declarator in node.children().filter(|child| child.kind() == "variable_declarator") {
        let name = text_of(declarator.field("name"));
        let value = declarator.field("value");
        let held = value.as_ref().and_then(held_function);
        let kind = if held.as_ref().is_some_and(|held| held.callable) {
            EntryKind::Function
        } else {
            EntryKind::Property
        };
        let cut = match (&held, &value) {
            (Some(held), _) => held.function.field("body").map(|body| body.range().start),
            (None, Some(value)) => value.text().find('\n').map(|newline| value.range().start + newline),
            (None, None) => None,
        };
        let mut text = head_text(node, cut.unwrap_or(node.range().end));
        if held.is_none() && cut.is_some() {
            text.push_str(" …");
        }
        entries.push(entry(&declarator, depth, kind, name, text));
    }
}

fn is_script_declaration(node: &SyntaxNode) -> bool {
    [
        "class_declaration",
        "abstract_class_declaration",
        "interface_declaration",
        "type_alias_declaration",
        "enum_declaration",
        "function_declaration",
        "generator_function_declaration",
        "function_signature",
        "lexical_declaration",
        "internal_module",
    ]
    .contains(&node.kind().as_ref())
}

pub(crate) struct FileOutline {
    pub path: String,
    pub lines: usize,
    pub entries: Vec<OutlineEntry>,
    pub seam_reasons: BTreeMap<String, String>,
    pub functions: Vec<FunctionShape>,
    pub literals: Vec<StringLiteral>,
}

pub(crate) const SEAM_DIRECTIVE: &str = "one-implementation";

pub(crate) fn render_file(outline: &FileOutline) -> String {
    let mut rendered = format!("{}  ({} lines)\n", outline.path, outline.lines);
    for item in &outline.entries {
        rendered.push_str(&format!(
            "{}{}  :{}\n",
            "  ".repeat(item.depth + 1),
            item.signature,
            item.line
        ));
    }
    rendered
}

pub(crate) fn keyed_entries(outline: &FileOutline) -> Vec<String> {
    let mut containers: Vec<String> = Vec::new();
    outline
        .entries
        .iter()
        .map(|item| {
            containers.truncate(item.depth);
            let key = if containers.is_empty() {
                item.signature.clone()
            } else {
                format!("{} / {}", containers.join(" / "), item.signature)
            };
            containers.push(item.signature.clone());
            key
        })
        .collect()
}

pub(crate) fn file_outline(file: &SourceFile) -> Option<FileOutline> {
    if file.is_generated() {
        return None;
    }
    let language = file.language?;
    let tree = file.parse()?;
    let entries = outline(&tree, language);
    let directives = AllowDirectives::new();
    let seam_reasons = entries
        .iter()
        .filter(|entry| entry.kind == EntryKind::Contract)
        .filter_map(|entry| {
            let reason = directives.reason(SEAM_DIRECTIVE, file, entry.line)?;
            Some((entry.name.clone(), reason))
        })
        .collect();
    Some(FileOutline {
        path: file.path.clone(),
        lines: file.text.lines().count(),
        functions: function_shapes(&tree, language),
        literals: string_literals(&file.path, &tree, language),
        entries,
        seam_reasons,
    })
}

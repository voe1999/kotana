use ast_grep_language::SupportLang;
use serde::Deserialize;

use crate::source::{SyntaxNode, SyntaxTree, line_of};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum NameRole {
    Type,
    Function,
    Module,
    Field,
    Variable,
    Parameter,
    Case,
    File,
}

pub(crate) const ALL_NAME_ROLES: &[NameRole] = &[
    NameRole::Type,
    NameRole::Function,
    NameRole::Module,
    NameRole::Field,
    NameRole::Variable,
    NameRole::Parameter,
    NameRole::Case,
    NameRole::File,
];

pub(crate) struct DeclaredName {
    pub name: String,
    pub role: NameRole,
    pub line: usize,
}

pub(crate) fn declared_names(tree: &SyntaxTree, language: SupportLang) -> Vec<DeclaredName> {
    let mut names = Vec::new();
    for node in tree.root().dfs() {
        match language {
            SupportLang::Rust => rust_names(&node, &mut names),
            SupportLang::Swift => swift_names(&node, &mut names),
            _ => script_names(&node, &mut names),
        }
    }
    names
}

pub(crate) fn path_names(path: &str) -> Vec<DeclaredName> {
    let mut components: Vec<&str> = path.split('/').collect();
    let file = components.pop().unwrap_or("");
    let stem = file.split('.').next().unwrap_or(file);
    components
        .into_iter()
        .chain(std::iter::once(stem))
        .filter(|component| !component.is_empty())
        .map(|component| DeclaredName {
            name: component.to_string(),
            role: NameRole::File,
            line: 1,
        })
        .collect()
}

fn push(names: &mut Vec<DeclaredName>, node: Option<SyntaxNode>, role: NameRole) {
    if let Some(node) = node {
        let name = node.text().to_string();
        if !name.is_empty() && name != "_" {
            names.push(DeclaredName {
                name,
                role,
                line: line_of(&node),
            });
        }
    }
}

fn push_pattern_identifiers(
    names: &mut Vec<DeclaredName>,
    pattern: Option<SyntaxNode>,
    role: NameRole,
    identifier_kinds: &[&str],
) {
    let Some(pattern) = pattern else { return };
    for node in pattern.dfs() {
        if identifier_kinds.contains(&node.kind().as_ref()) && !is_constructor_in_pattern(&node) {
            push(names, Some(node), role);
        }
    }
}

fn is_constructor_in_pattern(node: &SyntaxNode) -> bool {
    let Some(parent) = node.parent() else { return false };
    let constructor_kinds = ["tuple_struct_pattern", "struct_pattern", "scoped_identifier"];
    constructor_kinds.contains(&parent.kind().as_ref())
        && parent.field("type").is_some_and(|kind| kind.range() == node.range())
        || parent.kind() == "scoped_identifier"
}

fn rust_names(node: &SyntaxNode, names: &mut Vec<DeclaredName>) {
    match node.kind().as_ref() {
        "struct_item" | "enum_item" | "union_item" | "trait_item" | "type_item" => {
            push(names, node.field("name"), NameRole::Type)
        }
        "enum_variant" => push(names, node.field("name"), NameRole::Case),
        "function_item" | "function_signature_item" | "macro_definition" => {
            push(names, node.field("name"), NameRole::Function)
        }
        "mod_item" => push(names, node.field("name"), NameRole::Module),
        "field_declaration" => push(names, node.field("name"), NameRole::Field),
        "const_item" | "static_item" => push(names, node.field("name"), NameRole::Variable),
        "let_declaration" => {
            push_pattern_identifiers(names, node.field("pattern"), NameRole::Variable, &["identifier"])
        }
        "parameter" => push_pattern_identifiers(names, node.field("pattern"), NameRole::Parameter, &["identifier"]),
        "closure_parameters" => {
            for child in node.children().filter(|child| child.kind() == "identifier") {
                push(names, Some(child), NameRole::Parameter);
            }
        }
        _ => {}
    }
}

fn swift_names(node: &SyntaxNode, names: &mut Vec<DeclaredName>) {
    match node.kind().as_ref() {
        "class_declaration" => {
            let is_extension = node.children().any(|child| child.kind() == "extension");
            if !is_extension {
                push(names, node.field("name"), NameRole::Type);
            }
        }
        "protocol_declaration" | "typealias_declaration" => push(names, node.field("name"), NameRole::Type),
        "enum_entry" => {
            for child in node.children().filter(|child| child.kind() == "simple_identifier") {
                push(names, Some(child), NameRole::Case);
            }
        }
        "function_declaration" | "protocol_function_declaration" => push(names, node.field("name"), NameRole::Function),
        "property_declaration" | "protocol_property_declaration" => {
            let role = if is_member(node) {
                NameRole::Field
            } else {
                NameRole::Variable
            };
            push_pattern_identifiers(names, node.field("name"), role, &["simple_identifier"]);
        }
        "parameter" => {
            for child in node.children().filter(|child| child.kind() == "simple_identifier") {
                push(names, Some(child), NameRole::Parameter);
            }
        }
        _ => {}
    }
}

fn is_member(node: &SyntaxNode) -> bool {
    node.parent()
        .is_some_and(|parent| ["class_body", "protocol_body", "enum_class_body"].contains(&parent.kind().as_ref()))
}

fn script_names(node: &SyntaxNode, names: &mut Vec<DeclaredName>) {
    match node.kind().as_ref() {
        "class_declaration"
        | "abstract_class_declaration"
        | "class"
        | "interface_declaration"
        | "type_alias_declaration"
        | "enum_declaration" => push(names, node.field("name"), NameRole::Type),
        "function_declaration"
        | "generator_function_declaration"
        | "function_signature"
        | "method_signature"
        | "abstract_method_signature" => push(names, node.field("name"), NameRole::Function),
        "method_definition" => {
            let name = node.field("name");
            if name.as_ref().is_some_and(|name| name.text() != "constructor") {
                push(names, name, NameRole::Function);
            }
        }
        "variable_declarator" => {
            let holds_function = node.field("value").is_some_and(|value| {
                ["arrow_function", "function_expression", "function"].contains(&value.kind().as_ref())
            });
            let role = if holds_function {
                NameRole::Function
            } else {
                NameRole::Variable
            };
            push_pattern_identifiers(
                names,
                node.field("name"),
                role,
                &["identifier", "shorthand_property_identifier_pattern"],
            );
        }
        "public_field_definition" | "field_definition" | "property_signature" => push(
            names,
            node.field("name").or_else(|| node.field("property")),
            NameRole::Field,
        ),
        "required_parameter" | "optional_parameter" => push_pattern_identifiers(
            names,
            node.field("pattern"),
            NameRole::Parameter,
            &["identifier", "shorthand_property_identifier_pattern"],
        ),
        "formal_parameters" => {
            for child in node.children().filter(|child| child.kind() == "identifier") {
                push(names, Some(child), NameRole::Parameter);
            }
        }
        "internal_module" | "module" => push(names, node.field("name"), NameRole::Module),
        "enum_body" => {
            for child in node.children() {
                match child.kind().as_ref() {
                    "property_identifier" => push(names, Some(child), NameRole::Case),
                    "enum_assignment" => push(names, child.field("name"), NameRole::Case),
                    _ => {}
                }
            }
        }
        _ => {}
    }
}

pub(crate) fn words_of(identifier: &str) -> Vec<String> {
    let characters: Vec<char> = identifier.chars().collect();
    let mut words = Vec::new();
    let mut current = String::new();
    for (index, &character) in characters.iter().enumerate() {
        if !character.is_alphanumeric() {
            if !current.is_empty() {
                words.push(std::mem::take(&mut current));
            }
            continue;
        }
        let previous = index.checked_sub(1).map(|before| characters[before]);
        let next = characters.get(index + 1).copied();
        let starts_word = character.is_uppercase()
            && previous.is_some_and(|before| {
                before.is_lowercase()
                    || before.is_ascii_digit()
                    || (before.is_uppercase() && next.is_some_and(char::is_lowercase))
            });
        if starts_word && !current.is_empty() {
            words.push(std::mem::take(&mut current));
        }
        current.extend(character.to_lowercase());
    }
    if !current.is_empty() {
        words.push(current);
    }
    words
}

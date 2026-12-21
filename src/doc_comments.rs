use std::sync::LazyLock;

use ast_grep_language::SupportLang;
use regex::Regex;

use crate::declared_names::NameRole;
use crate::function_shapes::held_function;
use crate::source::{SyntaxNode, SyntaxTree, line_of};

pub(crate) const DOCUMENTED_ROLES: &[NameRole] =
    &[NameRole::Type, NameRole::Function, NameRole::Variable, NameRole::Field];

pub(crate) struct DocRequirements<'rule> {
    pub roles: &'rule [NameRole],
    pub params: bool,
    pub exempt: &'rule [String],
}

pub(crate) struct MissingDoc {
    pub line: usize,
    pub problem: String,
}

static PARAM_TAG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"@param\s+(?:\{[^}\n]*\}\s*)?\[?([A-Za-z_$][\w$]*)(\.)?").expect("static regex"));

const MEMBER_KINDS: &[&str] = &["property_signature", "method_signature"];

const TYPE_PASSAGE_KINDS: &[&str] = &[
    "object_type",
    "interface_body",
    "property_signature",
    "type_annotation",
    "union_type",
    "intersection_type",
    "parenthesized_type",
    "array_type",
    "readonly_type",
    "type_arguments",
    "generic_type",
];

pub(crate) fn missing_docs(
    tree: &SyntaxTree,
    language: SupportLang,
    text: &str,
    wanted: &DocRequirements,
) -> Vec<MissingDoc> {
    if !matches!(
        language,
        SupportLang::TypeScript | SupportLang::Tsx | SupportLang::JavaScript
    ) {
        return Vec::new();
    }
    let root = tree.root();
    let mut missing = Vec::new();
    for statement in root.children() {
        let Some(declaration) = declaration_in(&statement) else {
            continue;
        };
        let Some((role, name)) = declared(&declaration) else {
            continue;
        };
        if !wanted.roles.contains(&role) || wanted.exempt.contains(&name) {
            continue;
        }
        let line = line_of(&statement);
        let Some(doc) = doc_above(&statement) else {
            missing.push(MissingDoc {
                line,
                problem: format!("`{name}` has no doc comment directly above it"),
            });
            continue;
        };
        if wanted.params
            && let Some(function) = documented_function(&declaration)
        {
            missing.extend(parameter_problems(&function, &name, &doc, line));
        }
    }
    if wanted.roles.contains(&NameRole::Field) {
        for member in root
            .dfs()
            .filter(|node| MEMBER_KINDS.contains(&node.kind().as_ref()) && is_type_member(node))
        {
            let Some(name) = member.field("name").map(|name| name.text().to_string()) else {
                continue;
            };
            if wanted.exempt.contains(&name) || !starts_its_line(&member, text) || doc_above(&member).is_some() {
                continue;
            }
            missing.push(MissingDoc {
                line: line_of(&member),
                problem: format!("`{name}` has no doc comment directly above it"),
            });
        }
    }
    missing
}

const FUNCTION_KINDS: &[&str] = &[
    "function_declaration",
    "generator_function_declaration",
    "function_signature",
];

fn documented_function<'tree>(declaration: &SyntaxNode<'tree>) -> Option<SyntaxNode<'tree>> {
    if FUNCTION_KINDS.contains(&declaration.kind().as_ref()) {
        return Some(declaration.clone());
    }
    let value = declaration
        .children()
        .find(|child| child.kind() == "variable_declarator")?
        .field("value")?;
    held_function(&value)
        .filter(|held| held.callable)
        .map(|held| held.function)
}

fn declaration_in<'tree>(statement: &SyntaxNode<'tree>) -> Option<SyntaxNode<'tree>> {
    match statement.kind().as_ref() {
        "export_statement" => statement.field("declaration").and_then(|inner| declaration_in(&inner)),
        "ambient_declaration" => statement
            .children()
            .find(|child| child.is_named() && !child.kind().contains("comment"))
            .and_then(|inner| declaration_in(&inner)),
        _ => Some(statement.clone()),
    }
}

fn declared(declaration: &SyntaxNode) -> Option<(NameRole, String)> {
    let role = match declaration.kind().as_ref() {
        "function_declaration" | "generator_function_declaration" | "function_signature" => NameRole::Function,
        "lexical_declaration" | "variable_declaration" => {
            let declarator = declaration
                .children()
                .find(|child| child.kind() == "variable_declarator")?;
            return Some((NameRole::Variable, declarator.field("name")?.text().to_string()));
        }
        "type_alias_declaration"
        | "interface_declaration"
        | "class_declaration"
        | "abstract_class_declaration"
        | "enum_declaration" => NameRole::Type,
        _ => return None,
    };
    Some((role, declaration.field("name")?.text().to_string()))
}

fn doc_above(node: &SyntaxNode) -> Option<String> {
    let before = node.prev_all().find(|sibling| sibling.is_named())?;
    let text = before.text();
    let adjacent = before.end_pos().line() + 1 >= node.start_pos().line();
    (before.kind().contains("comment") && text.starts_with("/**") && adjacent).then(|| text.to_string())
}

fn starts_its_line(node: &SyntaxNode, text: &str) -> bool {
    let start = node.range().start;
    let line_start = text[..start].rfind('\n').map_or(0, |index| index + 1);
    text[line_start..start].trim().is_empty()
}

fn is_type_member(member: &SyntaxNode) -> bool {
    for ancestor in member.ancestors() {
        let kind = ancestor.kind();
        if matches!(kind.as_ref(), "type_alias_declaration" | "interface_declaration") {
            return true;
        }
        if !TYPE_PASSAGE_KINDS.contains(&kind.as_ref()) {
            return false;
        }
    }
    false
}

fn parameter_problems(function: &SyntaxNode, name: &str, doc: &str, line: usize) -> Vec<MissingDoc> {
    let taken: Vec<String> = match function.field("parameter") {
        Some(single) => parameter_name(&single).into_iter().collect(),
        None => function
            .field("parameters")
            .map(|parameters| {
                parameters
                    .children()
                    .filter_map(|parameter| parameter_name(&parameter))
                    .collect()
            })
            .unwrap_or_default(),
    };
    let documented: Vec<String> = PARAM_TAG
        .captures_iter(doc)
        .filter(|capture| capture.get(2).is_none())
        .map(|capture| capture[1].to_string())
        .collect();
    let undocumented = taken
        .iter()
        .filter(|parameter| !documented.contains(parameter))
        .map(|parameter| MissingDoc {
            line,
            problem: format!("`{name}` takes `{parameter}`, which its doc comment does not name with @param"),
        });
    let unknown = documented
        .iter()
        .filter(|parameter| !taken.contains(parameter))
        .map(|parameter| MissingDoc {
            line,
            problem: format!("`{name}` documents @param `{parameter}`, which it does not take"),
        });
    undocumented.chain(unknown).collect()
}

fn parameter_name(parameter: &SyntaxNode) -> Option<String> {
    let pattern = match parameter.kind().as_ref() {
        "required_parameter" | "optional_parameter" => parameter.field("pattern")?,
        "identifier" | "assignment_pattern" | "rest_pattern" => parameter.clone(),
        _ => return None,
    };
    let identifier = match pattern.kind().as_ref() {
        "identifier" => pattern,
        "assignment_pattern" => pattern.field("left").filter(|left| left.kind() == "identifier")?,
        "rest_pattern" => pattern.children().find(|child| child.kind() == "identifier")?,
        _ => return None,
    };
    Some(identifier.text().to_string())
}

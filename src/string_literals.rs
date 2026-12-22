use std::collections::BTreeMap;
use std::ops::Range;

use ast_grep_language::SupportLang;

use crate::source::{SyntaxNode, SyntaxTree, is_test_path, line_of};

const LITERAL_MIN_CHARACTERS: usize = 8;
const LITERAL_MIN_FILES: usize = 3;

pub(crate) struct StringLiteral {
    pub text: String,
    pub line: usize,
}

const STRING_TEXT_KINDS: &[&str] = &[
    "string_content",
    "string_fragment",
    "line_str_text",
    "multi_line_str_text",
    "raw_str_part",
    "raw_str_end_part",
];

pub(crate) fn string_texts(tree: &SyntaxTree) -> Vec<Range<usize>> {
    tree.root()
        .dfs()
        .filter(|node| STRING_TEXT_KINDS.contains(&node.kind().as_ref()))
        .map(|node| node.range())
        .collect()
}

pub(crate) fn string_literals(path: &str, tree: &SyntaxTree, language: SupportLang) -> Vec<StringLiteral> {
    if is_test_path(path) {
        return Vec::new();
    }
    let kinds: &[&str] = match language {
        SupportLang::Rust => &["string_literal", "raw_string_literal"],
        SupportLang::Swift => &["line_string_literal"],
        _ => &["string", "template_string"],
    };
    tree.root()
        .dfs()
        .filter(|node| kinds.contains(&node.kind().as_ref()))
        .filter(|node| !is_excluded(node))
        .filter_map(|node| {
            let text = literal_prefix(&node)?;
            (text.chars().count() >= LITERAL_MIN_CHARACTERS).then(|| StringLiteral {
                text,
                line: line_of(&node),
            })
        })
        .collect()
}

fn literal_prefix(node: &SyntaxNode) -> Option<String> {
    let first = node.children().find(|child| child.is_named())?;
    if !matches!(
        first.kind().as_ref(),
        "string_content" | "line_str_text" | "string_fragment"
    ) {
        return None;
    }
    let text = first.text();
    let placeholder = node.kind() == "string_literal" && text.contains('{');
    let prefix = text.split('{').next().filter(|_| placeholder).unwrap_or(&text);
    let interpolated = node.children().any(|child| {
        matches!(
            child.kind().as_ref(),
            "interpolated_expression" | "template_substitution"
        )
    });
    let joined = node.parent().is_some_and(|parent| {
        matches!(parent.kind().as_ref(), "binary_expression" | "additive_expression")
            && parent.children().any(|child| !child.is_named() && child.text() == "+")
    });
    let bare_scheme = prefix
        .strip_suffix("://")
        .is_some_and(|scheme| scheme.chars().all(char::is_alphanumeric));
    let builds = placeholder || interpolated || joined || prefix.contains("://");
    (builds && !bare_scheme).then(|| prefix.to_string())
}

fn is_excluded(node: &SyntaxNode) -> bool {
    let parent_kind = node.parent().map(|parent| parent.kind().to_string());
    if matches!(parent_kind.as_deref(), Some("import_statement" | "export_statement")) {
        return true;
    }
    node.ancestors().any(|ancestor| match ancestor.kind().as_ref() {
        "attribute_item" | "inner_attribute_item" | "attribute" => true,
        "call_expression" => ancestor
            .field("function")
            .is_some_and(|function| matches!(function.text().as_ref(), "require" | "import")),
        "mod_item" => ancestor
            .prev_all()
            .take_while(|sibling| sibling.kind() == "attribute_item")
            .any(|attribute| attribute.text().replace(' ', "") == "#[cfg(test)]"),
        _ => false,
    })
}

pub(crate) struct LiteralFile<'outline> {
    pub path: &'outline str,
    pub literals: &'outline [StringLiteral],
}

pub(crate) fn literal_signals(files: &[LiteralFile]) -> Vec<String> {
    let mut places: BTreeMap<&str, BTreeMap<&str, usize>> = BTreeMap::new();
    for file in files {
        for literal in file.literals {
            places
                .entry(literal.text.as_str())
                .or_default()
                .entry(file.path)
                .or_insert(literal.line);
        }
    }
    let mut repeated: Vec<(&str, BTreeMap<&str, usize>)> = places
        .into_iter()
        .filter(|(_, files)| files.len() >= LITERAL_MIN_FILES)
        .collect();
    repeated.sort_by_key(|(_, files)| std::cmp::Reverse(files.len()));
    repeated
        .into_iter()
        .map(|(text, files)| {
            let places: Vec<String> = files.iter().map(|(path, line)| format!("{path}:{line}")).collect();
            format!(
                "\"{text}\" is spelled out in {} files: {}",
                files.len(),
                places.join(", ")
            )
        })
        .collect()
}

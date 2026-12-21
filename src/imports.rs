use ast_grep_language::SupportLang;

use crate::source::{SyntaxNode, SyntaxTree, line_of};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Guard {
    Always,
    Conditional,
}

pub(crate) struct Import {
    pub target: String,
    pub line: usize,
    pub guard: Guard,
}

pub(crate) fn imports(tree: &SyntaxTree, language: SupportLang) -> Vec<Import> {
    let mut found = Vec::new();
    let mut directive_depth = 0usize;
    for node in tree.root().dfs() {
        match language {
            SupportLang::Swift => {
                if node.kind() == "directive" {
                    let text = node.text();
                    if text.starts_with("#if") {
                        directive_depth += 1;
                    } else if text.starts_with("#endif") {
                        directive_depth = directive_depth.saturating_sub(1);
                    }
                }
                let guard = if directive_depth > 0 {
                    Guard::Conditional
                } else {
                    Guard::Always
                };
                swift_import(&node, guard, &mut found);
            }
            SupportLang::Rust => {}
            _ => script_import(&node, &mut found),
        }
    }
    found
}

fn swift_import(node: &SyntaxNode, guard: Guard, found: &mut Vec<Import>) {
    if node.kind() != "import_declaration" {
        return;
    }
    if let Some(identifier) = node.children().find(|child| child.kind() == "identifier") {
        let module = identifier.text();
        let module = module.split('.').next().unwrap_or_default().trim();
        found.push(Import {
            target: module.to_string(),
            line: line_of(node),
            guard,
        });
    }
}

fn script_import(node: &SyntaxNode, found: &mut Vec<Import>) {
    let source = match node.kind().as_ref() {
        "import_statement" | "export_statement" => node.field("source"),
        "call_expression" => {
            let callee = node.child(0);
            let is_loader = callee
                .as_ref()
                .is_some_and(|callee| callee.kind() == "import" || callee.text() == "require");
            if is_loader {
                node.field("arguments")
                    .and_then(|arguments| arguments.children().find(|argument| argument.kind() == "string"))
            } else {
                None
            }
        }
        _ => None,
    };
    if let Some(source) = source {
        let target = source.text().trim_matches(['"', '\'', '`']).to_string();
        found.push(Import {
            target,
            line: line_of(node),
            guard: Guard::Always,
        });
    }
}

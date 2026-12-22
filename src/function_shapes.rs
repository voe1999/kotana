use std::collections::{BTreeMap, BTreeSet};

use ast_grep_language::SupportLang;

use crate::source::{SyntaxNode, SyntaxTree, collapse_whitespace, line_of};

const DUPLICATE_MIN_LINES: usize = 5;
const CLUMP_SIZE: usize = 3;
const CLUMP_MIN_FUNCTIONS: usize = 3;
const CLUMP_MAX_PARAMETERS: usize = 12;

pub(crate) struct FunctionShape {
    pub name: String,
    pub line: usize,
    pub parameters: Vec<Parameter>,
    pub body: String,
    pub body_lines: usize,
}

pub(crate) struct Parameter {
    pub name: String,
    pub declared: String,
}

const SCRIPT_FUNCTION_KINDS: &[&str] = &[
    "arrow_function",
    "function_expression",
    "function",
    "generator_function",
];

pub(crate) struct HeldFunction<'tree> {
    pub function: SyntaxNode<'tree>,
    pub callable: bool,
}

pub(crate) fn held_function<'tree>(value: &SyntaxNode<'tree>) -> Option<HeldFunction<'tree>> {
    if SCRIPT_FUNCTION_KINDS.contains(&value.kind().as_ref()) {
        return Some(HeldFunction {
            function: value.clone(),
            callable: true,
        });
    }
    let function = value
        .dfs()
        .find(|node| SCRIPT_FUNCTION_KINDS.contains(&node.kind().as_ref()))?;
    let wrapped = value.kind() == "call_expression"
        && value
            .field("function")
            .is_some_and(|callee| callee.kind() == "call_expression")
        && function
            .parent()
            .filter(|arguments| arguments.kind() == "arguments")
            .and_then(|arguments| arguments.parent())
            .is_some_and(|call| call.range() == value.range());
    let callable = wrapped && has_parameters(&function);
    Some(HeldFunction { function, callable })
}

fn has_parameters(function: &SyntaxNode) -> bool {
    function.field("parameter").is_some()
        || function.field("parameters").is_some_and(|list| {
            list.children()
                .any(|child| child.is_named() && child.kind() != "comment")
        })
}

pub(crate) fn function_shapes(tree: &SyntaxTree, language: SupportLang) -> Vec<FunctionShape> {
    let kinds: &[&str] = match language {
        SupportLang::Rust => &["function_item"],
        SupportLang::Swift => &["function_declaration"],
        _ => &[
            "function_declaration",
            "generator_function_declaration",
            "method_definition",
            "variable_declarator",
        ],
    };
    tree.root()
        .dfs()
        .filter(|node| kinds.contains(&node.kind().as_ref()))
        .filter_map(|node| {
            let name = node.field("name")?.text().to_string();
            let function = if node.kind() == "variable_declarator" {
                held_function(&node.field("value")?)
                    .filter(|held| held.callable)?
                    .function
            } else {
                node.clone()
            };
            let body = function.field("body")?;
            let text = body.text();
            Some(FunctionShape {
                name,
                line: line_of(&node),
                parameters: parameters(&function, language),
                body: collapse_whitespace(&text),
                body_lines: text.lines().count(),
            })
        })
        .collect()
}

fn parameters(function: &SyntaxNode, language: SupportLang) -> Vec<Parameter> {
    let nodes: Vec<SyntaxNode> = match language {
        SupportLang::Rust => function
            .field("parameters")
            .map(|list| list.children().filter(|child| child.kind() == "parameter").collect())
            .unwrap_or_default(),
        SupportLang::Swift => function
            .children()
            .filter(|child| child.kind() == "parameter")
            .collect(),
        _ => function
            .field("parameters")
            .map(|list| {
                list.children()
                    .filter(|child| matches!(child.kind().as_ref(), "required_parameter" | "optional_parameter"))
                    .collect()
            })
            .unwrap_or_default(),
    };
    nodes.iter().filter_map(|node| parameter(node, language)).collect()
}

fn parameter(node: &SyntaxNode, language: SupportLang) -> Option<Parameter> {
    let name = match language {
        SupportLang::Swift => node
            .children()
            .take_while(|child| child.kind() != ":")
            .filter(|child| child.kind() == "simple_identifier")
            .last()?,
        _ => node.field("pattern")?,
    };
    let text = node.text();
    let declared = &text[name.range().start.saturating_sub(node.range().start).min(text.len())..];
    Some(Parameter {
        name: name.text().trim_start_matches("...").to_string(),
        declared: collapse_whitespace(declared),
    })
}

pub(crate) struct ShapedFile<'outline> {
    pub path: &'outline str,
    pub functions: &'outline [FunctionShape],
}

pub(crate) fn shape_signals(files: &[ShapedFile]) -> Vec<String> {
    let mut signals = duplicated_bodies(files);
    signals.extend(data_clumps(files));
    signals.extend(pass_throughs(files));
    signals
}

fn place(path: &str, function: &FunctionShape) -> String {
    format!("`{}` ({path}:{})", function.name, function.line)
}

type Copies<'shape> = Vec<(&'shape str, &'shape FunctionShape)>;

fn duplicated_bodies(files: &[ShapedFile]) -> Vec<String> {
    let mut bodies: BTreeMap<&str, Vec<(&str, &FunctionShape)>> = BTreeMap::new();
    for file in files {
        for function in file
            .functions
            .iter()
            .filter(|function| function.body_lines >= DUPLICATE_MIN_LINES)
        {
            bodies
                .entry(function.body.as_str())
                .or_default()
                .push((file.path, function));
        }
    }
    let mut by_files: BTreeMap<Vec<&str>, Vec<Copies>> = BTreeMap::new();
    for mut copies in bodies.into_values().filter(|copies| copies.len() > 1) {
        copies.sort_by_key(|(path, function)| (*path, function.line));
        by_files
            .entry(copies.iter().map(|(path, _)| *path).collect())
            .or_default()
            .push(copies);
    }
    by_files
        .into_iter()
        .map(|(paths, mut shared)| {
            if let [copies] = shared.as_slice() {
                let places: Vec<String> = copies.iter().map(|(path, function)| place(path, function)).collect();
                return format!("same {}-line body: {}", copies[0].1.body_lines, places.join(", "));
            }
            shared.sort_by_key(|copies| copies[0].1.line);
            let functions: Vec<String> = shared
                .iter()
                .map(|copies| {
                    let lines: Vec<String> = copies
                        .iter()
                        .map(|(_, function)| format!(":{}", function.line))
                        .collect();
                    format!("`{}` ({})", copies[0].1.name, lines.join(", "))
                })
                .collect();
            format!(
                "{} same bodies in {}: {}",
                shared.len(),
                paths.join(", "),
                functions.join(", ")
            )
        })
        .collect()
}

fn data_clumps(files: &[ShapedFile]) -> Vec<String> {
    let mut clumps: BTreeMap<Vec<&str>, BTreeSet<(&str, usize, &str)>> = BTreeMap::new();
    for file in files {
        for function in file.functions {
            let mut declared: Vec<&str> = function
                .parameters
                .iter()
                .map(|parameter| parameter.declared.as_str())
                .collect();
            if declared.len() < CLUMP_SIZE || declared.len() > CLUMP_MAX_PARAMETERS {
                continue;
            }
            declared.sort_unstable();
            declared.dedup();
            for combination in combinations(&declared, CLUMP_SIZE) {
                clumps
                    .entry(combination)
                    .or_default()
                    .insert((file.path, function.line, function.name.as_str()));
            }
        }
    }
    let mut by_functions: BTreeMap<Vec<(&str, usize, &str)>, BTreeSet<&str>> = BTreeMap::new();
    for (parameters, functions) in clumps {
        let names: BTreeSet<&str> = functions.iter().map(|(_, _, name)| *name).collect();
        if names.len() >= CLUMP_MIN_FUNCTIONS {
            by_functions
                .entry(functions.into_iter().collect())
                .or_default()
                .extend(parameters);
        }
    }
    by_functions
        .into_iter()
        .map(|(functions, parameters)| {
            let parameters: Vec<String> = parameters.iter().map(|parameter| format!("`{parameter}`")).collect();
            let places: Vec<String> = functions
                .iter()
                .map(|(path, line, name)| format!("`{name}` ({path}:{line})"))
                .collect();
            format!(
                "{} travel together through {} signatures: {}",
                parameters.join(", "),
                functions.len(),
                places.join(", ")
            )
        })
        .collect()
}

fn combinations<'item>(items: &[&'item str], size: usize) -> Vec<Vec<&'item str>> {
    if size == 0 {
        return vec![Vec::new()];
    }
    let mut found = Vec::new();
    for (index, item) in items.iter().enumerate() {
        for mut rest in combinations(&items[index + 1..], size - 1) {
            rest.insert(0, *item);
            found.push(rest);
        }
    }
    found
}

fn pass_throughs(files: &[ShapedFile]) -> Vec<String> {
    files
        .iter()
        .flat_map(|file| {
            file.functions
                .iter()
                .filter_map(|function| forwarded_to(function).map(|target| (file.path, function, target)))
        })
        .map(|(path, function, target)| {
            format!("{}: only passes its parameters on to `{target}`", place(path, function))
        })
        .collect()
}

fn forwarded_to(function: &FunctionShape) -> Option<String> {
    let mut statement = function
        .body
        .strip_prefix('{')?
        .strip_suffix('}')?
        .trim()
        .trim_end_matches(';')
        .trim();
    for prefix in ["return ", "try ", "await "] {
        statement = statement.strip_prefix(prefix).unwrap_or(statement).trim_start();
    }
    for suffix in ["?", ".await"] {
        statement = statement.strip_suffix(suffix).unwrap_or(statement).trim_end();
    }
    let (callee, arguments) = statement.strip_suffix(')')?.split_once('(')?;
    let (receiver, called) = callee.rsplit_once('.')?;
    let simple_receiver = receiver.split('.').all(|segment| {
        !segment.is_empty()
            && segment
                .chars()
                .all(|character| character.is_alphanumeric() || character == '_')
    });
    if called != function.name || !simple_receiver || arguments.contains('(') {
        return None;
    }
    let passed: Vec<&str> = arguments
        .split(',')
        .map(|argument| argument.rsplit_once(':').map_or(argument, |(_, value)| value).trim())
        .collect();
    let expected: Vec<&str> = function
        .parameters
        .iter()
        .map(|parameter| parameter.name.as_str())
        .collect();
    (passed == expected).then(|| callee.to_string())
}

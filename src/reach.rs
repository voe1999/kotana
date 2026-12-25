use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;

use crate::file_checks::{comment_ranges, is_item, marked, match_ranges};
use crate::rule::PatternCheck;
use crate::source::{SourceFile, SyntaxNode, SyntaxTree};

pub(crate) type Reach = BTreeMap<String, Reached>;

type Method = (String, String);

#[derive(Default)]
pub(crate) struct Reached {
    methods: BTreeSet<Method>,
    names: BTreeSet<String>,
    properties: BTreeMap<String, BTreeMap<String, String>>,
}

const TYPE_KINDS: &[&str] = &[
    "class_declaration",
    "protocol_declaration",
    "class",
    "interface_declaration",
    "struct_item",
    "enum_item",
    "trait_item",
    "impl_item",
];

static CALL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b([A-Za-z_]\w*)[ \t]*([({])").expect("static regex"));
static RECEIVER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"([A-Za-z_]\w*)[ \t]*[?!]?[ \t]*$").expect("static regex"));
static CONTROL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[ \t}]*(?:else[ \t]+)?(?:switch|if|guard|while|for|case|catch|return|repeat|in)\b")
        .expect("static regex")
});
static PROPERTY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?m)^[ \t]*(?:\S+[ \t]+)*?(?:let|var)[ \t]+(\w+)[ \t]*(?::[ \t]*([A-Z]\w*)|=[ \t]*([A-Z]\w*)[ \t]*[(.])",
    )
    .expect("static regex")
});

enum Receiver {
    Bare,
    Named(String),
    Unknown,
}

struct Call {
    name: String,
    receiver: Receiver,
    range: Range<usize>,
}

struct Unreached {
    method: Method,
    calls: Vec<Call>,
}

pub(crate) fn reached_functions(pattern: &PatternCheck, files: &[&(SourceFile, Option<SyntaxTree>)]) -> Reached {
    let mut reached = Reached::default();
    let mut others: Vec<Unreached> = Vec::new();
    for (file, tree) in files {
        let (Some(tree), Some(language)) = (tree, file.language) else {
            continue;
        };
        let skipped = comment_ranges(pattern, Some(tree));
        let root = tree.root();
        for (_, kind) in pattern
            .through_calls
            .iter()
            .filter(|(candidate, _)| *candidate == language)
        {
            for function in root.find_all(kind) {
                let Some(name) = function.field("name") else {
                    continue;
                };
                let checked_directly = pattern
                    .within
                    .as_ref()
                    .is_some_and(|within| is_item(within, language, &function) && marked(within, &function));
                if checked_directly {
                    continue;
                }
                let method = (owner_of(&function), name.text().to_string());
                if match_ranges(pattern, file, Some(&function), &skipped).is_empty() {
                    let calls = calls_in(&file.text, function.range(), &skipped).collect();
                    others.push(Unreached { method, calls });
                } else {
                    reached.insert(method);
                }
            }
        }
        for item in root.dfs().filter(|node| TYPE_KINDS.contains(&node.kind().as_ref())) {
            let owner = type_name(&item);
            if owner.is_empty() {
                continue;
            }
            let properties = reached.properties.entry(owner).or_default();
            for capture in PROPERTY.captures_iter(&item.text()) {
                if let Some(of_type) = capture.get(2).or_else(|| capture.get(3)) {
                    properties.insert(capture[1].to_string(), of_type.as_str().to_string());
                }
            }
        }
    }
    loop {
        let newly: Vec<Method> = others
            .iter()
            .filter(|function| !reached.methods.contains(&function.method))
            .filter(|function| {
                function
                    .calls
                    .iter()
                    .any(|call| reached.reaches(&function.method.0, call))
            })
            .map(|function| function.method.clone())
            .collect();
        if newly.is_empty() {
            return reached;
        }
        for method in newly {
            reached.insert(method);
        }
    }
}

impl Reached {
    fn insert(&mut self, method: Method) {
        self.names.insert(method.1.clone());
        self.methods.insert(method);
    }

    fn reaches(&self, owner: &str, call: &Call) -> bool {
        if !self.names.contains(&call.name) {
            return false;
        }
        let owners: Vec<String> = match &call.receiver {
            Receiver::Bare => vec![owner.to_string(), String::new()],
            Receiver::Named(receiver) if receiver == "self" || receiver == "Self" => vec![owner.to_string()],
            Receiver::Named(receiver) if receiver.starts_with(char::is_uppercase) => vec![receiver.clone()],
            Receiver::Named(receiver) => self
                .properties
                .get(owner)
                .and_then(|properties| properties.get(receiver))
                .cloned()
                .into_iter()
                .collect(),
            Receiver::Unknown => Vec::new(),
        };
        owners
            .into_iter()
            .any(|candidate| self.methods.contains(&(candidate, call.name.clone())))
    }

    pub(crate) fn call_ranges(&self, root: &SyntaxNode, text: &str, skipped: &[Range<usize>]) -> Vec<Range<usize>> {
        calls_in(text, 0..text.len(), skipped)
            .filter(|call| self.names.contains(&call.name))
            .filter(|call| self.reaches(&owner_at(root, call.range.start), call))
            .map(|call| call.range)
            .collect()
    }
}

fn calls_in<'text>(
    text: &'text str,
    range: Range<usize>,
    skipped: &[Range<usize>],
) -> impl Iterator<Item = Call> + 'text {
    let skipped = skipped.to_vec();
    CALL.captures_iter(&text[range.clone()]).filter_map(move |capture| {
        let name = capture.get(1)?;
        let start = range.start + name.start();
        if skipped.iter().any(|skip| skip.contains(&start)) {
            return None;
        }
        let before = text[..start].trim_end();
        if before.ends_with("func") {
            return None;
        }
        if &capture[2] == "{"
            && CONTROL.is_match(&text[text[..start].rfind('\n').map_or(0, |newline| newline + 1)..start])
        {
            return None;
        }
        let receiver = match before.strip_suffix('.') {
            Some(chain) => RECEIVER
                .captures(chain)
                .map_or(Receiver::Unknown, |receiver| Receiver::Named(receiver[1].to_string())),
            None if &capture[2] == "{" && !before.is_empty() && !before.ends_with(['\n', ';', '{', '}']) => {
                return None;
            }
            None => Receiver::Bare,
        };
        Some(Call {
            name: name.as_str().to_string(),
            receiver,
            range: start..range.start + capture.get(0)?.end(),
        })
    })
}

fn owner_of(function: &SyntaxNode) -> String {
    function
        .ancestors()
        .find(|node| TYPE_KINDS.contains(&node.kind().as_ref()) && !type_name(node).is_empty())
        .map(|node| type_name(&node))
        .unwrap_or_default()
}

fn owner_at(root: &SyntaxNode, position: usize) -> String {
    let mut owner = String::new();
    let mut node = root.clone();
    loop {
        let next = node.children().find(|child| child.range().contains(&position));
        let Some(child) = next else {
            return owner;
        };
        if TYPE_KINDS.contains(&child.kind().as_ref()) {
            let name = type_name(&child);
            if !name.is_empty() {
                owner = name;
            }
        }
        node = child;
    }
}

fn type_name(item: &SyntaxNode) -> String {
    let Some(name) = item.field("name") else {
        return String::new();
    };
    let text = name.text();
    let base = text.split('<').next().unwrap_or_default();
    base.rsplit('.').next().unwrap_or_default().trim().to_string()
}

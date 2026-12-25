use std::collections::BTreeMap;
use std::ops::Range;

use ast_grep_language::SupportLang;

use crate::comments::{COMMENT_KINDS, Comment, comments};
use crate::declared_names::{DeclaredName, NameRole, declared_names, path_names, words_of};
use crate::doc_comments::{DocRequirements, missing_docs};
use crate::finding::{AllowDirectives, Finding};
use crate::reach::{Reach, Reached};
use crate::rule::{
    Check, CommentReading, CommentsCheck, DocsCheck, FilesCheck, ItemMatcher, MacroCalls, ModuleName, NamesCheck,
    PatternCheck, PatternMatcher, Rule, Within,
};
use crate::source::{SourceFile, SyntaxNode, SyntaxTree, line_of};

use crate::string_literals::string_texts;

pub(crate) fn check_source(
    rule: &Rule,
    file: &SourceFile,
    tree: Option<&SyntaxTree>,
    directives: &AllowDirectives,
    reach: &Reach,
) -> Vec<Finding> {
    match &rule.check {
        Check::Names(names) => check_names(rule, names, file, tree),
        Check::Comments(policy) => check_comments(rule, policy, file, tree, directives),
        Check::Pattern(pattern) => check_pattern(rule, pattern, file, tree, reach.get(&rule.id)),
        Check::Required(pattern) => check_required(rule, pattern, file, tree),
        Check::Docs(docs) => check_docs(rule, docs, file, tree),
        Check::Files(_)
        | Check::Layers(_)
        | Check::Forbid(_)
        | Check::Signals(_)
        | Check::Terms(_)
        | Check::Exists(_)
        | Check::Unique(_) => Vec::new(),
    }
}

fn check_names(rule: &Rule, names: &NamesCheck, file: &SourceFile, tree: Option<&SyntaxTree>) -> Vec<Finding> {
    let mut candidates: Vec<DeclaredName> = match (tree, file.language) {
        (Some(tree), Some(language)) => declared_names(tree, language),
        _ => Vec::new(),
    };
    if names.roles.contains(&NameRole::File) {
        candidates.extend(path_names(&file.path));
    }
    let module = match names.module_name {
        ModuleName::Forbidden => swift_target(file).map(|target| words_of(&target)),
        ModuleName::Allowed => None,
    };
    let mut findings = Vec::new();
    let mut reported_path_names = Vec::new();
    for candidate in candidates {
        if !names.roles.contains(&candidate.role) || names.allowed_names.contains(&candidate.name) {
            continue;
        }
        let words = words_of(&candidate.name);
        if candidate.role != NameRole::File && module.as_ref() == Some(&words) {
            let message = format!("`{}` has the name of its module. {}", candidate.name, rule.message);
            findings.push(Finding::at_line(&rule.id, file, candidate.line, message));
            continue;
        }
        let problems = name_problems(names, &words);
        if problems.is_empty() {
            continue;
        }
        if candidate.role == NameRole::File {
            if reported_path_names.contains(&candidate.name) {
                continue;
            }
            reported_path_names.push(candidate.name.clone());
        }
        for problem in problems {
            if candidate.role == NameRole::File {
                findings.push(Finding {
                    rule: rule.id.clone(),
                    path: file.path.clone(),
                    line: 0,
                    message: format!("path name `{}` {problem}. {}", candidate.name, rule.message),
                    excerpt: String::new(),
                });
            } else {
                let message = format!("`{}` {problem}. {}", candidate.name, rule.message);
                findings.push(Finding::at_line(&rule.id, file, candidate.line, message));
            }
        }
    }
    findings
}

fn name_problems(names: &NamesCheck, words: &[String]) -> Vec<String> {
    let mut problems = Vec::new();
    if let Some(denied) = names
        .denied_words
        .iter()
        .find(|denied| !denied.is_empty() && words.windows(denied.len()).any(|window| window == denied.as_slice()))
    {
        problems.push(format!("uses \"{}\"", denied.join(" ")));
    }
    if let Some(vocabulary) = &names.vocabulary {
        let mut unknown: Vec<&str> = Vec::new();
        for word in words.iter().filter(|word| !vocabulary.contains(*word)) {
            if !unknown.contains(&word.as_str()) {
                unknown.push(word);
            }
        }
        if !unknown.is_empty() {
            let listed: Vec<String> = unknown.iter().map(|word| format!("\"{word}\"")).collect();
            problems.push(format!("uses {}, not in `words`", listed.join(", ")));
        }
    }
    problems
}

fn check_docs(rule: &Rule, docs: &DocsCheck, file: &SourceFile, tree: Option<&SyntaxTree>) -> Vec<Finding> {
    let (Some(tree), Some(language)) = (tree, file.language) else {
        return Vec::new();
    };
    let wanted = DocRequirements {
        roles: &docs.roles,
        params: docs.params,
        exempt: &docs.exempt,
    };
    missing_docs(tree, language, &file.text, &wanted)
        .into_iter()
        .map(|missing| {
            let message = format!("{}. {}", missing.problem, rule.message);
            Finding::at_line(&rule.id, file, missing.line, message)
        })
        .collect()
}

fn swift_target(file: &SourceFile) -> Option<String> {
    if file.language != Some(SupportLang::Swift) {
        return None;
    }
    let components: Vec<&str> = file.path.split('/').collect();
    let sources = components.iter().rposition(|component| *component == "Sources")?;
    (sources + 2 < components.len()).then(|| components[sources + 1].to_string())
}

pub(crate) fn allowed_names_present(names: &NamesCheck, file: &SourceFile, tree: Option<&SyntaxTree>) -> Vec<String> {
    let mut candidates: Vec<DeclaredName> = match (tree, file.language) {
        (Some(tree), Some(language)) => declared_names(tree, language),
        _ => Vec::new(),
    };
    if names.roles.contains(&NameRole::File) {
        candidates.extend(path_names(&file.path));
    }
    candidates
        .into_iter()
        .filter(|candidate| names.roles.contains(&candidate.role) && names.allowed_names.contains(&candidate.name))
        .map(|candidate| candidate.name)
        .collect()
}

fn check_comments(
    rule: &Rule,
    policy: &CommentsCheck,
    file: &SourceFile,
    tree: Option<&SyntaxTree>,
    directives: &AllowDirectives,
) -> Vec<Finding> {
    let Some(tree) = tree else { return Vec::new() };
    let mut leaders: Vec<Comment> = Vec::new();
    let mut previous: Option<(usize, usize)> = None;
    for comment in comments(tree) {
        if directives.is_directive(&comment.text) {
            previous = None;
            continue;
        }
        let column = standalone_line_comment_column(file, &comment);
        let continues = matches!((previous, column), (Some((line, before)), Some(now)) if line + 1 == comment.line && before == now);
        previous = column.map(|column| (comment.line, column));
        if !continues {
            leaders.push(comment);
        }
    }
    leaders
        .into_iter()
        .filter(|comment| {
            !policy
                .allowed
                .iter()
                .any(|allowed| allowed.is_match(comment.text.trim()))
        })
        .map(|comment| Finding::at_line(&rule.id, file, comment.line, rule.message.clone()))
        .collect()
}

fn standalone_line_comment_column(file: &SourceFile, comment: &Comment) -> Option<usize> {
    if !comment.text.starts_with("//") {
        return None;
    }
    let line_start = file.text[..comment.bytes.start]
        .rfind('\n')
        .map_or(0, |index| index + 1);
    let before = &file.text[line_start..comment.bytes.start];
    before.trim().is_empty().then_some(before.len())
}

fn rewritten_tree(pattern: &PatternCheck, file: &SourceFile) -> Option<SyntaxTree> {
    match pattern.macro_calls {
        MacroCalls::AsWritten => None,
        MacroCalls::AsFunctionCalls => file.parse_with_macro_calls_as_function_calls(),
    }
}

pub(crate) fn comment_ranges(pattern: &PatternCheck, tree: Option<&SyntaxTree>) -> Vec<Range<usize>> {
    let Some(tree) = tree else {
        return Vec::new();
    };
    let found = comments(tree).into_iter().map(|comment| comment.bytes);
    match pattern.in_comments {
        CommentReading::Skip => found.collect(),
        CommentReading::Include => Vec::new(),
        CommentReading::Only => {
            let mut code = Vec::new();
            let mut after_last = 0;
            for comment in found {
                code.push(after_last..comment.start);
                after_last = comment.end;
            }
            code.push(after_last..usize::MAX);
            code
        }
    }
}

fn check_pattern(
    rule: &Rule,
    pattern: &PatternCheck,
    file: &SourceFile,
    tree: Option<&SyntaxTree>,
    reached: Option<&Reached>,
) -> Vec<Finding> {
    let rewritten = rewritten_tree(pattern, file);
    let tree = rewritten.as_ref().or(tree);
    let skipped = comment_ranges(pattern, tree);
    let root = tree.map(|tree| tree.root());
    let mut found = match_ranges(pattern, file, root.as_ref(), &skipped);
    if let (Some(reached), Some(root)) = (reached, root.as_ref()) {
        found.extend(reached.call_ranges(root, &file.text, &skipped));
    }
    let mut starts: Vec<usize> = found
        .into_iter()
        .filter(|found| {
            pattern
                .unless
                .as_ref()
                .is_none_or(|unless| !unless.is_match(&lines_spanned(&file.text, found, &skipped)))
        })
        .map(|found| found.start)
        .collect();
    if let Some(within) = &pattern.within {
        let (Some(root), Some(language)) = (root.as_ref(), file.language) else {
            return Vec::new();
        };
        starts.retain(|start| inside_marked_item(within, language, root, *start));
    }
    lines_of(file, &starts)
        .into_iter()
        .map(|line| Finding::at_line(&rule.id, file, line, rule.message.clone()))
        .collect()
}

pub(crate) fn is_item(within: &Within, language: SupportLang, node: &SyntaxNode) -> bool {
    within
        .matchers
        .iter()
        .filter(|(candidate, _)| *candidate == language)
        .any(|(_, matcher)| match matcher {
            ItemMatcher::Kind(kind) => node.matches(kind),
            ItemMatcher::Syntax(syntax) => node.matches(syntax),
        })
}

pub(crate) fn marked(within: &Within, item: &SyntaxNode) -> bool {
    if within.marker.is_none() && within.marker_unless.is_none() {
        return true;
    }
    let head = head_with_attributes(item);
    within.marker.as_ref().is_none_or(|marker| marker.is_match(&head))
        && within
            .marker_unless
            .as_ref()
            .is_none_or(|unless| !unless.is_match(&head))
}

fn inside_marked_item(within: &Within, language: SupportLang, root: &SyntaxNode, start: usize) -> bool {
    let mut around = Vec::new();
    let mut node = root.clone();
    loop {
        let next = node.children().find(|child| child.range().contains(&start));
        let Some(child) = next else { break };
        around.push(child.clone());
        node = child;
    }
    for enclosing in around.iter().rev().filter(|enclosing| enclosing.range().start < start) {
        if is_item(within, language, enclosing) && marked(within, enclosing) {
            return true;
        }
        let stops = within
            .outside
            .iter()
            .any(|(candidate, kind)| *candidate == language && enclosing.matches(kind));
        if stops
            && within
                .outside_marker
                .as_ref()
                .is_none_or(|marker| marker.is_match(&head_with_attributes(enclosing)))
        {
            return false;
        }
    }
    false
}

fn check_required(rule: &Rule, pattern: &PatternCheck, file: &SourceFile, tree: Option<&SyntaxTree>) -> Vec<Finding> {
    let rewritten = rewritten_tree(pattern, file);
    let tree = rewritten.as_ref().or(tree);
    let mut skipped = comment_ranges(pattern, tree);
    skipped.extend(tree.map(string_texts).unwrap_or_default());
    let Some(within) = &pattern.within else {
        let root = tree.map(|tree| tree.root());
        if !match_ranges(pattern, file, root.as_ref(), &skipped).is_empty() {
            return Vec::new();
        }
        return vec![Finding {
            rule: rule.id.clone(),
            path: file.path.clone(),
            line: 0,
            message: format!("nothing here matches `{}`. {}", pattern.source, rule.message),
            excerpt: String::new(),
        }];
    };
    let (Some(tree), Some(language)) = (tree, file.language) else {
        return Vec::new();
    };
    let root = tree.root();
    let mut found: Vec<SyntaxNode> = Vec::new();
    for (_, items) in within.matchers.iter().filter(|(candidate, _)| *candidate == language) {
        match items {
            ItemMatcher::Kind(matcher) => found.extend(root.find_all(matcher).map(|item| item.get_node().clone())),
            ItemMatcher::Syntax(matcher) => found.extend(root.find_all(matcher).map(|item| item.get_node().clone())),
        }
    }
    found
        .iter()
        .filter(|item| marked(within, item))
        .filter(|item| match_ranges(pattern, file, Some(item), &skipped).is_empty())
        .map(|item| {
            let message = format!(
                "nothing in this `{}` matches `{}`. {}",
                within.source, pattern.source, rule.message
            );
            Finding::at_line(&rule.id, file, line_of(item), message)
        })
        .collect()
}

const ATTRIBUTE_KINDS: &[&str] = &["attribute_item", "attribute", "decorator"];

fn head_with_attributes(item: &SyntaxNode) -> String {
    let mut parts: Vec<String> = item
        .prev_all()
        .take_while(|sibling| {
            let kind = sibling.kind();
            ATTRIBUTE_KINDS.contains(&kind.as_ref()) || COMMENT_KINDS.contains(&kind.as_ref())
        })
        .filter(|sibling| ATTRIBUTE_KINDS.contains(&sibling.kind().as_ref()))
        .map(|sibling| sibling.text().to_string())
        .collect();
    parts.reverse();
    let text = item.text();
    let head = match item.field("body") {
        Some(body) => &text[..body.range().start - item.range().start],
        None => &text[..],
    };
    parts.push(head.to_string());
    parts.join("\n")
}

pub(crate) fn match_ranges(
    pattern: &PatternCheck,
    file: &SourceFile,
    node: Option<&SyntaxNode>,
    skipped: &[Range<usize>],
) -> Vec<Range<usize>> {
    match &pattern.matcher {
        PatternMatcher::Syntax(compiled) => {
            let (Some(node), Some(language)) = (node, file.language) else {
                return Vec::new();
            };
            let Some((_, matcher)) = compiled.iter().find(|(candidate, _)| *candidate == language) else {
                return Vec::new();
            };
            node.find_all(matcher).map(|found| found.get_node().range()).collect()
        }
        PatternMatcher::Text(regex) => {
            let range = node.map_or(0..file.text.len(), |node| node.range());
            regex
                .find_iter(&file.text[range.clone()])
                .map(|found| range.start + found.start()..range.start + found.end())
                .filter(|found| !skipped.iter().any(|skip| skip.contains(&found.start)))
                .collect()
        }
    }
}

fn lines_spanned(text: &str, found: &Range<usize>, skipped: &[Range<usize>]) -> String {
    let end = if found.end > found.start && text[..found.end].ends_with('\n') {
        found.end - 1
    } else {
        found.end
    };
    let first = text[..found.start].rfind('\n').map_or(0, |newline| newline + 1);
    let last = text[end..].find('\n').map_or(text.len(), |newline| end + newline);
    let mut lines = text.as_bytes()[first..last].to_vec();
    for skip in skipped {
        let (start, stop) = (skip.start.max(first), skip.end.min(last));
        if start < stop {
            for byte in &mut lines[start - first..stop - first] {
                if *byte != b'\n' {
                    *byte = b' ';
                }
            }
        }
    }
    String::from_utf8_lossy(&lines).into_owned()
}

fn lines_of(file: &SourceFile, starts: &[usize]) -> Vec<usize> {
    starts
        .iter()
        .map(|start| file.text[..*start].matches('\n').count() + 1)
        .collect()
}

pub(crate) fn check_paths(rule: &Rule, policy: &FilesCheck, paths: &[String]) -> Vec<Finding> {
    let governed: Vec<&String> = paths.iter().filter(|path| rule.governs(path)).collect();
    let mut findings: Vec<Finding> = governed
        .iter()
        .filter(|path| {
            policy
                .allowed
                .as_ref()
                .is_some_and(|allowed| !allowed.is_match(path.as_str()))
        })
        .map(|path| Finding {
            rule: rule.id.clone(),
            path: (*path).clone(),
            line: 0,
            message: rule.message.clone(),
            excerpt: String::new(),
        })
        .collect();
    if let Some(limit) = policy.max_per_directory {
        let mut per_directory: BTreeMap<&str, usize> = BTreeMap::new();
        for path in &governed {
            let directory = path.rsplit_once('/').map_or("", |(directory, _)| directory);
            *per_directory.entry(directory).or_insert(0) += 1;
        }
        for (directory, count) in per_directory.into_iter().filter(|(_, count)| *count > limit) {
            findings.push(Finding {
                rule: rule.id.clone(),
                path: if directory.is_empty() {
                    ".".to_string()
                } else {
                    directory.to_string()
                },
                line: 0,
                message: format!("{count} files here, limit is {limit}. {}", rule.message),
                excerpt: String::new(),
            });
        }
    }
    findings
}

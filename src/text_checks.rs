use std::collections::BTreeMap;

use globset::GlobBuilder;

use crate::finding::Finding;
use crate::readable_text::{Term, code_spans_matching, line_at, named_regions, passages, unpaired_terms};
use crate::rule::{ExistsCheck, Rule, TermsCheck};
use crate::source::{SourceFile, SyntaxTree};

pub(crate) fn check_terms(
    rule: &Rule,
    terms: &TermsCheck,
    file: &SourceFile,
    tree: Option<&SyntaxTree>,
) -> Vec<Finding> {
    let glossary: Vec<Term> = terms.names.iter().map(|(term, name)| Term { term, name }).collect();
    let first_form = terms.forms.first();
    let mut findings = Vec::new();
    for passage in passages(file, tree, terms.reading) {
        let skipped = terms
            .skip_code_spans
            .as_ref()
            .map(|inner| code_spans_matching(passage.text, inner))
            .unwrap_or_default();
        for unpaired in unpaired_terms(passage.text, &glossary, &terms.forms, &skipped) {
            let written = first_form.map_or_else(String::new, |form| {
                format!(
                    "{}{}{}",
                    form.before.replace("{name}", unpaired.term.name),
                    unpaired.term.term,
                    form.after.replace("{name}", unpaired.term.name)
                )
            });
            let line = line_at(&file.text, passage.start + unpaired.offset);
            let message = format!(
                "`{}` is written without its name; write `{written}`. {}",
                unpaired.term.term, rule.message
            );
            findings.push(Finding::at_line(&rule.id, file, line, message));
        }
    }
    findings
}

pub(crate) fn check_exists(
    rule: &Rule,
    exists: &ExistsCheck,
    file: &SourceFile,
    tree: Option<&SyntaxTree>,
    existing: &[String],
) -> Vec<Finding> {
    let mut known: BTreeMap<String, bool> = BTreeMap::new();
    let mut findings = Vec::new();
    for passage in passages(file, tree, exists.reading) {
        for region in named_regions(passage.text, &exists.regex, exists.each.as_ref()) {
            if region.names.len() < exists.min {
                let line = line_at(&file.text, passage.start + region.offset);
                let shown: String = region.text.trim().chars().take(60).collect();
                let message = format!(
                    "`{shown}` names {} of the at least {} expected. {}",
                    region.names.len(),
                    exists.min,
                    rule.message
                );
                findings.push(Finding::at_line(&rule.id, file, line, message));
            }
            for (offset, name) in &region.names {
                if exists.ignore.contains(name) {
                    continue;
                }
                let pattern = exists
                    .path
                    .replace("{name}", &globset::escape(name).replace('\\', "\\\\"));
                let found = *known
                    .entry(pattern.clone())
                    .or_insert_with(|| any_path_matches(&pattern, existing));
                if !found {
                    let line = line_at(&file.text, passage.start + offset);
                    let message = format!("`{name}` names no file: nothing matches `{pattern}`. {}", rule.message);
                    findings.push(Finding::at_line(&rule.id, file, line, message));
                }
            }
        }
    }
    findings
}

fn any_path_matches(pattern: &str, existing: &[String]) -> bool {
    let matcher = GlobBuilder::new(pattern)
        .literal_separator(true)
        .backslash_escape(true)
        .build()
        .expect("the path compiled with a plain name, and names are escaped")
        .compile_matcher();
    existing.iter().any(|path| matcher.is_match(path))
}

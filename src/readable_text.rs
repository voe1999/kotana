use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;
use serde::Deserialize;

use crate::comments::comments;
use crate::source::{SourceFile, SyntaxTree};

#[derive(Deserialize, Default, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Reading {
    #[default]
    Comments,
    All,
}

pub(crate) struct Passage<'file> {
    pub text: &'file str,
    pub start: usize,
}

pub(crate) fn passages<'file>(
    file: &'file SourceFile,
    tree: Option<&SyntaxTree>,
    reading: Reading,
) -> Vec<Passage<'file>> {
    match (tree, reading) {
        (Some(tree), Reading::Comments) => comments(tree)
            .into_iter()
            .map(|comment| Passage {
                text: &file.text[comment.bytes.clone()],
                start: comment.bytes.start,
            })
            .collect(),
        _ => vec![Passage {
            text: &file.text,
            start: 0,
        }],
    }
}

pub(crate) fn line_at(text: &str, offset: usize) -> usize {
    text[..offset].matches('\n').count() + 1
}

static CODE_SPAN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"`[^`\n]+`").expect("static regex"));

pub(crate) fn code_spans_matching(text: &str, inner: &Regex) -> Vec<Range<usize>> {
    CODE_SPAN
        .find_iter(text)
        .filter(|span| inner.is_match(&span.as_str()[1..span.len() - 1]))
        .map(|span| span.range())
        .collect()
}

pub(crate) struct Term<'glossary> {
    pub term: &'glossary str,
    pub name: &'glossary str,
}

pub(crate) struct Form {
    pub before: String,
    pub after: String,
}

pub(crate) struct UnpairedTerm<'glossary> {
    pub offset: usize,
    pub term: Term<'glossary>,
}

pub(crate) fn unpaired_terms<'glossary>(
    text: &str,
    terms: &[Term<'glossary>],
    forms: &[Form],
    skipped: &[Range<usize>],
) -> Vec<UnpairedTerm<'glossary>> {
    let mut by_length: Vec<&Term> = terms.iter().collect();
    by_length.sort_by_key(|term| std::cmp::Reverse(term.term.len()));
    let mut unpaired = Vec::new();
    let mut at = 0;
    while at < text.len() {
        let rest = &text[at..];
        let Some(found) = by_length
            .iter()
            .find(|term| !term.term.is_empty() && rest.starts_with(term.term))
        else {
            at += rest.chars().next().map_or(1, char::len_utf8);
            continue;
        };
        let end = at + found.term.len();
        let quoted = skipped.iter().any(|span| span.contains(&at));
        let paired = forms.iter().any(|form| {
            text[..at].ends_with(&form.before.replace("{name}", found.name))
                && text[end..].starts_with(&form.after.replace("{name}", found.name))
        });
        if !quoted && !paired {
            unpaired.push(UnpairedTerm {
                offset: at,
                term: Term {
                    term: found.term,
                    name: found.name,
                },
            });
        }
        at = end;
    }
    unpaired
}

pub(crate) struct NamedRegion {
    pub offset: usize,
    pub text: String,
    pub names: Vec<(usize, String)>,
}

pub(crate) fn named_regions(text: &str, regions: &Regex, each: Option<&Regex>) -> Vec<NamedRegion> {
    let mut found = Vec::new();
    for captures in regions.captures_iter(text) {
        let region = if captures.len() > 1 {
            captures.get(1)
        } else {
            captures.get(0)
        };
        let Some(region) = region else { continue };
        let names = match each {
            None => vec![(region.start(), region.as_str().to_string())],
            Some(each) => each
                .captures_iter(region.as_str())
                .filter_map(|inner| if inner.len() > 1 { inner.get(1) } else { inner.get(0) })
                .map(|name| (region.start() + name.start(), name.as_str().to_string()))
                .collect(),
        };
        found.push(NamedRegion {
            offset: region.start(),
            text: region.as_str().to_string(),
            names,
        });
    }
    found
}

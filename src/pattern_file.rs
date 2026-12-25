use anyhow::{Result, bail};
use ast_grep_core::Pattern;
use ast_grep_core::matcher::KindMatcher;
use ast_grep_language::SupportLang;
use regex::Regex;
use serde::Deserialize;

use crate::rule::{CommentReading, ItemMatcher, MacroCalls, PatternCheck, PatternMatcher, Within};
use crate::rule_file::OneOrMany;
use crate::source::{contains_macro_call, language_named, macro_calls_as_function_calls};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PatternFile {
    syntax: Option<String>,
    regex: Option<String>,
    lang: Option<String>,
    in_comments: Option<InComments>,
    within: Option<OneOrMany>,
    marker: Option<String>,
    marker_unless: Option<String>,
    outside: Option<Vec<String>>,
    outside_marker: Option<String>,
    selector: Option<String>,
    unless: Option<String>,
    through_calls: Option<Vec<String>>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum InComments {
    Flag(bool),
    Word(String),
}

fn comment_reading(in_comments: Option<InComments>, matcher: &PatternMatcher) -> Result<CommentReading> {
    let reading = match in_comments {
        None | Some(InComments::Flag(false)) => CommentReading::Skip,
        Some(InComments::Flag(true)) => CommentReading::Include,
        Some(InComments::Word(word)) if word == "only" => CommentReading::Only,
        Some(InComments::Word(word)) => bail!("`in_comments` is true, false or \"only\", not \"{word}\""),
    };
    if reading == CommentReading::Only && !matches!(matcher, PatternMatcher::Text(_)) {
        bail!("`in_comments = \"only\"` reads comment text, so it needs a `regex`");
    }
    Ok(reading)
}

pub(crate) fn compile_pattern(pattern: PatternFile, table: &str) -> Result<PatternCheck> {
    let source = pattern
        .syntax
        .clone()
        .or_else(|| pattern.regex.clone())
        .unwrap_or_default();
    let within_items = pattern.within.map(OneOrMany::into_vec);
    let language = pattern.lang.as_deref().map(language_named).transpose()?;
    let macro_calls = if language == Some(SupportLang::Rust)
        && pattern
            .syntax
            .iter()
            .chain(within_items.iter().flatten())
            .any(|text| contains_macro_call(text))
    {
        MacroCalls::AsFunctionCalls
    } else {
        MacroCalls::AsWritten
    };
    let matcher = match (pattern.syntax, pattern.regex) {
        (Some(syntax), None) => {
            let Some(language) = language else {
                bail!("a `syntax` pattern needs `lang`");
            };
            PatternMatcher::Syntax(compile_syntax(
                &syntax,
                pattern.selector.as_deref(),
                language,
                macro_calls,
            )?)
        }
        (None, Some(_)) if pattern.selector.is_some() => bail!("`selector` picks a node of a `syntax` pattern"),
        (None, Some(regex)) => PatternMatcher::Text(Regex::new(&regex)?),
        _ => bail!("{table} needs exactly one of `syntax` or `regex`"),
    };
    let within = match within_items {
        None => {
            if pattern.marker.is_some() {
                bail!("`marker` narrows `within`; add `within`");
            }
            if pattern.marker_unless.is_some() {
                bail!("`marker_unless` narrows `within`; add `within`");
            }
            if pattern.outside.is_some() {
                bail!("`outside` narrows `within`; add `within`");
            }
            if pattern.outside_marker.is_some() {
                bail!("`outside_marker` narrows `outside`; add `outside`");
            }
            None
        }
        Some(items) => {
            let Some(language) = language else {
                bail!("`within` needs `lang`");
            };
            if items.is_empty() {
                bail!("`within` needs at least one kind or pattern");
            }
            if pattern.outside.is_some() && table != "[pattern]" {
                bail!("`outside` belongs to [pattern]");
            }
            if pattern.outside_marker.is_some() && pattern.outside.is_none() {
                bail!("`outside_marker` narrows `outside`; add `outside`");
            }
            let mut matchers = Vec::new();
            for item in &items {
                matchers.extend(compile_items(item, language, macro_calls)?);
            }
            let mut outside = Vec::new();
            for kind in pattern.outside.unwrap_or_default() {
                outside.extend(compile_kinds(&kind, "outside", language)?);
            }
            Some(Within {
                matchers,
                source: items.join("` or `"),
                marker: pattern.marker.as_deref().map(Regex::new).transpose()?,
                marker_unless: pattern.marker_unless.as_deref().map(Regex::new).transpose()?,
                outside,
                outside_marker: pattern.outside_marker.as_deref().map(Regex::new).transpose()?,
            })
        }
    };
    if pattern.unless.is_some() && table != "[pattern]" {
        bail!("`unless` belongs to [pattern]");
    }
    let unless = pattern.unless.as_deref().map(Regex::new).transpose()?;
    let through_calls = compile_through_calls(pattern.through_calls, table, language)?;
    let in_comments = comment_reading(pattern.in_comments, &matcher)?;
    Ok(PatternCheck {
        source,
        matcher,
        in_comments,
        macro_calls,
        within,
        unless,
        through_calls,
    })
}

fn compile_through_calls(
    kinds: Option<Vec<String>>,
    table: &str,
    language: Option<SupportLang>,
) -> Result<Vec<(SupportLang, KindMatcher)>> {
    let Some(kinds) = kinds else {
        return Ok(Vec::new());
    };
    if table != "[pattern]" {
        bail!("`through_calls` belongs to [pattern]");
    }
    let Some(language) = language else {
        bail!("`through_calls` needs `lang`");
    };
    if kinds.is_empty() {
        bail!("`through_calls` needs at least one kind of function");
    }
    let mut compiled = Vec::new();
    for kind in kinds {
        compiled.extend(compile_kinds(&kind, "through_calls", language)?);
    }
    Ok(compiled)
}

fn languages_for(language: SupportLang) -> Vec<SupportLang> {
    if language == SupportLang::TypeScript {
        vec![SupportLang::TypeScript, SupportLang::Tsx]
    } else {
        vec![language]
    }
}

fn pattern_source(syntax: &str, macro_calls: MacroCalls) -> String {
    match macro_calls {
        MacroCalls::AsWritten => syntax.to_string(),
        MacroCalls::AsFunctionCalls => macro_calls_as_function_calls(syntax),
    }
}

fn compile_syntax(
    syntax: &str,
    selector: Option<&str>,
    language: SupportLang,
    macro_calls: MacroCalls,
) -> Result<Vec<(SupportLang, Pattern)>> {
    let source = pattern_source(syntax, macro_calls);
    let build = |candidate: SupportLang| match selector {
        None => Pattern::try_new(&source, candidate),
        Some(selector) => Pattern::contextual(&source, selector, candidate),
    };
    let primary = build(language).map_err(|error| match selector {
        None => anyhow::anyhow!("pattern `{syntax}` does not parse: {error}"),
        Some(selector) => anyhow::anyhow!(
            "pattern `{syntax}` with `selector = \"{selector}\"` does not compile: {error}; `kotana tree <file>` shows the kinds"
        ),
    })?;
    let mut compiled = vec![(language, primary)];
    for extra in languages_for(language).into_iter().skip(1) {
        if let Ok(pattern) = build(extra) {
            compiled.push((extra, pattern));
        }
    }
    Ok(compiled)
}

fn compile_items(
    within: &str,
    language: SupportLang,
    macro_calls: MacroCalls,
) -> Result<Vec<(SupportLang, ItemMatcher)>> {
    let is_kind = within
        .chars()
        .all(|character| character.is_ascii_lowercase() || character == '_');
    if !is_kind {
        return Ok(compile_syntax(within, None, language, macro_calls)?
            .into_iter()
            .map(|(language, pattern)| (language, ItemMatcher::Syntax(pattern)))
            .collect());
    }
    Ok(compile_kinds(within, "within", language)?
        .into_iter()
        .map(|(language, matcher)| (language, ItemMatcher::Kind(matcher)))
        .collect())
}

fn compile_kinds(kind: &str, key: &str, language: SupportLang) -> Result<Vec<(SupportLang, KindMatcher)>> {
    languages_for(language)
        .into_iter()
        .map(|candidate| {
            KindMatcher::try_new(kind, candidate)
                .map(|matcher| (candidate, matcher))
                .map_err(|_| {
                    anyhow::anyhow!(
                        "`{key} = \"{kind}\"` is not a syntax node kind; `kotana tree <file>` shows the kinds"
                    )
                })
        })
        .collect()
}

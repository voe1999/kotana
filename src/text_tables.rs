use std::collections::BTreeMap;

use anyhow::{Context, Result, bail};
use regex::Regex;
use serde::Deserialize;

use crate::readable_text::{Form, Reading};
use crate::rule::{ExistsCheck, TermsCheck};
use crate::rule_file::compile_globs;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TermsFile {
    names: BTreeMap<String, String>,
    forms: Option<Vec<String>>,
    skip_code_spans: Option<String>,
    #[serde(default)]
    read: Reading,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ExistsFile {
    regex: String,
    each: Option<String>,
    path: String,
    #[serde(default)]
    ignore: Vec<String>,
    #[serde(default)]
    min: usize,
    #[serde(default)]
    read: Reading,
}

pub(crate) fn compile_terms(terms: TermsFile) -> Result<TermsCheck> {
    if terms.names.is_empty() {
        bail!("[terms] needs `names`: each term and the name written in front of it");
    }
    let forms = terms
        .forms
        .unwrap_or_else(|| vec!["{name}/{term}".to_string()])
        .iter()
        .map(|form| match form.split("{term}").collect::<Vec<_>>().as_slice() {
            [before, after] => Ok(Form {
                before: before.to_string(),
                after: after.to_string(),
            }),
            _ => bail!("each of `forms` holds `{{term}}` once; `{form}` does not"),
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(TermsCheck {
        names: terms.names.into_iter().collect(),
        forms,
        skip_code_spans: terms.skip_code_spans.as_deref().map(compile_regex).transpose()?,
        reading: terms.read,
    })
}

pub(crate) fn compile_exists(exists: ExistsFile) -> Result<ExistsCheck> {
    if !exists.path.contains("{name}") {
        bail!("[exists] `path` needs `{{name}}` where each name goes, such as \"**/{{name}}\"");
    }
    compile_globs(&[exists.path.replace("{name}", "name")])?;
    Ok(ExistsCheck {
        regex: compile_regex(&exists.regex)?,
        each: exists.each.as_deref().map(compile_regex).transpose()?,
        path: exists.path,
        ignore: exists.ignore,
        min: exists.min,
        reading: exists.read,
    })
}

fn compile_regex(source: &str) -> Result<Regex> {
    Regex::new(source).with_context(|| format!("bad regex `{source}`"))
}

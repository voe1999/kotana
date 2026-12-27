use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::{Context, Result, bail};
use globset::{Glob, GlobBuilder, GlobMatcher, GlobSet, GlobSetBuilder};
use regex::Regex;
use serde::Deserialize;

use crate::declared_names::{ALL_NAME_ROLES, NameRole, words_of};
use crate::deployment::compile_minimums;
use crate::doc_comments::DOCUMENTED_ROLES;
use crate::pattern_file::{PatternFile, compile_pattern};
use crate::rule::{Check, CommentsCheck, DocsCheck, Example, FilesCheck, ModuleName, NamesCheck, Rule, SignalsCheck};
use crate::source::language_named;
use crate::text_tables::{ExistsFile, TermsFile, compile_exists, compile_terms};
use crate::unit_tables::{ForbidFile, LayersFile, UniqueFile, compile_forbid, compile_layers, compile_unique};

#[derive(Deserialize)]
#[serde(untagged)]
pub(crate) enum OneOrMany {
    One(String),
    Many(Vec<String>),
}

impl OneOrMany {
    pub(crate) fn into_vec(self) -> Vec<String> {
        match self {
            OneOrMany::One(single) => vec![single],
            OneOrMany::Many(several) => several,
        }
    }
}

pub(crate) fn one_or_many<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Vec<String>, D::Error> {
    Ok(OneOrMany::deserialize(deserializer)?.into_vec())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RuleFile {
    message: String,
    #[serde(default, deserialize_with = "one_or_many")]
    include: Vec<String>,
    #[serde(default, deserialize_with = "one_or_many")]
    exclude: Vec<String>,
    deployment_target: Option<BTreeMap<String, String>>,
    #[serde(default, deserialize_with = "one_or_many")]
    depends_on: Vec<String>,
    #[serde(default)]
    containing: BTreeMap<String, String>,
    #[serde(default)]
    example: Vec<ExampleFile>,
    names: Option<NamesFile>,
    comments: Option<CommentsFile>,
    pattern: Option<PatternFile>,
    required: Option<PatternFile>,
    files: Option<FilesFile>,
    layers: Option<LayersFile>,
    forbid: Option<ForbidFile>,
    signals: Option<SignalsCheck>,
    docs: Option<DocsFile>,
    terms: Option<TermsFile>,
    exists: Option<ExistsFile>,
    unique: Option<UniqueFile>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExampleFile {
    lang: Option<String>,
    path: Option<String>,
    #[serde(default, deserialize_with = "one_or_many")]
    bad: Vec<String>,
    #[serde(default, deserialize_with = "one_or_many")]
    good: Vec<String>,
    #[serde(default)]
    files: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NamesFile {
    #[serde(default)]
    deny: Vec<String>,
    #[serde(default)]
    module_name: ModuleName,
    #[serde(default)]
    allow: Vec<String>,
    roles: Option<Vec<NameRole>>,
    words: Option<Vec<String>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CommentsFile {
    #[serde(default)]
    allow: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DocsFile {
    roles: Option<Vec<NameRole>>,
    #[serde(default = "documents_parameters")]
    params: bool,
    #[serde(default)]
    exempt: Vec<String>,
}

fn documents_parameters() -> bool {
    true
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FilesFile {
    allow: Option<OneOrMany>,
    max_per_directory: Option<usize>,
}

pub(crate) fn load_rules(directory: &Path, relative_directory: &str) -> Result<Vec<Rule>> {
    if !directory.is_dir() {
        return Ok(Vec::new());
    }
    let mut paths: Vec<_> = std::fs::read_dir(directory)?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().is_some_and(|extension| extension == "toml"))
        .collect();
    paths.sort();
    paths
        .iter()
        .map(|path| {
            let id = path
                .file_stem()
                .map(|stem| stem.to_string_lossy().to_string())
                .unwrap_or_default();
            let text = std::fs::read_to_string(path)?;
            let source_path = format!("{relative_directory}/{id}.toml");
            parse_rule(&id, &source_path, &text).with_context(|| format!("in {source_path}"))
        })
        .collect()
}

pub(crate) fn parse_rule(id: &str, source_path: &str, text: &str) -> Result<Rule> {
    let file: RuleFile = toml::from_str(text)?;
    let checks = [
        file.names.is_some(),
        file.comments.is_some(),
        file.pattern.is_some(),
        file.required.is_some(),
        file.files.is_some(),
        file.layers.is_some(),
        file.forbid.is_some(),
        file.signals.is_some(),
        file.docs.is_some(),
        file.terms.is_some(),
        file.exists.is_some(),
        file.unique.is_some(),
    ];
    if checks.iter().filter(|present| **present).count() != 1 {
        bail!(
            "a rule needs exactly one of [names], [comments], [docs], [pattern], [required], [terms], [exists], [files], [layers], [forbid], [unique], [signals]"
        );
    }
    let check = if let Some(names) = file.names {
        if names.deny.is_empty() && names.words.is_none() && names.module_name == ModuleName::Allowed {
            bail!("[names] needs `deny` words, a `words` vocabulary, or `module_name = \"forbidden\"`");
        }
        Check::Names(NamesCheck {
            denied_words: names.deny.iter().map(|word| words_of(word)).collect(),
            vocabulary: names.words.as_deref().map(vocabulary).transpose()?,
            allowed_names: names.allow,
            roles: names.roles.unwrap_or_else(|| ALL_NAME_ROLES.to_vec()),
            module_name: names.module_name,
        })
    } else if let Some(comments) = file.comments {
        Check::Comments(CommentsCheck {
            allowed: compile_regexes(&comments.allow)?,
        })
    } else if let Some(pattern) = file.pattern {
        Check::Pattern(compile_pattern(pattern, "[pattern]")?)
    } else if let Some(required) = file.required {
        Check::Required(compile_pattern(required, "[required]")?)
    } else if let Some(files) = file.files {
        if file.include.is_empty() {
            bail!("[files] needs `include` to say which files it governs");
        }
        if files.allow.is_none() && files.max_per_directory.is_none() {
            bail!("[files] needs `allow` (an allowlist, may be empty) or `max_per_directory`");
        }
        Check::Files(FilesCheck {
            allowed: files.allow.map(|allow| compile_globs(&allow.into_vec())).transpose()?,
            max_per_directory: files.max_per_directory,
        })
    } else if let Some(layers) = file.layers {
        Check::Layers(compile_layers(layers)?)
    } else if let Some(forbid) = file.forbid {
        Check::Forbid(compile_forbid(forbid)?)
    } else if let Some(signals) = file.signals {
        if signals.file_lines.is_none() && signals.type_members.is_none() {
            bail!("[signals] needs `file_lines`, `type_members`, or both");
        }
        Check::Signals(signals)
    } else if let Some(docs) = file.docs {
        Check::Docs(compile_docs(docs)?)
    } else if let Some(terms) = file.terms {
        Check::Terms(compile_terms(terms)?)
    } else if let Some(exists) = file.exists {
        Check::Exists(compile_exists(exists)?)
    } else if let Some(unique) = file.unique {
        Check::Unique(compile_unique(unique)?)
    } else {
        unreachable!("exactly one check is present")
    };
    let examples = compile_examples(file.example, &check)?;
    let deployment_target = file.deployment_target.as_ref().map(compile_minimums).transpose()?;
    if deployment_target.is_some() && !check.reads_each_file() {
        bail!("`deployment_target` works only with a check that reads each file on its own");
    }
    if !file.depends_on.is_empty() && !check.reads_each_file() {
        bail!("`depends_on` works only with a check that reads each file on its own");
    }
    if file.depends_on.iter().any(|package| package.trim().is_empty()) {
        bail!("`depends_on` names packages, such as \"react\"; an entry is empty");
    }
    let containing = compile_containing(&file.containing, &check)?;
    Ok(Rule {
        id: id.to_string(),
        message: file.message,
        source_path: source_path.to_string(),
        built_in: false,
        include: if file.include.is_empty() {
            None
        } else {
            Some(compile_globs(&file.include)?)
        },
        exclude: compile_globs(&file.exclude)?,
        deployment_target,
        depends_on: file.depends_on,
        containing,
        examples,
        check,
    })
}

fn compile_containing(held: &BTreeMap<String, String>, check: &Check) -> Result<Vec<(GlobMatcher, Regex)>> {
    if !held.is_empty() && !check.reads_each_file() {
        bail!("`containing` works only with a check that reads each file on its own");
    }
    held.iter()
        .map(|(glob, text)| Ok((compile_glob(glob)?.compile_matcher(), Regex::new(text)?)))
        .collect()
}

fn compile_examples(examples: Vec<ExampleFile>, check: &Check) -> Result<Vec<Example>> {
    let examples = examples
        .into_iter()
        .map(|example| {
            Ok(Example {
                language: example.lang.as_deref().map(language_named).transpose()?,
                path: example.path,
                files: example.files,
                bad: example.bad,
                good: example.good,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let needs_proof = !matches!(check, Check::Layers(_) | Check::Forbid(_) | Check::Unique(_));
    if needs_proof && examples.iter().all(|example| example.bad.is_empty()) {
        bail!("add an [[example]] with `bad` code the rule must catch");
    }
    if !matches!(
        check,
        Check::Files(_) | Check::Layers(_) | Check::Forbid(_) | Check::Unique(_)
    ) && examples
        .iter()
        .any(|example| example.language.is_none() && example.path.is_none())
    {
        bail!("every [[example]] needs `lang` (rust, swift, ts, tsx or js) or a `path` such as \"notes.md\"");
    }
    if !matches!(check, Check::Exists(_)) && examples.iter().any(|example| !example.files.is_empty()) {
        bail!("an [[example]] lists `files` only for [exists], as the files that exist");
    }
    Ok(examples)
}

fn compile_docs(docs: DocsFile) -> Result<DocsCheck> {
    let roles = docs.roles.unwrap_or_else(|| DOCUMENTED_ROLES.to_vec());
    if let Some(role) = roles.iter().find(|role| !DOCUMENTED_ROLES.contains(role)) {
        bail!(
            "[docs] checks the roles type, function, variable and field; `{}` is not one of them",
            format!("{role:?}").to_lowercase()
        );
    }
    Ok(DocsCheck {
        roles,
        params: docs.params,
        exempt: docs.exempt,
    })
}

fn vocabulary(entries: &[String]) -> Result<BTreeSet<String>> {
    entries
        .iter()
        .map(|entry| match words_of(entry).as_slice() {
            [word] => Ok(word.clone()),
            _ => bail!("`words` lists single words; `{entry}` is not one word"),
        })
        .collect()
}

fn compile_regexes(sources: &[String]) -> Result<Vec<Regex>> {
    sources
        .iter()
        .map(|source| Regex::new(source).with_context(|| format!("bad regex `{source}`")))
        .collect()
}

fn compile_glob(glob: &str) -> Result<Glob> {
    GlobBuilder::new(glob)
        .literal_separator(true)
        .build()
        .with_context(|| format!("bad glob `{glob}`"))
}

pub(crate) fn compile_globs(globs: &[String]) -> Result<GlobSet> {
    let mut builder = GlobSetBuilder::new();
    for glob in globs {
        builder.add(compile_glob(glob)?);
    }
    Ok(builder.build()?)
}

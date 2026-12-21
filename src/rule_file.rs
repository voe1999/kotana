use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::{Context, Result, bail};
use ast_grep_core::Pattern;
use ast_grep_core::matcher::KindMatcher;
use ast_grep_language::SupportLang;
use globset::{GlobBuilder, GlobSet, GlobSetBuilder};
use regex::Regex;
use serde::Deserialize;

use crate::declared_names::{ALL_NAME_ROLES, NameRole, words_of};
use crate::rule::{
    Check, CommentsCheck, ConditionalImports, DevDependencies, Example, FilesCheck, ForbidCheck, ItemMatcher,
    LayersCheck, MacroCalls, ModuleName, NamePatterns, NamesCheck, PathUnit, PatternCheck, PatternMatcher, Reach, Rule,
    Siblings, SignalsCheck, TypeReferences, UnitSettings, Unlisted, Within,
};
use crate::source::{contains_macro_call, language_named, macro_calls_as_function_calls};

#[derive(Deserialize)]
#[serde(untagged)]
enum OneOrMany {
    One(String),
    Many(Vec<String>),
}

impl OneOrMany {
    fn into_vec(self) -> Vec<String> {
        match self {
            OneOrMany::One(single) => vec![single],
            OneOrMany::Many(several) => several,
        }
    }
}

fn one_or_many<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Vec<String>, D::Error> {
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
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CommentsFile {
    #[serde(default)]
    allow: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PatternFile {
    syntax: Option<String>,
    regex: Option<String>,
    lang: Option<String>,
    #[serde(default)]
    in_comments: bool,
    within: Option<String>,
    marker: Option<String>,
    selector: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FilesFile {
    allow: Option<OneOrMany>,
    max_per_directory: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LayersFile {
    #[serde(default)]
    order: Vec<OneOrMany>,
    #[serde(default)]
    siblings: Siblings,
    #[serde(default)]
    unlisted: Unlisted,
    #[serde(default)]
    dev_dependencies: DevDependencies,
    #[serde(default)]
    units: BTreeMap<String, String>,
    #[serde(default)]
    may_use: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    may_use_reach: Reach,
    forbid: Option<toml::Value>,
    #[serde(default)]
    type_references: TypeReferences,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ForbidFile {
    #[serde(deserialize_with = "one_or_many")]
    from: Vec<String>,
    #[serde(deserialize_with = "one_or_many")]
    to: Vec<String>,
    #[serde(default)]
    transitive: bool,
    #[serde(default)]
    conditional_imports: ConditionalImports,
    #[serde(default)]
    dev_dependencies: DevDependencies,
    #[serde(default)]
    units: BTreeMap<String, String>,
    #[serde(default)]
    type_references: TypeReferences,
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
    ];
    if checks.iter().filter(|present| **present).count() != 1 {
        bail!(
            "a rule needs exactly one of [names], [comments], [pattern], [required], [files], [layers], [forbid], [signals]"
        );
    }
    let check = if let Some(names) = file.names {
        if names.deny.is_empty() && names.module_name == ModuleName::Allowed {
            bail!("[names] needs `deny` words, `module_name = \"forbidden\"`, or both");
        }
        Check::Names(NamesCheck {
            denied_words: names.deny.iter().map(|word| words_of(word)).collect(),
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
    } else {
        unreachable!("exactly one check is present")
    };
    let examples = file
        .example
        .into_iter()
        .map(|example| {
            Ok(Example {
                language: example.lang.as_deref().map(language_named).transpose()?,
                path: example.path,
                bad: example.bad,
                good: example.good,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let needs_proof = !matches!(check, Check::Layers(_) | Check::Forbid(_));
    if needs_proof && examples.iter().all(|example| example.bad.is_empty()) {
        bail!("add an [[example]] with `bad` code the rule must catch");
    }
    if !matches!(check, Check::Files(_) | Check::Layers(_) | Check::Forbid(_))
        && examples.iter().any(|example| example.language.is_none())
    {
        bail!("every [[example]] needs `lang` (rust, swift, ts, tsx or js)");
    }
    Ok(Rule {
        id: id.to_string(),
        message: file.message,
        source_path: source_path.to_string(),
        include: if file.include.is_empty() {
            None
        } else {
            Some(compile_globs(&file.include)?)
        },
        exclude: compile_globs(&file.exclude)?,
        examples,
        check,
    })
}

fn compile_pattern(pattern: PatternFile, table: &str) -> Result<PatternCheck> {
    let source = pattern
        .syntax
        .clone()
        .or_else(|| pattern.regex.clone())
        .unwrap_or_default();
    let language = pattern.lang.as_deref().map(language_named).transpose()?;
    let macro_calls = if language == Some(SupportLang::Rust)
        && [&pattern.syntax, &pattern.within]
            .into_iter()
            .flatten()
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
    let within = match pattern.within {
        None => {
            if pattern.marker.is_some() {
                bail!("`marker` narrows `within`; add `within`");
            }
            None
        }
        Some(_) if table != "[required]" => bail!("`within` belongs to [required]"),
        Some(within) => {
            let Some(language) = language else {
                bail!("`within` needs `lang`");
            };
            Some(Within {
                matchers: compile_items(&within, language, macro_calls)?,
                source: within,
                marker: pattern.marker.as_deref().map(Regex::new).transpose()?,
            })
        }
    };
    Ok(PatternCheck {
        source,
        matcher,
        in_comments: pattern.in_comments,
        macro_calls,
        within,
    })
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
    languages_for(language)
        .into_iter()
        .map(|candidate| {
            KindMatcher::try_new(within, candidate)
                .map(|matcher| (candidate, ItemMatcher::Kind(matcher)))
                .map_err(|_| {
                    anyhow::anyhow!(
                        "`within = \"{within}\"` is not a syntax node kind; `kotana tree <file>` shows the kinds"
                    )
                })
        })
        .collect()
}

fn compile_units(units: &BTreeMap<String, String>) -> Result<Vec<PathUnit>> {
    units
        .iter()
        .map(|(name, pattern)| {
            Ok(PathUnit {
                name: name.clone(),
                pattern: pattern.clone(),
                globs: compile_globs(std::slice::from_ref(pattern))?,
            })
        })
        .collect()
}

fn compile_layers(layers: LayersFile) -> Result<LayersCheck> {
    if layers.forbid.is_some() {
        bail!(
            "[[layers.forbid]] is now its own rule: move each ban to a file of its own with a [forbid] table and a message for that ban"
        );
    }
    Ok(LayersCheck {
        units: UnitSettings {
            path_units: compile_units(&layers.units)?,
            dev_dependencies: layers.dev_dependencies,
            type_references: layers.type_references,
        },
        order: layers.order.into_iter().map(OneOrMany::into_vec).collect(),
        siblings: layers.siblings,
        unlisted: layers.unlisted,
        may_use: allowed_units(&layers.may_use, layers.may_use_reach),
    })
}

fn compile_forbid(forbid: ForbidFile) -> Result<ForbidCheck> {
    Ok(ForbidCheck {
        units: UnitSettings {
            path_units: compile_units(&forbid.units)?,
            dev_dependencies: forbid.dev_dependencies,
            type_references: forbid.type_references,
        },
        from: NamePatterns(compile_globs(&forbid.from)?),
        to: NamePatterns(compile_globs(&forbid.to)?),
        transitive: forbid.transitive,
        conditional_imports: forbid.conditional_imports,
    })
}

fn allowed_units(table: &BTreeMap<String, Vec<String>>, reach: Reach) -> BTreeMap<String, BTreeSet<String>> {
    table
        .iter()
        .map(|(unit, direct)| {
            let mut allowed: BTreeSet<String> = BTreeSet::new();
            let mut pending: Vec<&String> = direct.iter().collect();
            while let Some(next) = pending.pop() {
                if allowed.insert(next.clone()) && reach == Reach::Transitive {
                    pending.extend(table.get(next).into_iter().flatten());
                }
            }
            (unit.clone(), allowed)
        })
        .collect()
}

fn compile_regexes(sources: &[String]) -> Result<Vec<Regex>> {
    sources
        .iter()
        .map(|source| Regex::new(source).with_context(|| format!("bad regex `{source}`")))
        .collect()
}

pub(crate) fn compile_globs(globs: &[String]) -> Result<GlobSet> {
    let mut builder = GlobSetBuilder::new();
    for glob in globs {
        let compiled = GlobBuilder::new(glob)
            .literal_separator(true)
            .build()
            .with_context(|| format!("bad glob `{glob}`"))?;
        builder.add(compiled);
    }
    Ok(builder.build()?)
}

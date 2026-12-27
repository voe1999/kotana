use std::collections::{BTreeMap, BTreeSet};

use ast_grep_core::Pattern;
use ast_grep_core::matcher::KindMatcher;
use ast_grep_language::SupportLang;
use globset::{GlobMatcher, GlobSet};
use regex::Regex;
use serde::Deserialize;

use crate::declared_names::NameRole;
use crate::deployment::Targets;
use crate::readable_text::{Form, Reading};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SignalsCheck {
    pub file_lines: Option<usize>,
    pub type_members: Option<usize>,
}

#[derive(Deserialize, Default, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum TypeReferences {
    #[default]
    Ignore,
    Include,
}

#[derive(Deserialize, Default, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ConditionalImports {
    #[default]
    Forbidden,
    Allowed,
}

#[derive(Deserialize, Default, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Reach {
    Direct,
    #[default]
    Transitive,
}

#[derive(Deserialize, Default, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ModuleName {
    #[default]
    Allowed,
    Forbidden,
}

#[derive(Deserialize, Default, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Siblings {
    #[default]
    Forbidden,
    Allowed,
}

#[derive(Deserialize, Default, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Unlisted {
    #[default]
    Error,
    Ignore,
}

#[derive(Deserialize, Default, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum DevDependencies {
    #[default]
    Ignore,
    Include,
}

pub(crate) struct Rule {
    pub id: String,
    pub message: String,
    pub source_path: String,
    pub built_in: bool,
    pub include: Option<GlobSet>,
    pub exclude: GlobSet,
    pub deployment_target: Option<Targets>,
    pub depends_on: Vec<String>,
    pub containing: Vec<(GlobMatcher, Regex)>,
    pub examples: Vec<Example>,
    pub check: Check,
}

pub(crate) struct Example {
    pub language: Option<SupportLang>,
    pub path: Option<String>,
    pub files: Vec<String>,
    pub bad: Vec<String>,
    pub good: Vec<String>,
}

pub(crate) enum Check {
    Names(NamesCheck),
    Comments(CommentsCheck),
    Pattern(PatternCheck),
    Required(PatternCheck),
    Files(FilesCheck),
    Layers(LayersCheck),
    Forbid(ForbidCheck),
    Signals(SignalsCheck),
    Docs(DocsCheck),
    Terms(TermsCheck),
    Exists(ExistsCheck),
    Unique(UniqueCheck),
}

impl Check {
    pub(crate) fn kind(&self) -> &'static str {
        match self {
            Check::Names(_) => "names",
            Check::Comments(_) => "comments",
            Check::Pattern(_) => "pattern",
            Check::Required(_) => "required",
            Check::Files(_) => "files",
            Check::Layers(_) => "layers",
            Check::Forbid(_) => "forbid",
            Check::Signals(_) => "signals",
            Check::Docs(_) => "docs",
            Check::Terms(_) => "terms",
            Check::Exists(_) => "exists",
            Check::Unique(_) => "unique",
        }
    }
}

pub(crate) struct NamesCheck {
    pub denied_words: Vec<Vec<String>>,
    pub vocabulary: Option<BTreeSet<String>>,
    pub allowed_names: Vec<String>,
    pub roles: Vec<NameRole>,
    pub module_name: ModuleName,
}

pub(crate) struct DocsCheck {
    pub roles: Vec<NameRole>,
    pub params: bool,
    pub exempt: Vec<String>,
}

pub(crate) struct TermsCheck {
    pub names: Vec<(String, String)>,
    pub forms: Vec<Form>,
    pub skip_code_spans: Option<Regex>,
    pub reading: Reading,
}

pub(crate) struct ExistsCheck {
    pub regex: Regex,
    pub each: Option<Regex>,
    pub path: String,
    pub ignore: Vec<String>,
    pub min: usize,
    pub reading: Reading,
}

pub(crate) struct UniqueCheck {
    pub units: UnitSettings,
    pub allowed: Vec<String>,
}

pub(crate) struct CommentsCheck {
    pub allowed: Vec<Regex>,
}

pub(crate) enum PatternMatcher {
    Syntax(Vec<(SupportLang, Pattern)>),
    Text(Regex),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum MacroCalls {
    AsWritten,
    AsFunctionCalls,
}

pub(crate) enum ItemMatcher {
    Kind(KindMatcher),
    Syntax(Pattern),
}

pub(crate) struct Within {
    pub source: String,
    pub matchers: Vec<(SupportLang, ItemMatcher)>,
    pub marker: Option<Regex>,
    pub marker_unless: Option<Regex>,
    pub outside: Vec<(SupportLang, KindMatcher)>,
    pub outside_marker: Option<Regex>,
}

pub(crate) struct PatternCheck {
    pub source: String,
    pub matcher: PatternMatcher,
    pub in_comments: CommentReading,
    pub macro_calls: MacroCalls,
    pub within: Option<Within>,
    pub unless: Option<Regex>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum CommentReading {
    Skip,
    Include,
    Only,
}

pub(crate) struct FilesCheck {
    pub allowed: Option<GlobSet>,
    pub max_per_directory: Option<usize>,
}

pub(crate) struct UnitSettings {
    pub path_units: Vec<PathUnit>,
    pub dev_dependencies: DevDependencies,
    pub type_references: TypeReferences,
}

pub(crate) struct LayersCheck {
    pub units: UnitSettings,
    pub order: Vec<Vec<String>>,
    pub siblings: Siblings,
    pub unlisted: Unlisted,
    pub may_use: BTreeMap<String, BTreeSet<String>>,
}

pub(crate) struct PathUnit {
    pub name: String,
    pub pattern: String,
    pub globs: GlobSet,
}

pub(crate) struct NamePatterns(pub GlobSet);

impl NamePatterns {
    pub(crate) fn matches(&self, name: &str) -> bool {
        self.0.is_match(name)
    }
}

pub(crate) enum ForbiddenModules {
    Listed(NamePatterns),
    Unlisted(NamePatterns),
}

impl ForbiddenModules {
    pub(crate) fn covers(&self, module: &str) -> bool {
        match self {
            ForbiddenModules::Listed(banned) => banned.matches(module),
            ForbiddenModules::Unlisted(allowed) => !allowed.matches(module),
        }
    }
}

pub(crate) struct ForbidCheck {
    pub units: UnitSettings,
    pub from: NamePatterns,
    pub modules: ForbiddenModules,
    pub transitive: bool,
    pub conditional_imports: ConditionalImports,
}

impl Check {
    pub(crate) fn reads_each_file(&self) -> bool {
        matches!(
            self,
            Check::Names(_)
                | Check::Comments(_)
                | Check::Docs(_)
                | Check::Pattern(_)
                | Check::Required(_)
                | Check::Terms(_)
                | Check::Exists(_)
        )
    }
}

impl Rule {
    pub(crate) fn governs(&self, path: &str) -> bool {
        if self.exclude.is_match(path) {
            return false;
        }
        match &self.include {
            Some(include) => include.is_match(path),
            None => crate::source::language_of_path(path).is_some(),
        }
    }

    pub(crate) fn recognizes(&self, path: &str, text: &str) -> bool {
        self.containing
            .iter()
            .filter(|(glob, _)| glob.is_match(path))
            .all(|(_, held)| held.is_match(text))
    }
}

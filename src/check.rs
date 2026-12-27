use std::collections::{BTreeMap, BTreeSet};

use anyhow::Result;

use crate::deployment::{DeploymentTargets, meets, short_of};
use crate::file_checks::{allowed_names_present, check_paths, check_source};
use crate::finding::{AllowDirectives, AllowState, Finding};
use crate::layers::check_dependencies;
use crate::package_dependencies::PackageDependencies;
use crate::rule::{Check, Rule, SignalsCheck};
use crate::signal_checks::check_signals;
use crate::source::{Project, SourceFile, SyntaxTree, example_extension, under_any};
use crate::text_checks::{check_exists, check_terms};
use crate::unique_names::check_unique;

pub(crate) enum Scope {
    Everything,
    Only(Vec<String>),
}

pub(crate) struct CheckReport {
    pub findings: Vec<Finding>,
    pub rule_errors: Vec<String>,
    pub allowed: usize,
    pub generated: usize,
    pub undeployed: Vec<Undeployed>,
}

pub(crate) struct Undeployed {
    pub directory: String,
    pub declared: Vec<String>,
    pub rules: Vec<String>,
    pub files: usize,
}

#[derive(Default)]
struct Shortfall<'rules> {
    declared: BTreeSet<String>,
    rules: BTreeSet<&'rules str>,
    files: BTreeSet<String>,
}

pub(crate) fn prove(rule: &Rule, directives: &AllowDirectives) -> Vec<String> {
    let mut errors = Vec::new();
    for example in &rule.examples {
        let run = |code: &str| -> Vec<Finding> {
            if let Check::Files(policy) = &rule.check {
                return check_paths(rule, policy, &[code.to_string()]);
            }
            let Some(path) = example.path.clone().or_else(|| {
                example
                    .language
                    .map(|language| format!("example.{}", example_extension(language)))
            }) else {
                return Vec::new();
            };
            if !rule.recognizes(&path, code) {
                return Vec::new();
            }
            let existing: Vec<String> = example.files.iter().chain([&path]).cloned().collect();
            let file = SourceFile::new(path, code.to_string());
            match &rule.check {
                Check::Layers(_) | Check::Forbid(_) | Check::Unique(_) => Vec::new(),
                Check::Signals(limits) => check_signals(rule, limits, &[file]),
                _ => check_file(rule, &file, file.parse().as_ref(), directives, &existing),
            }
        };
        for (index, bad) in example.bad.iter().enumerate() {
            if run(bad).is_empty() {
                errors.push(format!(
                    "{}: bad example {} is not caught:\n    {}",
                    rule.source_path,
                    index + 1,
                    bad.trim()
                ));
            }
        }
        for (index, good) in example.good.iter().enumerate() {
            if let Some(finding) = run(good).first() {
                errors.push(format!(
                    "{}: good example {} is flagged ({}):\n    {}",
                    rule.source_path,
                    index + 1,
                    finding.message,
                    good.trim()
                ));
            }
        }
    }
    errors
}

fn check_file(
    rule: &Rule,
    file: &SourceFile,
    tree: Option<&SyntaxTree>,
    directives: &AllowDirectives,
    existing: &[String],
) -> Vec<Finding> {
    match &rule.check {
        Check::Terms(terms) => check_terms(rule, terms, file, tree),
        Check::Exists(exists) => check_exists(rule, exists, file, tree, existing),
        _ => check_source(rule, file, tree, directives),
    }
}

pub(crate) fn run_check(project: &Project, rules: &[Rule], scope: &Scope) -> Result<CheckReport> {
    let directives = AllowDirectives::new();
    let mut rule_errors: Vec<String> = rules.iter().flat_map(|rule| prove(rule, &directives)).collect();
    let all_paths = project.checked_paths();
    let paths: Vec<String> = match scope {
        Scope::Everything => all_paths.clone(),
        Scope::Only(targets) => all_paths
            .iter()
            .filter(|path| under_any(path, targets))
            .cloned()
            .collect(),
    };

    let source_rules: Vec<&Rule> = rules.iter().filter(|rule| rule.check.reads_each_file()).collect();
    let deployments = source_rules
        .iter()
        .any(|rule| rule.deployment_target.is_some())
        .then(|| DeploymentTargets::read(project, &all_paths));
    let packages = source_rules.iter().any(|rule| !rule.depends_on.is_empty()).then(|| {
        PackageDependencies::read(
            project,
            &all_paths,
            source_rules
                .iter()
                .map(|rule| &rule.depends_on)
                .filter(|list| !list.is_empty()),
        )
    });
    let context = ProjectContext {
        deployments: deployments.as_ref(),
        packages: packages.as_ref(),
    };
    let existing: Vec<String> = if rules.iter().any(|rule| matches!(rule.check, Check::Exists(_))) {
        project.relative_paths()
    } else {
        Vec::new()
    };
    let FilePass {
        findings: mut raw,
        files_seen,
        allowed_names_seen,
        loaded,
        generated,
        shortfalls,
    } = check_each_file(project, &source_rules, &paths, &directives, &existing, &context);
    let undeployed = undeployed_in(shortfalls, scope);
    for rule in rules {
        let in_scope = |finding: &Finding| match scope {
            Scope::Everything => true,
            Scope::Only(_) => paths.contains(&finding.path),
        };
        match &rule.check {
            Check::Files(policy) => raw.extend(check_paths(rule, policy, &paths)),
            Check::Layers(_) | Check::Forbid(_) => {
                raw.extend(
                    check_dependencies(rule, project, &all_paths)
                        .into_iter()
                        .filter(in_scope),
                );
            }
            Check::Unique(unique) => {
                raw.extend(
                    check_unique(rule, unique, project, &all_paths)
                        .into_iter()
                        .filter(in_scope),
                );
            }
            Check::Signals(limits) => {
                let found = governed_signals(rule, limits, project, &all_paths, scope, &mut rule_errors);
                raw.extend(found.into_iter().filter(in_scope));
            }
            _ => {}
        }
    }
    if matches!(scope, Scope::Everything) {
        raw.extend(stale_allowed_names(rules, &allowed_names_seen));
        for rule in source_rules.iter().filter(|rule| !rule.built_in) {
            if !files_seen.contains(rule.id.as_str()) {
                rule_errors.push(format!("{}: matched no files; check `include`", rule.source_path));
            }
        }
    }

    let Settled { mut findings, allowed } = settle(raw, project, &directives, loaded);
    findings.sort_by(|left, right| (&left.path, left.line, &left.rule).cmp(&(&right.path, right.line, &right.rule)));
    findings.dedup_by(|left, right| {
        left.path == right.path && left.line == right.line && left.rule == right.rule && left.message == right.message
    });
    Ok(CheckReport {
        findings,
        rule_errors,
        allowed,
        generated,
        undeployed,
    })
}

fn undeployed_in(shortfalls: BTreeMap<String, Shortfall>, scope: &Scope) -> Vec<Undeployed> {
    shortfalls
        .into_iter()
        .filter(|_| matches!(scope, Scope::Everything))
        .map(|(directory, shortfall)| Undeployed {
            directory,
            declared: shortfall.declared.into_iter().collect(),
            rules: shortfall.rules.into_iter().map(str::to_string).collect(),
            files: shortfall.files.len(),
        })
        .collect()
}

struct ProjectContext<'read> {
    deployments: Option<&'read DeploymentTargets>,
    packages: Option<&'read PackageDependencies>,
}

impl ProjectContext<'_> {
    fn deployed(&self, rule: &Rule, path: &str) -> bool {
        rule.deployment_target.as_ref().is_none_or(|minimums| {
            self.deployments
                .and_then(|deployments| deployments.of(path))
                .is_some_and(|declared| meets(declared, minimums))
        })
    }

    fn shortfall(&self, rule: &Rule, path: &str) -> (String, Vec<String>) {
        let declared = self.deployments.and_then(|deployments| deployments.of(path));
        let directory = self
            .deployments
            .map_or("", |deployments| deployments.directory_of(path));
        let short = rule
            .deployment_target
            .as_ref()
            .map(|minimums| short_of(declared, minimums))
            .unwrap_or_default();
        (directory.to_string(), short)
    }

    fn depends(&self, rule: &Rule, file: &SourceFile) -> bool {
        rule.depends_on.is_empty()
            || self
                .packages
                .is_some_and(|packages| packages.governs(&file.path, &file.text, &rule.depends_on))
    }
}

struct FilePass<'rules> {
    findings: Vec<Finding>,
    files_seen: BTreeSet<&'rules str>,
    allowed_names_seen: BTreeSet<(&'rules str, String)>,
    loaded: BTreeMap<String, SourceFile>,
    generated: usize,
    shortfalls: BTreeMap<String, Shortfall<'rules>>,
}

fn check_each_file<'rules>(
    project: &Project,
    source_rules: &[&'rules Rule],
    paths: &[String],
    directives: &AllowDirectives,
    existing: &[String],
    context: &ProjectContext,
) -> FilePass<'rules> {
    let mut pass = FilePass {
        findings: Vec::new(),
        files_seen: BTreeSet::new(),
        allowed_names_seen: BTreeSet::new(),
        loaded: BTreeMap::new(),
        generated: 0,
        shortfalls: BTreeMap::new(),
    };
    for path in paths {
        if !source_rules.iter().any(|rule| rule.governs(path)) {
            continue;
        }
        let Some(file) = project.read(path) else {
            continue;
        };
        if file.is_generated() {
            pass.generated += 1;
            continue;
        }
        let (governing, waiting): (Vec<&'rules Rule>, Vec<&'rules Rule>) = source_rules
            .iter()
            .copied()
            .filter(|rule| rule.governs(path) && rule.recognizes(path, &file.text))
            .filter(|rule| context.depends(rule, &file))
            .partition(|rule| context.deployed(rule, path));
        for rule in waiting {
            let (directory, declared) = context.shortfall(rule, path);
            let shortfall = pass.shortfalls.entry(directory).or_default();
            shortfall.declared.extend(declared);
            shortfall.rules.insert(rule.id.as_str());
            shortfall.files.insert(path.clone());
        }
        if governing.is_empty() {
            continue;
        }
        let tree = file.parse();
        for rule in governing {
            pass.files_seen.insert(rule.id.as_str());
            pass.findings
                .extend(check_file(rule, &file, tree.as_ref(), directives, existing));
            if let Check::Names(names) = &rule.check
                && !names.allowed_names.is_empty()
            {
                for name in allowed_names_present(names, &file, tree.as_ref()) {
                    pass.allowed_names_seen.insert((rule.id.as_str(), name));
                }
            }
        }
        pass.loaded.insert(path.clone(), file);
    }
    pass
}

fn governed_signals(
    rule: &Rule,
    limits: &SignalsCheck,
    project: &Project,
    all_paths: &[String],
    scope: &Scope,
    rule_errors: &mut Vec<String>,
) -> Vec<Finding> {
    let files: Vec<SourceFile> = all_paths
        .iter()
        .filter(|path| rule.governs(path))
        .filter_map(|path| project.read(path))
        .filter(|file| !file.is_generated())
        .collect();
    if files.is_empty() && matches!(scope, Scope::Everything) {
        rule_errors.push(format!("{}: matched no files; check `include`", rule.source_path));
    }
    check_signals(rule, limits, &files)
}

fn stale_allowed_names(rules: &[Rule], seen: &BTreeSet<(&str, String)>) -> Vec<Finding> {
    let mut stale = Vec::new();
    for rule in rules {
        let Check::Names(names) = &rule.check else { continue };
        for name in &names.allowed_names {
            if !seen.contains(&(rule.id.as_str(), name.clone())) {
                stale.push(Finding {
                    rule: rule.id.clone(),
                    path: rule.source_path.clone(),
                    line: 0,
                    message: format!(
                        "`allow` lists `{name}`, but nothing declares that name any more; remove it so the exception cannot return"
                    ),
                    excerpt: String::new(),
                });
            }
        }
    }
    stale
}

struct Settled {
    findings: Vec<Finding>,
    allowed: usize,
}

fn settle(
    raw: Vec<Finding>,
    project: &Project,
    directives: &AllowDirectives,
    mut loaded: BTreeMap<String, SourceFile>,
) -> Settled {
    let mut findings = Vec::new();
    let mut allowed = 0;
    for mut finding in raw {
        if !loaded.contains_key(&finding.path)
            && let Some(file) = project.read(&finding.path)
        {
            loaded.insert(finding.path.clone(), file);
        }
        if let Some(file) = loaded.get(&finding.path) {
            match directives.state(&finding.rule, file, finding.line) {
                AllowState::Allowed => {
                    allowed += 1;
                    continue;
                }
                AllowState::MissingReason => finding
                    .message
                    .push_str(" (kotana-allow needs a reason after the rule id)"),
                AllowState::NotAllowed => {}
            }
        }
        findings.push(finding);
    }
    Settled { findings, allowed }
}

use std::collections::{BTreeMap, BTreeSet};

use anyhow::Result;

use crate::deployment::{DeploymentTargets, meets};
use crate::file_checks::{allowed_names_present, check_paths, check_source};
use crate::finding::{AllowDirectives, AllowState, Finding};
use crate::layers::check_dependencies;
use crate::reach::{Reach, reached_functions};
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
            let existing: Vec<String> = example.files.iter().chain([&path]).cloned().collect();
            let file = SourceFile::new(path, code.to_string());
            match &rule.check {
                Check::Layers(_) | Check::Forbid(_) | Check::Unique(_) => Vec::new(),
                Check::Signals(limits) => check_signals(rule, limits, &[file]),
                _ => {
                    let tree = file.parse();
                    let parsed = [(file, tree)];
                    let reach = reach_of(&[rule], |_| parsed.iter().collect());
                    let (file, tree) = &parsed[0];
                    check_file(rule, file, tree.as_ref(), directives, &existing, &reach)
                }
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
    reach: &Reach,
) -> Vec<Finding> {
    match &rule.check {
        Check::Terms(terms) => check_terms(rule, terms, file, tree),
        Check::Exists(exists) => check_exists(rule, exists, file, tree, existing),
        _ => check_source(rule, file, tree, directives, reach),
    }
}

fn reach_of<'files>(rules: &[&Rule], files: impl Fn(&Rule) -> Vec<&'files (SourceFile, Option<SyntaxTree>)>) -> Reach {
    let mut reach = Reach::new();
    for rule in rules {
        if let Check::Pattern(pattern) = &rule.check
            && !pattern.through_calls.is_empty()
        {
            reach.insert(rule.id.clone(), reached_functions(pattern, &files(rule)));
        }
    }
    reach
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
    } = check_each_file(
        project,
        &source_rules,
        &paths,
        &directives,
        &existing,
        &deployments,
        &all_paths,
    );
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
    })
}

fn deployed_at_least(rule: &Rule, deployments: Option<&DeploymentTargets>, path: &str) -> bool {
    let Some(minimums) = &rule.deployment_target else {
        return true;
    };
    deployments
        .and_then(|deployments| deployments.of(path))
        .is_some_and(|declared| meets(declared, minimums))
}

struct FilePass<'rules> {
    findings: Vec<Finding>,
    files_seen: BTreeSet<&'rules str>,
    allowed_names_seen: BTreeSet<(&'rules str, String)>,
    loaded: BTreeMap<String, SourceFile>,
}

fn check_each_file<'rules>(
    project: &Project,
    source_rules: &[&'rules Rule],
    paths: &[String],
    directives: &AllowDirectives,
    existing: &[String],
    deployments: &Option<DeploymentTargets>,
    all_paths: &[String],
) -> FilePass<'rules> {
    let reaching: Vec<&Rule> = source_rules
        .iter()
        .copied()
        .filter(|rule| matches!(&rule.check, Check::Pattern(pattern) if !pattern.through_calls.is_empty()))
        .collect();
    let parsed: Vec<(SourceFile, Option<SyntaxTree>)> = if reaching.is_empty() {
        Vec::new()
    } else {
        all_paths
            .iter()
            .filter(|path| reaching.iter().any(|rule| rule.governs(path)))
            .filter_map(|path| project.read(path))
            .filter(|file| !file.is_generated())
            .map(|file| {
                let tree = file.parse();
                (file, tree)
            })
            .collect()
    };
    let reach = reach_of(&reaching, |rule| {
        parsed.iter().filter(|(file, _)| rule.governs(&file.path)).collect()
    });
    let mut pass = FilePass {
        findings: Vec::new(),
        files_seen: BTreeSet::new(),
        allowed_names_seen: BTreeSet::new(),
        loaded: BTreeMap::new(),
    };
    for path in paths {
        let governing: Vec<&'rules Rule> = source_rules
            .iter()
            .copied()
            .filter(|rule| rule.governs(path))
            .filter(|rule| deployed_at_least(rule, deployments.as_ref(), path))
            .collect();
        if governing.is_empty() {
            continue;
        }
        let Some(file) = project.read(path).filter(|file| !file.is_generated()) else {
            continue;
        };
        let tree = file.parse();
        for rule in governing {
            pass.files_seen.insert(rule.id.as_str());
            pass.findings
                .extend(check_file(rule, &file, tree.as_ref(), directives, existing, &reach));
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

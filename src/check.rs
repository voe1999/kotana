use std::collections::{BTreeMap, BTreeSet};

use anyhow::Result;

use crate::file_checks::{allowed_names_present, check_paths, check_source};
use crate::finding::{AllowDirectives, AllowState, Baseline, Finding};
use crate::layers::check_dependencies;
use crate::rule::{Check, Rule, SignalsCheck};
use crate::signal_checks::check_signals;
use crate::source::{Project, SourceFile, SyntaxTree, example_extension};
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
    pub baselined: usize,
    pub unused_baseline: usize,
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

pub(crate) fn run_check(
    project: &Project,
    rules: &[Rule],
    scope: &Scope,
    baseline: &mut Baseline,
) -> Result<CheckReport> {
    let directives = AllowDirectives::new();
    let mut rule_errors: Vec<String> = rules.iter().flat_map(|rule| prove(rule, &directives)).collect();
    let all_paths: Vec<String> = project
        .relative_paths()
        .into_iter()
        .filter(|path| !path.starts_with(".kotana/"))
        .collect();
    let paths: Vec<String> = match scope {
        Scope::Everything => all_paths.clone(),
        Scope::Only(targets) => {
            let wanted: BTreeSet<&String> = targets.iter().collect();
            all_paths.iter().filter(|path| wanted.contains(path)).cloned().collect()
        }
    };

    let source_rules: Vec<&Rule> = rules.iter().filter(|rule| reads_each_file(&rule.check)).collect();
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
    } = check_each_file(project, &source_rules, &paths, &directives, &existing);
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
        for rule in &source_rules {
            if !files_seen.contains(rule.id.as_str()) {
                rule_errors.push(format!("{}: matched no files; check `include`", rule.source_path));
            }
        }
    }

    let Settled {
        mut findings,
        allowed,
        baselined,
    } = settle(raw, project, &directives, baseline, loaded);
    findings.sort_by(|left, right| (&left.path, left.line, &left.rule).cmp(&(&right.path, right.line, &right.rule)));
    findings.dedup_by(|left, right| {
        left.path == right.path && left.line == right.line && left.rule == right.rule && left.message == right.message
    });
    Ok(CheckReport {
        findings,
        rule_errors,
        allowed,
        baselined,
        unused_baseline: if matches!(scope, Scope::Everything) {
            baseline.unused()
        } else {
            0
        },
    })
}

fn reads_each_file(check: &Check) -> bool {
    matches!(
        check,
        Check::Names(_)
            | Check::Comments(_)
            | Check::Docs(_)
            | Check::Pattern(_)
            | Check::Required(_)
            | Check::Terms(_)
            | Check::Exists(_)
    )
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
) -> FilePass<'rules> {
    let mut pass = FilePass {
        findings: Vec::new(),
        files_seen: BTreeSet::new(),
        allowed_names_seen: BTreeSet::new(),
        loaded: BTreeMap::new(),
    };
    for path in paths {
        let governing: Vec<&'rules Rule> = source_rules.iter().copied().filter(|rule| rule.governs(path)).collect();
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
    baselined: usize,
}

fn settle(
    raw: Vec<Finding>,
    project: &Project,
    directives: &AllowDirectives,
    baseline: &mut Baseline,
    mut loaded: BTreeMap<String, SourceFile>,
) -> Settled {
    let mut findings = Vec::new();
    let mut allowed = 0;
    let mut baselined = 0;
    for mut finding in raw {
        if finding.line > 0 {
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
        }
        if baseline.absorbs(&finding) {
            baselined += 1;
            continue;
        }
        findings.push(finding);
    }
    Settled {
        findings,
        allowed,
        baselined,
    }
}

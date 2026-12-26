macro_rules! say {
    ($($argument:tt)*) => {
        writeln!(std::io::stdout().lock(), $($argument)*)?
    };
}

mod builtin_rules;
mod check;
mod comments;
mod declared_names;
mod dependency_graph;
mod deployment;
mod doc_comments;
mod file_checks;
mod finding;
mod function_shapes;
mod imports;
mod layers;
mod manifests;
mod map;
mod native_rules;
mod outline;
mod package_dependencies;
mod pattern_file;
mod presets;
mod readable_text;
mod rule;
mod rule_file;
mod rust_modules;
mod script_aliases;
mod signal_checks;
mod signals;
mod source;
mod string_literals;
mod swift_modules;
mod text_checks;
mod text_tables;
mod unique_names;
mod unit_tables;

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};

use builtin_rules::project_and_built_in_rules;
use check::{Scope, run_check};
use finding::AllowDirectives;
use signals::SignalLimits;
use source::{Project, SourceFile, SyntaxNode};

const ABOUT: &str = "Turns corrections into checks. Its built-in rules always apply; a repository adds its own in .kotana/rules/*.toml.";

const LONG_ABOUT: &str = "Turns corrections into checks. Its built-in rules always apply to every repository, and cannot be turned off or edited; `kotana rules` lists them. A repository adds rules of its own in .kotana/rules/*.toml, one file per rule.

A rule file has a message that names the fix, one check ([names], [comments], [pattern], [required], [files], [layers] or [forbid]), optional include/exclude globs, and [[example]] tables with bad and good code. kotana proves every rule on its examples before trusting it.

Allow one line, when the person who owns the code says so, with a comment on it or the line above: kotana-allow: <rule-id> <reason>. `kotana allows` lists every allow with its reason.

Templates for a repository's own rules, and configs for native linters: `kotana preset` lists them, `kotana preset <name>` prints one.";

#[derive(Parser)]
#[command(name = "kotana", version, about = ABOUT, long_about = LONG_ABOUT)]
struct Cli {
    #[arg(short = 'C', long = "directory", default_value = ".", global = true)]
    directory: PathBuf,
    #[arg(
        long = "rules",
        value_name = "DIR",
        global = true,
        help = "Read rules from this directory instead of .kotana/rules"
    )]
    rules_directory: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    #[command(about = "Run the built-in and the repository's rules; exit 1 on findings, 2 on a broken rule")]
    Check {
        #[arg(help = "Only report on these files and directories (for edit hooks and gates on part of a repository)")]
        paths: Vec<PathBuf>,
    },
    #[command(about = "List every rule: built in, the repository's own, and native linter configs; or print one")]
    Rules {
        #[arg(help = "Print this rule's file")]
        id: Option<String>,
    },
    #[command(about = "List every kotana-allow in the repository with its rule and reason")]
    Allows,
    #[command(about = "Outline types and signatures for review; --since shows only what changed")]
    Map {
        paths: Vec<PathBuf>,
        #[arg(
            long,
            value_name = "REV",
            help = "Show declarations added or removed since this git revision"
        )]
        since: Option<String>,
        #[arg(long, default_value_t = 500)]
        max_lines: usize,
        #[arg(long, default_value_t = 40)]
        max_members: usize,
    },
    #[command(about = "Print a file's syntax tree, to help write [pattern] syntax rules")]
    Tree { file: PathBuf },
    #[command(about = "List the templates and native linter configs, or print one")]
    Preset { name: Option<String> },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(code) => code,
        Err(error) if is_broken_pipe(&error) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("kotana: {error:#}");
            ExitCode::from(2)
        }
    }
}

fn is_broken_pipe(error: &anyhow::Error) -> bool {
    error.chain().any(|cause| {
        cause
            .downcast_ref::<std::io::Error>()
            .is_some_and(|io| io.kind() == std::io::ErrorKind::BrokenPipe)
    })
}

fn run(cli: Cli) -> Result<ExitCode> {
    match cli.command {
        Command::Preset { name } => print_preset(name.as_deref()),
        Command::Tree { file } => print_tree(&file),
        command => {
            let mut project = Project::locate(&cli.directory)?;
            if let Some(directory) = cli.rules_directory {
                project.rules_override = Some(
                    directory
                        .canonicalize()
                        .with_context(|| format!("cannot open {}", directory.display()))?,
                );
            }
            match command {
                Command::Check { paths } => run_check_command(&project, &paths),
                Command::Rules { id: Some(id) } => print_rule(&project, &id),
                Command::Rules { id: None } => list_rules(&project),
                Command::Allows => list_allows(&project),
                Command::Map {
                    paths,
                    since,
                    max_lines,
                    max_members,
                } => {
                    let limits = SignalLimits { max_lines, max_members };
                    map::print_map(
                        &project,
                        &relative_targets(&project, &paths)?,
                        since.as_deref(),
                        &limits,
                    )
                }
                Command::Preset { .. } | Command::Tree { .. } => unreachable!("handled above"),
            }
        }
    }
}

fn project_rules(project: &Project) -> Result<Vec<rule::Rule>> {
    let label = project
        .rules_override
        .as_ref()
        .map(|directory| directory.display().to_string())
        .unwrap_or_else(|| ".kotana/rules".to_string());
    project_and_built_in_rules(&project.rules_directory(), &label)
}

fn relative_targets(project: &Project, paths: &[PathBuf]) -> Result<Vec<String>> {
    let current = std::env::current_dir().unwrap_or_default();
    paths
        .iter()
        .map(|path| {
            let absolute = current
                .join(path)
                .canonicalize()
                .with_context(|| format!("cannot read {}", path.display()))?;
            project
                .relative(&absolute)
                .with_context(|| format!("{} is outside the project", path.display()))
        })
        .collect()
}

fn run_check_command(project: &Project, paths: &[PathBuf]) -> Result<ExitCode> {
    if project.baseline_path().exists() {
        bail!(
            "kotana has no baseline: every finding fails. Fix the findings in .kotana/baseline.json and delete the file"
        );
    }
    let rules = project_rules(project)?;
    let scope = if paths.is_empty() {
        Scope::Everything
    } else {
        Scope::Only(relative_targets(project, paths)?)
    };
    let report = run_check(project, &rules, &scope)?;
    for error in &report.rule_errors {
        eprintln!("rule error: {error}");
    }
    for finding in &report.findings {
        say!("{}", finding.render());
    }
    for skipped in &report.undeployed {
        let directory = if skipped.directory.is_empty() {
            "."
        } else {
            &skipped.directory
        };
        let rules = skipped.rules.join(", ");
        let (declared, needed) = if skipped.declared.is_empty() {
            ("no deployment target".to_string(), "one")
        } else {
            (skipped.declared.join(", "), "a newer one")
        };
        eprintln!(
            "not applied: `{directory}` declares {declared}, so {} file(s) there are not checked by {} rule(s) that need {needed}: {rules}",
            skipped.files,
            skipped.rules.len()
        );
    }
    let mut summary = format!("{} finding(s) from {} rule(s)", report.findings.len(), rules.len());
    if report.allowed > 0 {
        summary.push_str(&format!(", {} allowed inline", report.allowed));
    }
    if report.generated > 0 {
        summary.push_str(&format!(", {} generated file(s) not checked", report.generated));
    }
    eprintln!("{summary}");
    Ok(if !report.rule_errors.is_empty() {
        ExitCode::from(2)
    } else if !report.findings.is_empty() {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    })
}

fn list_rules(project: &Project) -> Result<ExitCode> {
    let rules = project_rules(project)?;
    let directives = AllowDirectives::new();
    let mut allow_counts: BTreeMap<String, usize> = BTreeMap::new();
    for path in project.relative_paths() {
        if let Some(file) = project.read(&path) {
            for (rule, count) in directives.count(&file) {
                *allow_counts.entry(rule).or_insert(0) += count;
            }
        }
    }
    let mut rows: Vec<native_rules::ListedRule> = rules
        .iter()
        .map(|rule| {
            let mut detail = rule.message.clone();
            if let Some(count) = allow_counts.get(&rule.id) {
                detail.push_str(&format!(" ({count} allowed inline)"));
            }
            native_rules::ListedRule {
                tool: "kotana".to_string(),
                rule: format!("{} [{}]", rule.id, rule.check.kind()),
                location: rule.source_path.clone(),
                detail,
            }
        })
        .collect();
    rows.extend(native_rules::native_rules(project, &project.relative_paths()));
    if rows.is_empty() {
        say!("no rules found");
        return Ok(ExitCode::SUCCESS);
    }
    let tool_width = rows.iter().map(|row| row.tool.len()).max().unwrap_or(0);
    let rule_width = rows
        .iter()
        .map(|row| row.rule.chars().count())
        .max()
        .unwrap_or(0)
        .min(56);
    let location_width = rows.iter().map(|row| row.location.len()).max().unwrap_or(0).min(48);
    for row in rows {
        say!(
            "{:tool_width$}  {:rule_width$}  {:location_width$}  {}",
            row.tool,
            row.rule,
            row.location,
            row.detail
        );
    }
    Ok(ExitCode::SUCCESS)
}

fn print_rule(project: &Project, id: &str) -> Result<ExitCode> {
    if let Some((_, text)) = builtin_rules::BUILTIN_RULES.iter().find(|(name, _)| *name == id) {
        write!(std::io::stdout().lock(), "{text}")?;
        return Ok(ExitCode::SUCCESS);
    }
    let path = project.rules_directory().join(format!("{id}.toml"));
    let Ok(text) = std::fs::read_to_string(&path) else {
        bail!("no rule named `{id}`; `kotana rules` lists them");
    };
    write!(std::io::stdout().lock(), "{text}")?;
    Ok(ExitCode::SUCCESS)
}

fn list_allows(project: &Project) -> Result<ExitCode> {
    let directives = AllowDirectives::new();
    let mut total = 0;
    let mut generated = Vec::new();
    for path in project.checked_paths() {
        let Some(file) = project.read(&path) else {
            continue;
        };
        for (line, rule, reason) in directives.listed(&file) {
            total += 1;
            say!("{path}:{line}: [{rule}] {reason}");
        }
        if let Some((line, marker)) = file.generated_marker() {
            generated.push(format!("{path}:{line}: [generated] not checked: {marker}"));
        }
    }
    for line in &generated {
        say!("{line}");
    }
    let not_ours = project.not_ours();
    for entry in &not_ours {
        say!(
            ".gitattributes:{}: [{}] not checked: {}",
            entry.line,
            entry.attribute,
            entry.pattern
        );
    }
    let mut summary = format!("{total} allow(s), {} path pattern(s) not checked", not_ours.len());
    if !generated.is_empty() {
        summary.push_str(&format!(", {} generated file(s) not checked", generated.len()));
    }
    eprintln!("{summary}");
    Ok(ExitCode::SUCCESS)
}

fn print_tree(path: &Path) -> Result<ExitCode> {
    let text = std::fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?;
    let file = SourceFile::new(path.to_string_lossy().to_string(), text);
    let Some(tree) = file.parse() else {
        bail!("not a Rust, Swift, TypeScript or JavaScript file: {}", path.display());
    };
    print_node(&tree.root(), 0)?;
    Ok(ExitCode::SUCCESS)
}

fn print_node(node: &SyntaxNode, depth: usize) -> Result<()> {
    if !node.is_named() {
        return Ok(());
    }
    let text = source::collapse_whitespace(&node.text());
    let short: String = text.chars().take(60).collect();
    say!(
        "{}{} {}  {:?}",
        "  ".repeat(depth),
        node.kind(),
        source::line_of(node),
        short
    );
    for child in node.children() {
        print_node(&child, depth + 1)?;
    }
    Ok(())
}

fn print_preset(name: Option<&str>) -> Result<ExitCode> {
    match name {
        None => {
            for (path, _) in presets::PRESETS {
                say!("{path}");
            }
            say!("\nPrint one with `kotana preset <name>`. Rules go in .kotana/rules/, the rest at the project root.");
        }
        Some(name) => {
            let Some((_, content)) = presets::PRESETS.iter().find(|(path, _)| *path == name) else {
                bail!("no preset named `{name}`; run `kotana preset` to list them");
            };
            write!(std::io::stdout().lock(), "{content}")?;
        }
    }
    Ok(ExitCode::SUCCESS)
}

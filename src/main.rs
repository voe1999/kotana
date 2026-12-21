macro_rules! say {
    ($($argument:tt)*) => {
        writeln!(std::io::stdout().lock(), $($argument)*)?
    };
}

mod check;
mod comments;
mod declared_names;
mod dependency_graph;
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

use check::{Scope, run_check};
use finding::{AllowDirectives, Baseline};
use rule_file::load_rules;
use signals::SignalLimits;
use source::{Project, SourceFile, SyntaxNode};

const ABOUT: &str = "Turns corrections into checks. Rules live in .kotana/rules/*.toml, one file per rule.";

const LONG_ABOUT: &str = "Turns corrections into checks. Rules live in .kotana/rules/*.toml, one file per rule.

A rule file has a message that names the fix, one check ([names], [comments], [pattern], [required], [files], [layers] or [forbid]), optional include/exclude globs, and [[example]] tables with bad and good code. kotana proves every rule on its examples before trusting it.

Allow one line with a comment on it or the line above: kotana-allow: <rule-id> <reason>
Grandfather existing findings with `kotana check --write-baseline`.

Start a project from the presets: `kotana preset` lists them, `kotana preset <name>` prints one.";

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
    #[command(about = "Run the project's rules; exit 1 on findings, 2 on a broken rule")]
    Check {
        #[arg(help = "Only report on these files (for edit hooks)")]
        paths: Vec<PathBuf>,
        #[arg(
            long,
            help = "Record current findings in .kotana/baseline.json so only new ones fail"
        )]
        write_baseline: bool,
    },
    #[command(about = "List every rule: kotana's own and those in native linter configs")]
    Rules,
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
    #[command(about = "List the presets, or print one")]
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
                Command::Check { paths, write_baseline } => {
                    let mode = if write_baseline {
                        BaselineMode::Write
                    } else {
                        BaselineMode::Apply
                    };
                    run_check_command(&project, &paths, mode)
                }
                Command::Rules => list_rules(&project),
                Command::Map {
                    paths,
                    since,
                    max_lines,
                    max_members,
                } => {
                    let limits = SignalLimits { max_lines, max_members };
                    map::print_map(&project, &relative_targets(&project, &paths), since.as_deref(), &limits)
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
    load_rules(&project.rules_directory(), &label)
}

fn relative_targets(project: &Project, paths: &[PathBuf]) -> Vec<String> {
    let current = std::env::current_dir().unwrap_or_default();
    paths
        .iter()
        .filter_map(|path| {
            let absolute = if path.is_absolute() {
                path.clone()
            } else {
                current.join(path)
            };
            let absolute = absolute.canonicalize().unwrap_or(absolute);
            project.relative(&absolute)
        })
        .collect()
}

enum BaselineMode {
    Apply,
    Write,
}

fn run_check_command(project: &Project, paths: &[PathBuf], mode: BaselineMode) -> Result<ExitCode> {
    let rules = project_rules(project)?;
    if rules.is_empty() {
        bail!(
            "no rules in {}; start from `kotana preset`",
            project.rules_directory().display()
        );
    }
    let scope = if paths.is_empty() {
        Scope::Everything
    } else {
        Scope::Only(relative_targets(project, paths))
    };
    let mut baseline = match mode {
        BaselineMode::Write => Baseline::load(Path::new(""))?,
        BaselineMode::Apply => Baseline::load(&project.baseline_path())?,
    };
    let report = run_check(project, &rules, &scope, &mut baseline)?;
    for error in &report.rule_errors {
        eprintln!("rule error: {error}");
    }
    if let BaselineMode::Write = mode {
        if !report.rule_errors.is_empty() {
            bail!("fix the rule errors before writing a baseline");
        }
        Baseline::write(&project.baseline_path(), &report.findings)?;
        say!(
            "baselined {} finding(s) in .kotana/baseline.json",
            report.findings.len()
        );
        return Ok(ExitCode::SUCCESS);
    }
    for finding in &report.findings {
        say!("{}", finding.render());
    }
    let mut summary = format!("{} finding(s) from {} rule(s)", report.findings.len(), rules.len());
    if report.allowed > 0 {
        summary.push_str(&format!(", {} allowed inline", report.allowed));
    }
    if report.baselined > 0 {
        summary.push_str(&format!(", {} baselined", report.baselined));
    }
    eprintln!("{summary}");
    if report.unused_baseline > 0 {
        eprintln!(
            "{} baseline entr(ies) are fixed; run `kotana check --write-baseline` so they cannot come back",
            report.unused_baseline
        );
    }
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
            for (rule, count) in directives.count(&file.text) {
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

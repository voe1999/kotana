use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::OnceLock;

use anyhow::{Context, Result};
use ast_grep_core::tree_sitter::{LanguageExt, StrDoc};
use ast_grep_core::{AstGrep, Node};
use ast_grep_language::SupportLang;
use globset::{GlobBuilder, GlobMatcher};
use ignore::WalkBuilder;

pub(crate) type SyntaxTree = AstGrep<StrDoc<SupportLang>>;
pub(crate) type SyntaxNode<'r> = Node<'r, StrDoc<SupportLang>>;

const SKIPPED_DIRECTORIES: &[&str] = &[
    ".git",
    "node_modules",
    "target",
    ".build",
    "DerivedData",
    "Pods",
    "dist",
];

pub(crate) struct Project {
    pub root: PathBuf,
    pub rules_override: Option<PathBuf>,
}

impl Project {
    pub(crate) fn locate(start: &Path) -> Result<Project> {
        let start = start
            .canonicalize()
            .with_context(|| format!("cannot open {}", start.display()))?;
        let root = start
            .ancestors()
            .find(|dir| dir.join(".kotana").is_dir() || dir.join(".git").exists())
            .unwrap_or(&start)
            .to_path_buf();
        Ok(Project {
            root,
            rules_override: None,
        })
    }

    pub(crate) fn rules_directory(&self) -> PathBuf {
        self.rules_override
            .clone()
            .unwrap_or_else(|| self.root.join(".kotana").join("rules"))
    }

    pub(crate) fn baseline_path(&self) -> PathBuf {
        self.root.join(".kotana").join("baseline.json")
    }

    pub(crate) fn relative_paths(&self) -> Vec<String> {
        let mut walker = WalkBuilder::new(&self.root);
        walker.hidden(false).require_git(false).filter_entry(|entry| {
            let name = entry.file_name().to_string_lossy();
            !SKIPPED_DIRECTORIES.contains(&name.as_ref())
        });
        let mut paths: Vec<String> = walker
            .build()
            .filter_map(|entry| entry.ok())
            .filter(|entry| entry.file_type().is_some_and(|kind| kind.is_file()))
            .filter_map(|entry| self.relative(entry.path()))
            .collect();
        paths.sort();
        paths
    }

    pub(crate) fn checked_paths(&self) -> Vec<String> {
        let not_ours = self.not_ours();
        self.relative_paths()
            .into_iter()
            .filter(|path| !path.starts_with(".kotana/"))
            .filter(|path| !not_ours.iter().any(|entry| entry.covers(path)))
            .collect()
    }

    pub(crate) fn not_ours(&self) -> Vec<NotOurs> {
        let Ok(text) = std::fs::read_to_string(self.root.join(".gitattributes")) else {
            return Vec::new();
        };
        text.lines()
            .enumerate()
            .filter_map(|(index, line)| {
                let mut words = line.split_whitespace();
                let pattern = words.next().filter(|pattern| !pattern.starts_with('#'))?;
                let attribute = words.find_map(|word| {
                    NOT_OURS_ATTRIBUTES
                        .iter()
                        .find(|name| word == **name || word == format!("{name}=true"))
                })?;
                let anchored = pattern.strip_prefix('/').unwrap_or(pattern);
                let glob = if pattern.trim_end_matches('/').contains('/') {
                    anchored.to_string()
                } else {
                    format!("**/{anchored}")
                };
                let matcher = GlobBuilder::new(&glob)
                    .literal_separator(true)
                    .build()
                    .ok()?
                    .compile_matcher();
                Some(NotOurs {
                    line: index + 1,
                    pattern: pattern.to_string(),
                    attribute: (*attribute).to_string(),
                    matcher,
                })
            })
            .collect()
    }

    pub(crate) fn relative(&self, path: &Path) -> Option<String> {
        let relative = path.strip_prefix(&self.root).ok()?;
        Some(relative.to_string_lossy().replace('\\', "/"))
    }

    pub(crate) fn read(&self, relative_path: &str) -> Option<SourceFile> {
        let text = std::fs::read_to_string(self.root.join(relative_path)).ok()?;
        Some(SourceFile::new(relative_path.to_string(), text))
    }
}

pub(crate) fn under_any(path: &str, prefixes: &[String]) -> bool {
    prefixes.is_empty()
        || prefixes
            .iter()
            .any(|prefix| prefix.is_empty() || path == prefix || path.starts_with(&format!("{prefix}/")))
}

const NOT_OURS_ATTRIBUTES: &[&str] = &["linguist-vendored", "linguist-generated"];

pub(crate) struct NotOurs {
    pub line: usize,
    pub pattern: String,
    pub attribute: String,
    matcher: GlobMatcher,
}

impl NotOurs {
    pub(crate) fn covers(&self, path: &str) -> bool {
        self.matcher.is_match(path)
    }
}

pub(crate) struct SourceFile {
    pub path: String,
    pub language: Option<SupportLang>,
    pub text: String,
    comments_only: OnceLock<String>,
}

pub(crate) const COMMENT_KINDS: &[&str] = &["line_comment", "block_comment", "comment", "multiline_comment"];

impl SourceFile {
    pub(crate) fn new(path: String, text: String) -> SourceFile {
        let language = language_of_path(&path);
        SourceFile {
            path,
            language,
            text,
            comments_only: OnceLock::new(),
        }
    }

    pub(crate) fn comments_only(&self) -> &str {
        self.comments_only.get_or_init(|| {
            let Some(tree) = self.parse() else {
                return self.text.clone();
            };
            let mut kept: Vec<u8> = self
                .text
                .bytes()
                .map(|byte| if byte == b'\n' { b'\n' } else { b' ' })
                .collect();
            for node in tree
                .root()
                .dfs()
                .filter(|node| COMMENT_KINDS.contains(&node.kind().as_ref()))
            {
                let range = node.range();
                kept[range.clone()].copy_from_slice(&self.text.as_bytes()[range]);
            }
            String::from_utf8(kept).unwrap_or_default()
        })
    }

    pub(crate) fn comments_only_line(&self, number: usize) -> &str {
        self.comments_only().lines().nth(number.saturating_sub(1)).unwrap_or("")
    }

    pub(crate) fn parse(&self) -> Option<SyntaxTree> {
        self.language.map(|language| language.ast_grep(&self.text))
    }

    pub(crate) fn parse_with_macro_calls_as_function_calls(&self) -> Option<SyntaxTree> {
        self.language
            .map(|language| language.ast_grep(macro_calls_as_function_calls(&self.text)))
    }

    pub(crate) fn line(&self, number: usize) -> &str {
        self.text.lines().nth(number.saturating_sub(1)).unwrap_or("")
    }

    pub(crate) fn is_generated(&self) -> bool {
        self.generated_marker().is_some()
    }

    pub(crate) fn generated_marker(&self) -> Option<(usize, &str)> {
        self.text
            .lines()
            .take(GENERATED_HEADER_LINES)
            .enumerate()
            .map(|(index, line)| (index + 1, line.trim()))
            .find(|(_, line)| {
                let comment = ["//", "/*", "*", "#"].iter().any(|start| line.starts_with(start));
                let line = line.to_lowercase();
                comment && GENERATED_MARKERS.iter().any(|marker| line.contains(marker))
            })
    }
}

const GENERATED_HEADER_LINES: usize = 5;
const GENERATED_MARKERS: &[&str] = &[
    "@generated",
    "do not edit",
    "generated by",
    "auto-generated",
    "autogenerated",
    "code generated",
];

pub(crate) fn language_of_path(path: &str) -> Option<SupportLang> {
    let extension = Path::new(path).extension()?.to_str()?;
    match extension {
        "rs" => Some(SupportLang::Rust),
        "swift" => Some(SupportLang::Swift),
        "ts" | "mts" | "cts" => Some(SupportLang::TypeScript),
        "tsx" => Some(SupportLang::Tsx),
        "js" | "mjs" | "cjs" | "jsx" => Some(SupportLang::JavaScript),
        _ => None,
    }
}

pub(crate) fn language_named(name: &str) -> Result<SupportLang> {
    SupportLang::from_str(name)
        .map_err(|_| anyhow::anyhow!("unknown language `{name}`; use rust, swift, ts, tsx or js"))
}

pub(crate) fn example_extension(language: SupportLang) -> &'static str {
    match language {
        SupportLang::Rust => "rs",
        SupportLang::Swift => "swift",
        SupportLang::TypeScript => "ts",
        SupportLang::Tsx => "tsx",
        SupportLang::JavaScript => "js",
    }
}

pub(crate) fn line_of(node: &SyntaxNode) -> usize {
    node.start_pos().line() + 1
}

pub(crate) fn collapse_whitespace(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace("( ", "(")
        .replace(", )", ")")
        .replace(",)", ")")
        .replace(" )", ")")
}

static MACRO_CALL: std::sync::LazyLock<regex::Regex> =
    std::sync::LazyLock::new(|| regex::Regex::new(r"\b([A-Za-z_][A-Za-z0-9_]*)!\(").expect("static regex"));

pub(crate) fn contains_macro_call(text: &str) -> bool {
    MACRO_CALL.is_match(text)
}

pub(crate) fn macro_calls_as_function_calls(text: &str) -> String {
    MACRO_CALL.replace_all(text, "${1}_(").into_owned()
}

pub(crate) fn is_test_path(path: &str) -> bool {
    let mut components = path.split('/').peekable();
    while let Some(component) = components.next() {
        let is_file = components.peek().is_none();
        let stem = component.split('.').next().unwrap_or(component);
        if matches!(component, "tests" | "test" | "Tests" | "__tests__" | "e2e")
            || stem.ends_with("Tests")
            || stem.ends_with("_test")
            || (is_file && [".test.", ".spec."].iter().any(|marker| component.contains(marker)))
        {
            return true;
        }
    }
    false
}

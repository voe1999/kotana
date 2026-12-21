use std::collections::BTreeMap;
use std::path::Path;

use anyhow::Result;
use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::source::SourceFile;

#[derive(Clone, Debug)]
pub(crate) struct Finding {
    pub rule: String,
    pub path: String,
    pub line: usize,
    pub message: String,
    pub excerpt: String,
}

impl Finding {
    pub(crate) fn at_line(rule: &str, file: &SourceFile, line: usize, message: String) -> Finding {
        Finding {
            rule: rule.to_string(),
            path: file.path.clone(),
            line,
            message,
            excerpt: file.line(line).trim().to_string(),
        }
    }

    pub(crate) fn render(&self) -> String {
        let location = if self.line == 0 {
            self.path.clone()
        } else {
            format!("{}:{}", self.path, self.line)
        };
        let mut rendered = format!("{location}: [{}] {}", self.rule, self.message);
        if !self.excerpt.is_empty() {
            rendered.push_str(&format!("\n    | {}", self.excerpt));
        }
        rendered
    }
}

pub(crate) enum AllowState {
    NotAllowed,
    Allowed,
    MissingReason,
}

pub(crate) struct AllowDirectives {
    directive: Regex,
}

impl AllowDirectives {
    pub(crate) fn new() -> AllowDirectives {
        AllowDirectives {
            directive: Regex::new(r"kotana-allow:\s*([A-Za-z0-9_.-]+)(.*)").expect("static regex"),
        }
    }

    pub(crate) fn state(&self, rule: &str, file: &SourceFile, line: usize) -> AllowState {
        match self.reason(rule, file, line) {
            None => AllowState::NotAllowed,
            Some(reason) if reason.is_empty() => AllowState::MissingReason,
            Some(_) => AllowState::Allowed,
        }
    }

    pub(crate) fn reason(&self, rule: &str, file: &SourceFile, line: usize) -> Option<String> {
        let reason_in = |text: &str| {
            self.directive
                .captures_iter(text)
                .find(|capture| &capture[1] == rule)
                .map(|capture| capture[2].trim().trim_end_matches("*/").trim().to_string())
        };
        if line == 0 {
            return None;
        }
        if let Some(reason) = reason_in(file.line(line)) {
            return Some(reason);
        }
        let mut unclosed: isize = 0;
        for candidate in (1..line).rev() {
            let text = file.line(candidate);
            if let Some(reason) = reason_in(text) {
                return Some(reason);
            }
            if !is_comment(text) {
                unclosed += bracket_balance(text);
            }
            if unclosed <= 0 && !is_item_head(text) {
                return None;
            }
        }
        None
    }

    pub(crate) fn count(&self, text: &str) -> BTreeMap<String, usize> {
        let mut counts = BTreeMap::new();
        for capture in self.directive.captures_iter(text) {
            *counts.entry(capture[1].to_string()).or_insert(0) += 1;
        }
        counts
    }

    pub(crate) fn is_directive(&self, comment: &str) -> bool {
        self.directive.is_match(comment)
    }
}

fn is_comment(line: &str) -> bool {
    let line = line.trim_start();
    ["//", "/*", "*", "#"].iter().any(|prefix| line.starts_with(prefix)) && !line.starts_with("#[")
}

fn is_item_head(line: &str) -> bool {
    let line = line.trim_start();
    is_comment(line) || line.starts_with("#[") || line.starts_with('@')
}

fn bracket_balance(line: &str) -> isize {
    line.chars()
        .map(|character| match character {
            ')' | ']' | '}' => 1,
            '(' | '[' | '{' => -1,
            _ => 0,
        })
        .sum()
}

#[derive(Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Clone)]
struct BaselineEntry {
    rule: String,
    path: String,
    excerpt: String,
}

impl BaselineEntry {
    fn of(finding: &Finding) -> BaselineEntry {
        BaselineEntry {
            rule: finding.rule.clone(),
            path: finding.path.clone(),
            excerpt: finding.excerpt.clone(),
        }
    }
}

pub(crate) struct Baseline {
    remaining: BTreeMap<BaselineEntry, usize>,
}

impl Baseline {
    pub(crate) fn load(path: &Path) -> Result<Baseline> {
        let mut remaining = BTreeMap::new();
        if path.exists() {
            let entries: Vec<BaselineEntry> = serde_json::from_str(&std::fs::read_to_string(path)?)?;
            for entry in entries {
                *remaining.entry(entry).or_insert(0) += 1;
            }
        }
        Ok(Baseline { remaining })
    }

    pub(crate) fn absorbs(&mut self, finding: &Finding) -> bool {
        match self.remaining.get_mut(&BaselineEntry::of(finding)) {
            Some(count) if *count > 0 => {
                *count -= 1;
                true
            }
            _ => false,
        }
    }

    pub(crate) fn unused(&self) -> usize {
        self.remaining.values().sum()
    }

    pub(crate) fn write(path: &Path, findings: &[Finding]) -> Result<()> {
        let mut entries: Vec<BaselineEntry> = findings.iter().map(BaselineEntry::of).collect();
        entries.sort();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, serde_json::to_string_pretty(&entries)? + "\n")?;
        Ok(())
    }
}

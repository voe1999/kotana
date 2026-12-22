use std::collections::BTreeMap;

use regex::Regex;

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
            return reason_in(file.comments_only_line(1));
        }
        if let Some(reason) = reason_in(file.comments_only_line(line)) {
            return Some(reason);
        }
        let mut unclosed: isize = 0;
        for candidate in (1..line).rev() {
            if let Some(reason) = reason_in(file.comments_only_line(candidate)) {
                return Some(reason);
            }
            let text = file.line(candidate);
            if !is_comment(text) {
                unclosed += bracket_balance(text);
            }
            if unclosed <= 0 && !is_item_head(text) {
                return None;
            }
        }
        None
    }

    pub(crate) fn count(&self, file: &SourceFile) -> BTreeMap<String, usize> {
        let mut counts = BTreeMap::new();
        for capture in self.directive.captures_iter(file.comments_only()) {
            *counts.entry(capture[1].to_string()).or_insert(0) += 1;
        }
        counts
    }

    pub(crate) fn listed(&self, file: &SourceFile) -> Vec<(usize, String, String)> {
        file.comments_only()
            .lines()
            .enumerate()
            .flat_map(|(index, line)| {
                self.directive.captures_iter(line).map(move |capture| {
                    (
                        index + 1,
                        capture[1].to_string(),
                        capture[2].trim().trim_end_matches("*/").trim().to_string(),
                    )
                })
            })
            .collect()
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

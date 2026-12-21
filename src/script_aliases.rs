use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

const CONFIG_NAME: &str = "tsconfig.json";
const EXTENDS_DEPTH: usize = 8;

struct Alias {
    prefix: String,
    suffix: Option<String>,
    target: String,
}

pub(crate) struct ScriptAliases {
    by_directory: BTreeMap<String, Vec<Alias>>,
}

impl ScriptAliases {
    pub(crate) fn load(files: &BTreeSet<&str>, read: impl Fn(&str) -> Option<String>) -> ScriptAliases {
        let by_directory = files
            .iter()
            .filter(|path| **path == CONFIG_NAME || path.ends_with(&format!("/{CONFIG_NAME}")))
            .map(|path| (parent_of(path).to_string(), aliases_of(path, &read)))
            .collect();
        ScriptAliases { by_directory }
    }

    pub(crate) fn resolve(&self, file: &str, specifier: &str) -> Option<String> {
        let mut directory = parent_of(file);
        let aliases = loop {
            if let Some(aliases) = self.by_directory.get(directory) {
                break aliases;
            }
            if directory.is_empty() {
                return None;
            }
            directory = parent_of(directory);
        };
        let (alias, captured) = aliases
            .iter()
            .filter_map(|alias| {
                let rest = specifier.strip_prefix(alias.prefix.as_str())?;
                match &alias.suffix {
                    None => rest.is_empty().then_some((alias, "")),
                    Some(suffix) => rest.strip_suffix(suffix.as_str()).map(|captured| (alias, captured)),
                }
            })
            .max_by_key(|(alias, _)| alias.prefix.len())?;
        let resolved = normalize(&alias.target.replacen('*', captured, 1));
        (!resolved.split('/').any(|segment| segment == "node_modules")).then_some(resolved)
    }
}

fn aliases_of(path: &str, read: &impl Fn(&str) -> Option<String>) -> Vec<Alias> {
    let mut current = path.to_string();
    for _ in 0..EXTENDS_DEPTH {
        let Some(config) = read(&current).and_then(|text| serde_json::from_str::<Value>(&json_from_jsonc(&text)).ok())
        else {
            return Vec::new();
        };
        let options = &config["compilerOptions"];
        if let Some(paths) = options["paths"].as_object() {
            let directory = parent_of(&current);
            let base = match options["baseUrl"].as_str() {
                Some(base_url) => join(directory, base_url),
                None => directory.to_string(),
            };
            return paths
                .iter()
                .filter_map(|(pattern, targets)| {
                    let target = targets.as_array()?.first()?.as_str()?;
                    let (prefix, suffix) = match pattern.split_once('*') {
                        Some((prefix, suffix)) => (prefix.to_string(), Some(suffix.to_string())),
                        None => (pattern.clone(), None),
                    };
                    Some(Alias {
                        prefix,
                        suffix,
                        target: join(&base, target),
                    })
                })
                .collect();
        }
        let Some(parent) = local_extends(&config["extends"]) else {
            return Vec::new();
        };
        let parent = join(parent_of(&current), parent);
        current = if parent.ends_with(".json") {
            parent
        } else {
            format!("{parent}.json")
        };
    }
    Vec::new()
}

fn local_extends(extends: &Value) -> Option<&str> {
    let first = match extends {
        Value::Array(list) => list.first()?,
        other => other,
    };
    first.as_str().filter(|path| path.starts_with('.'))
}

fn parent_of(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(directory, _)| directory)
}

fn join(directory: &str, relative: &str) -> String {
    normalize(&format!("{directory}/{relative}"))
}

pub(crate) fn normalize(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    parts.join("/")
}

pub(crate) fn json_from_jsonc(text: &str) -> String {
    let mut kept = String::with_capacity(text.len());
    let mut characters = text.chars().peekable();
    let mut in_string = false;
    while let Some(character) = characters.next() {
        if in_string {
            kept.push(character);
            match character {
                '\\' => kept.extend(characters.next()),
                '"' => in_string = false,
                _ => {}
            }
            continue;
        }
        match (character, characters.peek()) {
            ('"', _) => {
                in_string = true;
                kept.push(character);
            }
            ('/', Some('/')) => while characters.next_if(|next| *next != '\n').is_some() {},
            ('/', Some('*')) => {
                characters.next();
                let mut previous = ' ';
                for next in characters.by_ref() {
                    if previous == '*' && next == '/' {
                        break;
                    }
                    previous = next;
                }
            }
            (',', _) => {
                let rest: String = characters.clone().collect();
                let after = without_comments_prefix(&rest);
                if !after.starts_with(['}', ']']) {
                    kept.push(character);
                }
            }
            _ => kept.push(character),
        }
    }
    kept
}

fn without_comments_prefix(text: &str) -> &str {
    let mut rest = text.trim_start();
    loop {
        if let Some(line) = rest.strip_prefix("//") {
            rest = line.split_once('\n').map_or("", |(_, after)| after).trim_start();
        } else if let Some(block) = rest.strip_prefix("/*") {
            rest = block.split_once("*/").map_or("", |(_, after)| after).trim_start();
        } else {
            return rest;
        }
    }
}

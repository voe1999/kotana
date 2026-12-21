use ast_grep_core::tree_sitter::LanguageExt;
use serde_json::Value as Json;
use toml::Value as Toml;
use yaml_rust2::{Yaml, YamlLoader};

use crate::script_aliases::json_from_jsonc;
use crate::source::{Project, SyntaxNode, language_of_path};

pub(crate) struct ListedRule {
    pub tool: String,
    pub rule: String,
    pub location: String,
    pub detail: String,
}

fn listed(tool: &str, rule: impl Into<String>, location: &str, detail: impl Into<String>) -> ListedRule {
    ListedRule {
        tool: tool.to_string(),
        rule: rule.into(),
        location: location.to_string(),
        detail: detail.into(),
    }
}

pub(crate) fn native_rules(project: &Project, paths: &[String]) -> Vec<ListedRule> {
    let mut rules = Vec::new();
    for path in paths {
        let file_name = path.rsplit('/').next().unwrap_or(path);
        let Ok(text) = std::fs::read_to_string(project.root.join(path)) else {
            continue;
        };
        let found = match file_name {
            "Cargo.toml" => cargo_lints(path, &text),
            "clippy.toml" | ".clippy.toml" => clippy_config(path, &text),
            "deny.toml" | ".deny.toml" => deny_config(path, &text),
            ".swiftlint.yml" | ".swiftlint.yaml" => swiftlint_config(path, &text),
            "biome.json" | "biome.jsonc" => biome_config(path, &text),
            name if name.starts_with("eslint.config.") => eslint_config(path, &text),
            name if name.starts_with("tsconfig") && name.ends_with(".json") => tsconfig_plugins(path, &text),
            _ => Vec::new(),
        };
        rules.extend(found);
    }
    rules
}

fn toml_value_text(value: &Toml) -> String {
    match value {
        Toml::String(text) => text.clone(),
        Toml::Table(table) => table
            .get("level")
            .map(toml_value_text)
            .unwrap_or_else(|| value.to_string()),
        other => other.to_string(),
    }
}

fn cargo_lints(path: &str, text: &str) -> Vec<ListedRule> {
    let mut rules = Vec::new();
    let Ok(manifest) = text.parse::<toml::Table>() else {
        return rules;
    };
    let tables = [
        manifest.get("lints"),
        manifest.get("workspace").and_then(|workspace| workspace.get("lints")),
    ];
    for lints in tables.into_iter().flatten().filter_map(Toml::as_table) {
        for (tool, entries) in lints {
            let Some(entries) = entries.as_table() else { continue };
            let tool_name = if tool == "rust" { "rustc" } else { tool.as_str() };
            for (lint, level) in entries {
                rules.push(listed(tool_name, lint.clone(), path, toml_value_text(level)));
            }
        }
    }
    rules
}

fn clippy_config(path: &str, text: &str) -> Vec<ListedRule> {
    let mut rules = Vec::new();
    let Ok(config) = text.parse::<toml::Table>() else {
        return rules;
    };
    for (key, value) in &config {
        match value {
            Toml::Array(entries) if key.starts_with("disallowed-") => {
                let lint = key.replace('-', "_");
                for item in entries {
                    let (target, reason) = match item {
                        Toml::String(target) => (target.clone(), String::new()),
                        Toml::Table(table) => (
                            table
                                .get("path")
                                .or_else(|| table.get("name"))
                                .map(toml_value_text)
                                .unwrap_or_default(),
                            table.get("reason").map(toml_value_text).unwrap_or_default(),
                        ),
                        other => (other.to_string(), String::new()),
                    };
                    rules.push(listed("clippy", format!("{lint} {target}"), path, reason));
                }
            }
            other => rules.push(listed("clippy", format!("{key} = {other}"), path, "")),
        }
    }
    rules
}

fn deny_config(path: &str, text: &str) -> Vec<ListedRule> {
    let mut rules = Vec::new();
    let Ok(config) = text.parse::<toml::Table>() else {
        return rules;
    };
    let bans = config.get("bans");
    for item in bans
        .and_then(|bans| bans.get("deny"))
        .and_then(Toml::as_array)
        .into_iter()
        .flatten()
    {
        let (name, wrappers, reason) = match item {
            Toml::String(name) => (name.clone(), String::new(), String::new()),
            Toml::Table(table) => (
                table
                    .get("crate")
                    .or_else(|| table.get("name"))
                    .map(toml_value_text)
                    .unwrap_or_default(),
                table
                    .get("wrappers")
                    .and_then(Toml::as_array)
                    .map(|wrappers| {
                        format!(
                            " except via {}",
                            wrappers.iter().map(toml_value_text).collect::<Vec<_>>().join(", ")
                        )
                    })
                    .unwrap_or_default(),
                table.get("reason").map(toml_value_text).unwrap_or_default(),
            ),
            other => (other.to_string(), String::new(), String::new()),
        };
        rules.push(listed("cargo-deny", format!("ban {name}{wrappers}"), path, reason));
    }
    for item in bans
        .and_then(|bans| bans.get("features"))
        .and_then(Toml::as_array)
        .into_iter()
        .flatten()
    {
        let name = item
            .get("crate")
            .or_else(|| item.get("name"))
            .map(toml_value_text)
            .unwrap_or_default();
        let denied = item.get("deny").map(|deny| deny.to_string()).unwrap_or_default();
        rules.push(listed(
            "cargo-deny",
            format!("features of {name}"),
            path,
            format!("deny {denied}"),
        ));
    }
    if let Some(allowed) = config
        .get("licenses")
        .and_then(|licenses| licenses.get("allow"))
        .and_then(Toml::as_array)
    {
        let names: Vec<String> = allowed.iter().map(toml_value_text).collect();
        rules.push(listed(
            "cargo-deny",
            "licenses",
            path,
            format!("allow {}", names.join(", ")),
        ));
    }
    if let Some(sources) = config.get("sources").and_then(Toml::as_table) {
        for (key, value) in sources {
            rules.push(listed(
                "cargo-deny",
                format!("sources {key}"),
                path,
                toml_value_text(value),
            ));
        }
    }
    rules
}

fn swiftlint_config(path: &str, text: &str) -> Vec<ListedRule> {
    let mut rules = Vec::new();
    let Ok(documents) = YamlLoader::load_from_str(text) else {
        return rules;
    };
    let Some(config) = documents.first() else { return rules };
    let text_of = |value: &Yaml| value.as_str().map(str::to_string).unwrap_or_default();
    if !config["parent_config"].is_badvalue() {
        rules.push(listed(
            "swiftlint",
            "parent_config",
            path,
            text_of(&config["parent_config"]),
        ));
    }
    for key in ["only_rules", "opt_in_rules", "analyzer_rules", "disabled_rules"] {
        for name in config[key].as_vec().into_iter().flatten() {
            rules.push(listed(
                "swiftlint",
                text_of(name),
                path,
                key.trim_end_matches("_rules").replace('_', "-"),
            ));
        }
    }
    if let Some(custom) = config["custom_rules"].as_hash() {
        for (name, body) in custom {
            rules.push(listed("swiftlint", text_of(name), path, text_of(&body["message"])));
        }
    }
    rules
}

fn biome_config(path: &str, text: &str) -> Vec<ListedRule> {
    let mut rules = Vec::new();
    let cleaned: String = text
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n");
    let Ok(config) = serde_json::from_str::<Json>(&cleaned) else {
        return rules;
    };
    let Some(groups) = config["linter"]["rules"].as_object() else {
        return rules;
    };
    for (group, entries) in groups {
        let Some(entries) = entries.as_object() else {
            rules.push(listed("biome", group.clone(), path, entries.to_string()));
            continue;
        };
        for (name, setting) in entries {
            let level = setting
                .as_str()
                .map(str::to_string)
                .or_else(|| setting["level"].as_str().map(str::to_string))
                .unwrap_or_else(|| setting.to_string());
            rules.push(listed("biome", format!("{group}/{name}"), path, level));
        }
    }
    rules
}

fn eslint_config(path: &str, text: &str) -> Vec<ListedRule> {
    let mut rules = Vec::new();
    let Some(language) = language_of_path(path) else {
        return rules;
    };
    let tree = language.ast_grep(text);
    for pair in tree.root().dfs().filter(|node| node.kind() == "pair") {
        if pair.field("key").map(|key| unquote(&key)) != Some("rules".to_string()) {
            continue;
        }
        let Some(object) = pair.field("value").filter(|value| value.kind() == "object") else {
            continue;
        };
        for rule in object.children().filter(|child| child.kind() == "pair") {
            let name = rule.field("key").map(|key| unquote(&key)).unwrap_or_default();
            let Some(value) = rule.field("value") else { continue };
            let messages: Vec<String> = value
                .dfs()
                .filter(|node| {
                    node.kind() == "pair" && node.field("key").map(|key| unquote(&key)).as_deref() == Some("message")
                })
                .filter_map(|node| node.field("value").map(|message| unquote(&message)))
                .collect();
            let level = if value.kind() == "array" {
                value
                    .children()
                    .find(|child| child.is_named())
                    .map(|first| unquote(&first))
                    .unwrap_or_default()
            } else {
                unquote(&value)
            };
            if messages.is_empty() {
                rules.push(listed("eslint", name, path, level));
            } else {
                for message in messages {
                    rules.push(listed("eslint", name.clone(), path, message));
                }
            }
        }
    }
    rules
}

fn tsconfig_plugins(path: &str, text: &str) -> Vec<ListedRule> {
    let mut rules = Vec::new();
    let Ok(config) = serde_json::from_str::<Json>(&json_from_jsonc(text)) else {
        return rules;
    };
    let plugins = config["compilerOptions"]["plugins"].as_array().into_iter().flatten();
    for plugin in plugins.filter(|plugin| plugin["name"] == "@effect/language-service") {
        let severities = plugin["diagnosticSeverity"].as_object().into_iter().flatten();
        for (diagnostic, severity) in severities {
            rules.push(listed(
                "effect",
                diagnostic.clone(),
                path,
                severity.as_str().unwrap_or_default(),
            ));
        }
    }
    rules
}

fn unquote(node: &SyntaxNode) -> String {
    node.text().trim_matches(['"', '\'', '`']).to_string()
}

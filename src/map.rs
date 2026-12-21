use std::collections::BTreeMap;
use std::io::Write;
use std::process::{Command as Process, ExitCode};

use anyhow::{Context, Result, bail};

use crate::outline::{FileOutline, file_outline, keyed_entries, render_file};
use crate::signals::{SignalLimits, signals};
use crate::source::{self, HiddenFiles, Project, SourceFile};

fn under_any(path: &str, prefixes: &[String]) -> bool {
    prefixes.is_empty()
        || prefixes
            .iter()
            .any(|prefix| prefix.is_empty() || path == prefix || path.starts_with(&format!("{prefix}/")))
}

pub(crate) fn print_map(
    project: &Project,
    prefixes: &[String],
    since: Option<&str>,
    limits: &SignalLimits,
) -> Result<ExitCode> {
    if let Some(revision) = since {
        return print_map_changes(project, prefixes, revision);
    }
    let outlines: Vec<FileOutline> = project
        .relative_paths(HiddenFiles::Skip)
        .iter()
        .filter(|path| under_any(path, prefixes))
        .filter_map(|path| project.read(path))
        .filter_map(|file| file_outline(&file))
        .collect();
    for item in &outlines {
        write!(std::io::stdout().lock(), "{}", render_file(item))?;
    }
    let found = signals(&outlines, limits);
    if !found.found.is_empty() {
        say!("\nsignals");
        for signal in found.found {
            say!("  {signal}");
        }
    }
    if !found.seams.is_empty() {
        say!("\nacknowledged seams");
        for seam in found.seams {
            say!("  {seam}");
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn git(project: &Project, arguments: &[&str]) -> Result<String> {
    let output = Process::new("git")
        .arg("-C")
        .arg(&project.root)
        .args(arguments)
        .output()
        .context("cannot run git")?;
    if !output.status.success() {
        bail!(
            "git {}: {}",
            arguments.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

struct ChangedFile {
    before: String,
    after: String,
}

fn changed_files(project: &Project, prefixes: &[String], revision: &str) -> Result<Vec<ChangedFile>> {
    let diff = git(
        project,
        &["diff", "-M", "--name-status", "-z", "--relative", revision, "--"],
    )?;
    let mut fields = diff.split('\0').filter(|field| !field.is_empty());
    let mut changed = Vec::new();
    while let Some(status) = fields.next() {
        let before = fields.next().unwrap_or_default().to_string();
        let after = if status.starts_with('R') {
            fields.next().unwrap_or_default().to_string()
        } else {
            before.clone()
        };
        changed.push(ChangedFile { before, after });
    }
    for path in git(project, &["ls-files", "--others", "--exclude-standard", "-z"])?.split('\0') {
        if !path.is_empty() {
            changed.push(ChangedFile {
                before: path.to_string(),
                after: path.to_string(),
            });
        }
    }
    changed.retain(|file| {
        [&file.before, &file.after]
            .iter()
            .any(|path| source::language_of_path(path).is_some() && under_any(path, prefixes))
    });
    changed.sort_by(|left, right| left.after.cmp(&right.after));
    changed.dedup_by(|left, right| left.after == right.after);
    Ok(changed)
}

fn print_map_changes(project: &Project, prefixes: &[String], revision: &str) -> Result<ExitCode> {
    let mut added_total = 0;
    let mut removed_total = 0;
    let mut files_changed = 0;
    let mut renamed = 0;
    for file in changed_files(project, prefixes, revision)? {
        let keys_at = |path: &str, text: Option<String>| -> Vec<String> {
            text.map(|text| SourceFile::new(path.to_string(), text))
                .and_then(|file| file_outline(&file))
                .map(|item| keyed_entries(&item))
                .unwrap_or_default()
        };
        let before = keys_at(
            &file.before,
            git(project, &["show", &format!("{revision}:./{}", file.before)]).ok(),
        );
        let after = keys_at(
            &file.after,
            std::fs::read_to_string(project.root.join(&file.after)).ok(),
        );
        if file.before != file.after {
            renamed += 1;
        }
        let removed = multiset_difference(&before, &after);
        let added = multiset_difference(&after, &before);
        if added.is_empty() && removed.is_empty() {
            continue;
        }
        files_changed += 1;
        added_total += added.len();
        removed_total += removed.len();
        if file.before == file.after {
            say!("{}", file.after);
        } else {
            say!("{} (renamed from {})", file.after, file.before);
        }
        for key in &removed {
            say!("  - {key}");
        }
        for key in &added {
            say!("  + {key}");
        }
    }
    let renames = if renamed > 0 {
        format!(", {renamed} renamed")
    } else {
        String::new()
    };
    eprintln!("{added_total} added, {removed_total} removed across {files_changed} file(s) since {revision}{renames}");
    Ok(ExitCode::SUCCESS)
}

fn multiset_difference(left: &[String], right: &[String]) -> Vec<String> {
    let mut remaining: BTreeMap<&String, usize> = BTreeMap::new();
    for key in right {
        *remaining.entry(key).or_insert(0) += 1;
    }
    left.iter()
        .filter(|key| match remaining.get_mut(key) {
            Some(count) if *count > 0 => {
                *count -= 1;
                false
            }
            _ => true,
        })
        .cloned()
        .collect()
}

use std::collections::BTreeMap;

use crate::finding::Finding;
use crate::outline::{FileOutline, file_outline};
use crate::rule::{Rule, SignalsCheck};
use crate::signals::type_sizes;
use crate::source::SourceFile;

pub(crate) fn check_signals(rule: &Rule, limits: &SignalsCheck, files: &[SourceFile]) -> Vec<Finding> {
    let outlines: Vec<FileOutline> = files.iter().filter_map(file_outline).collect();
    let by_path: BTreeMap<&str, &SourceFile> = files.iter().map(|file| (file.path.as_str(), file)).collect();
    let mut findings = Vec::new();
    if let Some(limit) = limits.file_lines {
        for outline in outlines.iter().filter(|outline| outline.lines > limit) {
            findings.push(Finding {
                rule: rule.id.clone(),
                path: outline.path.clone(),
                line: 1,
                message: format!("{} lines, more than {limit}. {}", outline.lines, rule.message),
                excerpt: String::new(),
            });
        }
    }
    if let Some(limit) = limits.type_members {
        for size in type_sizes(&outlines).into_iter().filter(|size| size.members > limit) {
            let Some(place) = size
                .places
                .iter()
                .find(|place| place.declares)
                .or_else(|| size.places.first())
            else {
                continue;
            };
            let Some(file) = by_path.get(place.path) else { continue };
            findings.push(Finding::at_line(
                &rule.id,
                file,
                place.line,
                format!(
                    "`{}` has {} members across {} file(s), more than {limit}. {}",
                    size.name,
                    size.members,
                    size.files(),
                    rule.message
                ),
            ));
        }
    }
    findings
}

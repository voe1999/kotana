use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Result, bail};
use serde::Deserialize;

use crate::rule::{
    ConditionalImports, DevDependencies, ForbidCheck, ForbiddenModules, LayersCheck, NamePatterns, PathUnit, Reach,
    Siblings, TypeReferences, UniqueCheck, UnitSettings, Unlisted,
};
use crate::rule_file::{OneOrMany, compile_globs, one_or_many};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct LayersFile {
    #[serde(default)]
    order: Vec<OneOrMany>,
    #[serde(default)]
    siblings: Siblings,
    #[serde(default)]
    unlisted: Unlisted,
    #[serde(default)]
    dev_dependencies: DevDependencies,
    #[serde(default)]
    units: BTreeMap<String, String>,
    #[serde(default)]
    may_use: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    may_use_reach: Reach,
    forbid: Option<toml::Value>,
    #[serde(default)]
    type_references: TypeReferences,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ForbidFile {
    #[serde(deserialize_with = "one_or_many")]
    from: Vec<String>,
    to: Option<OneOrMany>,
    only: Option<OneOrMany>,
    #[serde(default)]
    transitive: bool,
    #[serde(default)]
    conditional_imports: ConditionalImports,
    #[serde(default)]
    dev_dependencies: DevDependencies,
    #[serde(default)]
    units: BTreeMap<String, String>,
    #[serde(default)]
    type_references: TypeReferences,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct UniqueFile {
    #[serde(default)]
    units: BTreeMap<String, String>,
    #[serde(default)]
    allow: Vec<String>,
}

pub(crate) fn compile_unique(unique: UniqueFile) -> Result<UniqueCheck> {
    Ok(UniqueCheck {
        units: UnitSettings {
            path_units: compile_units(&unique.units)?,
            dev_dependencies: DevDependencies::default(),
            type_references: TypeReferences::default(),
        },
        allowed: unique.allow,
    })
}

fn compile_units(units: &BTreeMap<String, String>) -> Result<Vec<PathUnit>> {
    units
        .iter()
        .map(|(name, pattern)| {
            Ok(PathUnit {
                name: name.clone(),
                pattern: pattern.clone(),
                globs: compile_globs(std::slice::from_ref(pattern))?,
            })
        })
        .collect()
}

pub(crate) fn compile_layers(layers: LayersFile) -> Result<LayersCheck> {
    if layers.forbid.is_some() {
        bail!(
            "[[layers.forbid]] is now its own rule: move each ban to a file of its own with a [forbid] table and a message for that ban"
        );
    }
    Ok(LayersCheck {
        units: UnitSettings {
            path_units: compile_units(&layers.units)?,
            dev_dependencies: layers.dev_dependencies,
            type_references: layers.type_references,
        },
        order: layers.order.into_iter().map(OneOrMany::into_vec).collect(),
        siblings: layers.siblings,
        unlisted: layers.unlisted,
        may_use: allowed_units(&layers.may_use, layers.may_use_reach),
    })
}

pub(crate) fn compile_forbid(forbid: ForbidFile) -> Result<ForbidCheck> {
    let modules = match (forbid.to, forbid.only) {
        (Some(to), None) => ForbiddenModules::Listed(NamePatterns(compile_globs(&to.into_vec())?)),
        (None, Some(_)) if forbid.transitive => {
            bail!("`transitive` follows `to`; with `only`, every module a library uses would be reported")
        }
        (None, Some(only)) => ForbiddenModules::Unlisted(NamePatterns(compile_globs(&only.into_vec())?)),
        _ => bail!("[forbid] needs exactly one of `to` (the modules banned) or `only` (the modules allowed)"),
    };
    Ok(ForbidCheck {
        units: UnitSettings {
            path_units: compile_units(&forbid.units)?,
            dev_dependencies: forbid.dev_dependencies,
            type_references: forbid.type_references,
        },
        from: NamePatterns(compile_globs(&forbid.from)?),
        modules,
        transitive: forbid.transitive,
        conditional_imports: forbid.conditional_imports,
    })
}

fn allowed_units(table: &BTreeMap<String, Vec<String>>, reach: Reach) -> BTreeMap<String, BTreeSet<String>> {
    table
        .iter()
        .map(|(unit, direct)| {
            let mut allowed: BTreeSet<String> = BTreeSet::new();
            let mut pending: Vec<&String> = direct.iter().collect();
            while let Some(next) = pending.pop() {
                if allowed.insert(next.clone()) && reach == Reach::Transitive {
                    pending.extend(table.get(next).into_iter().flatten());
                }
            }
            (unit.clone(), allowed)
        })
        .collect()
}

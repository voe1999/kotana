use std::path::Path;

use anyhow::{Context, Result, bail};

use crate::rule::Rule;
use crate::rule_file::{load_rules, parse_rule};

pub(crate) const BUILTIN_RULES: &[(&str, &str)] = &[
    (
        "no-blanket-suppressions",
        include_str!("../rules/no-blanket-suppressions.toml"),
    ),
    ("no-bucket-names", include_str!("../rules/no-bucket-names.toml")),
    ("no-comments", include_str!("../rules/no-comments.toml")),
    ("no-skipped-tests", include_str!("../rules/no-skipped-tests.toml")),
    ("no-swallowed-errors", include_str!("../rules/no-swallowed-errors.toml")),
    ("no-vague-names", include_str!("../rules/no-vague-names.toml")),
    ("rust-tests-assert", include_str!("../rules/rust-tests-assert.toml")),
    ("rust-typed-errors", include_str!("../rules/rust-typed-errors.toml")),
    (
        "swift-6-language-mode",
        include_str!("../rules/swift-6-language-mode.toml"),
    ),
    (
        "swift-actors-are-effect-state",
        include_str!("../rules/swift-actors-are-effect-state.toml"),
    ),
    (
        "swift-actors-not-locks",
        include_str!("../rules/swift-actors-not-locks.toml"),
    ),
    (
        "swift-async-not-callbacks",
        include_str!("../rules/swift-async-not-callbacks.toml"),
    ),
    (
        "swift-background-time-from-state",
        include_str!("../rules/swift-background-time-from-state.toml"),
    ),
    (
        "swift-checked-concurrency",
        include_str!("../rules/swift-checked-concurrency.toml"),
    ),
    (
        "swift-classes-hold-no-state",
        include_str!("../rules/swift-classes-hold-no-state.toml"),
    ),
    (
        "swift-equality-compares-values",
        include_str!("../rules/swift-equality-compares-values.toml"),
    ),
    (
        "swift-isolation-not-threads",
        include_str!("../rules/swift-isolation-not-threads.toml"),
    ),
    (
        "swift-layout-methods-have-no-effects",
        include_str!("../rules/swift-layout-methods-have-no-effects.toml"),
    ),
    (
        "swift-no-assume-isolated",
        include_str!("../rules/swift-no-assume-isolated.toml"),
    ),
    (
        "swift-no-blocking-waits",
        include_str!("../rules/swift-no-blocking-waits.toml"),
    ),
    ("swift-no-combine", include_str!("../rules/swift-no-combine.toml")),
    (
        "swift-no-deferred-work",
        include_str!("../rules/swift-no-deferred-work.toml"),
    ),
    (
        "swift-no-global-state",
        include_str!("../rules/swift-no-global-state.toml"),
    ),
    ("swift-no-main-queue", include_str!("../rules/swift-no-main-queue.toml")),
    (
        "swift-no-mainactor-run",
        include_str!("../rules/swift-no-mainactor-run.toml"),
    ),
    ("swift-no-tasks", include_str!("../rules/swift-no-tasks.toml")),
    (
        "swift-notifications-as-sequences",
        include_str!("../rules/swift-notifications-as-sequences.toml"),
    ),
    (
        "swift-reducers-are-pure",
        include_str!("../rules/swift-reducers-are-pure.toml"),
    ),
    (
        "swift-render-methods-have-no-effects",
        include_str!("../rules/swift-render-methods-have-no-effects.toml"),
    ),
    (
        "swift-sessions-live-in-resources",
        include_str!("../rules/swift-sessions-live-in-resources.toml"),
    ),
    (
        "swift-state-in-the-store",
        include_str!("../rules/swift-state-in-the-store.toml"),
    ),
    (
        "swift-structured-tasks",
        include_str!("../rules/swift-structured-tasks.toml"),
    ),
    (
        "swift-task-sleep-for",
        include_str!("../rules/swift-task-sleep-for.toml"),
    ),
    ("swift-tests-assert", include_str!("../rules/swift-tests-assert.toml")),
    (
        "swift-tests-no-sleep",
        include_str!("../rules/swift-tests-no-sleep.toml"),
    ),
    (
        "swift-timers-as-tasks",
        include_str!("../rules/swift-timers-as-tasks.toml"),
    ),
    (
        "swift-transient-values-are-listed",
        include_str!("../rules/swift-transient-values-are-listed.toml"),
    ),
    (
        "swift-type-shadows-module",
        include_str!("../rules/swift-type-shadows-module.toml"),
    ),
    (
        "swift-views-await-only-the-store",
        include_str!("../rules/swift-views-await-only-the-store.toml"),
    ),
    (
        "swift-views-hold-no-state",
        include_str!("../rules/swift-views-hold-no-state.toml"),
    ),
    (
        "swift-warnings-are-errors",
        include_str!("../rules/swift-warnings-are-errors.toml"),
    ),
    (
        "tests-name-the-error",
        include_str!("../rules/tests-name-the-error.toml"),
    ),
    (
        "ts-components-do-no-io",
        include_str!("../rules/ts-components-do-no-io.toml"),
    ),
    (
        "ts-components-hold-no-state",
        include_str!("../rules/ts-components-hold-no-state.toml"),
    ),
    (
        "ts-components-set-no-timers",
        include_str!("../rules/ts-components-set-no-timers.toml"),
    ),
    (
        "ts-components-stay-in-react",
        include_str!("../rules/ts-components-stay-in-react.toml"),
    ),
    (
        "ts-current-react-apis",
        include_str!("../rules/ts-current-react-apis.toml"),
    ),
    (
        "ts-effect-typed-errors",
        include_str!("../rules/ts-effect-typed-errors.toml"),
    ),
    (
        "ts-function-components",
        include_str!("../rules/ts-function-components.toml"),
    ),
    ("ts-no-effect-hooks", include_str!("../rules/ts-no-effect-hooks.toml")),
    ("ts-no-module-state", include_str!("../rules/ts-no-module-state.toml")),
    ("ts-no-raw-html", include_str!("../rules/ts-no-raw-html.toml")),
    (
        "ts-react-compiler-memoizes",
        include_str!("../rules/ts-react-compiler-memoizes.toml"),
    ),
    (
        "ts-reducers-are-pure",
        include_str!("../rules/ts-reducers-are-pure.toml"),
    ),
    (
        "ts-redux-with-toolkit",
        include_str!("../rules/ts-redux-with-toolkit.toml"),
    ),
    (
        "ts-selectors-return-stable-values",
        include_str!("../rules/ts-selectors-return-stable-values.toml"),
    ),
    (
        "ts-state-lives-in-the-store",
        include_str!("../rules/ts-state-lives-in-the-store.toml"),
    ),
    (
        "ts-store-checks-stay-on",
        include_str!("../rules/ts-store-checks-stay-on.toml"),
    ),
    (
        "ts-store-updates-are-not-transitions",
        include_str!("../rules/ts-store-updates-are-not-transitions.toml"),
    ),
    ("ts-tests-assert", include_str!("../rules/ts-tests-assert.toml")),
];

pub(crate) fn built_in_rules() -> Result<Vec<Rule>> {
    BUILTIN_RULES
        .iter()
        .map(|(id, text)| {
            let source_path = format!("built in: {id}");
            let mut rule = parse_rule(id, &source_path, text).with_context(|| source_path.clone())?;
            rule.built_in = true;
            Ok(rule)
        })
        .collect()
}

pub(crate) fn project_and_built_in_rules(directory: &Path, relative_directory: &str) -> Result<Vec<Rule>> {
    let own = load_rules(directory, relative_directory)?;
    if let Some(copy) = own
        .iter()
        .find(|rule| BUILTIN_RULES.iter().any(|(id, _)| *id == rule.id))
    {
        bail!(
            "{} has the name of a rule built into kotana, which always applies; delete the file, or give a rule of your own another name",
            copy.source_path
        );
    }
    let mut rules = built_in_rules()?;
    rules.extend(own);
    Ok(rules)
}

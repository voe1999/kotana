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
        "swift-actors-not-locks",
        include_str!("../rules/swift-actors-not-locks.toml"),
    ),
    (
        "swift-checked-concurrency",
        include_str!("../rules/swift-checked-concurrency.toml"),
    ),
    (
        "swift-no-blocking-waits",
        include_str!("../rules/swift-no-blocking-waits.toml"),
    ),
    (
        "swift-observable-not-observableobject",
        include_str!("../rules/swift-observable-not-observableobject.toml"),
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
        "swift-type-shadows-module",
        include_str!("../rules/swift-type-shadows-module.toml"),
    ),
    (
        "tests-name-the-error",
        include_str!("../rules/tests-name-the-error.toml"),
    ),
    (
        "ts-effect-typed-errors",
        include_str!("../rules/ts-effect-typed-errors.toml"),
    ),
    ("ts-tests-assert", include_str!("../rules/ts-tests-assert.toml")),
];

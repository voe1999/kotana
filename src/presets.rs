pub(crate) const PRESETS: &[(&str, &str)] = &[
    ("taste.md", include_str!("../presets/taste.md")),
    ("agent-guide.md", include_str!("../presets/agent-guide.md")),
    (
        "rules/no-vague-names.toml",
        include_str!("../presets/rules/no-vague-names.toml"),
    ),
    (
        "rules/no-bucket-names.toml",
        include_str!("../presets/rules/no-bucket-names.toml"),
    ),
    (
        "rules/no-comments.toml",
        include_str!("../presets/rules/no-comments.toml"),
    ),
    (
        "rules/no-skipped-tests.toml",
        include_str!("../presets/rules/no-skipped-tests.toml"),
    ),
    (
        "rules/no-local-paths.toml",
        include_str!("../presets/rules/no-local-paths.toml"),
    ),
    (
        "rules/markdown-files.toml",
        include_str!("../presets/rules/markdown-files.toml"),
    ),
    (
        "rules/no-swallowed-errors.toml",
        include_str!("../presets/rules/no-swallowed-errors.toml"),
    ),
    (
        "rules/no-blanket-suppressions.toml",
        include_str!("../presets/rules/no-blanket-suppressions.toml"),
    ),
    (
        "rules/no-hidden-inputs.toml",
        include_str!("../presets/rules/no-hidden-inputs.toml"),
    ),
    (
        "rules/ts-effect-typed-errors.toml",
        include_str!("../presets/rules/ts-effect-typed-errors.toml"),
    ),
    (
        "rules/rust-typed-errors.toml",
        include_str!("../presets/rules/rust-typed-errors.toml"),
    ),
    (
        "rules/swift-checked-concurrency.toml",
        include_str!("../presets/rules/swift-checked-concurrency.toml"),
    ),
    (
        "rules/tests-name-the-error.toml",
        include_str!("../presets/rules/tests-name-the-error.toml"),
    ),
    (
        "rules/rust-tests-assert.toml",
        include_str!("../presets/rules/rust-tests-assert.toml"),
    ),
    (
        "rules/swift-tests-assert.toml",
        include_str!("../presets/rules/swift-tests-assert.toml"),
    ),
    (
        "rules/ts-tests-assert.toml",
        include_str!("../presets/rules/ts-tests-assert.toml"),
    ),
    (
        "rules/swift-type-shadows-module.toml",
        include_str!("../presets/rules/swift-type-shadows-module.toml"),
    ),
    ("rules/layers.toml", include_str!("../presets/rules/layers.toml")),
    ("rules/forbid.toml", include_str!("../presets/rules/forbid.toml")),
    (
        "rust/Cargo-lints.toml",
        include_str!("../presets/rust/Cargo-lints.toml"),
    ),
    ("rust/clippy.toml", include_str!("../presets/rust/clippy.toml")),
    ("rust/deny.toml", include_str!("../presets/rust/deny.toml")),
    ("swift/.swiftlint.yml", include_str!("../presets/swift/.swiftlint.yml")),
    ("ts/eslint.config.js", include_str!("../presets/ts/eslint.config.js")),
    (
        "ts/tsconfig.effect.json",
        include_str!("../presets/ts/tsconfig.effect.json"),
    ),
];

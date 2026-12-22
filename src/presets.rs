pub(crate) const PRESETS: &[(&str, &str)] = &[
    ("taste.md", include_str!("../presets/taste.md")),
    ("agent-guide.md", include_str!("../presets/agent-guide.md")),
    (
        "rules/no-local-paths.toml",
        include_str!("../presets/rules/no-local-paths.toml"),
    ),
    (
        "rules/markdown-files.toml",
        include_str!("../presets/rules/markdown-files.toml"),
    ),
    (
        "rules/no-hidden-inputs.toml",
        include_str!("../presets/rules/no-hidden-inputs.toml"),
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
    ("swift/concurrency.md", include_str!("../presets/swift/concurrency.md")),
    ("ts/eslint.config.js", include_str!("../presets/ts/eslint.config.js")),
    (
        "ts/tsconfig.effect.json",
        include_str!("../presets/ts/tsconfig.effect.json"),
    ),
];

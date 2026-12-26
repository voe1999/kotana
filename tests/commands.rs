mod fixture;

use std::process::Command;

use fixture::*;

#[test]
fn a_generated_file_is_neither_checked_nor_mapped() {
    let fixture = Fixture::new();
    fixture
        .rule("vague", VAGUE_NAMES)
        .write(
            "src/bindings.ts",
            "// Code generated from schema.json.\nexport class PeerManager {}\n",
        )
        .write("src/lib.rs", "// @generated\npub struct PeerManager;\n")
        .write("src/peer.ts", "export class Peer {}\n");
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 0, "{}", outcome.stdout);
    assert!(
        outcome.stderr.contains(", 2 generated file(s) not checked"),
        "{}",
        outcome.stderr
    );
    let allows = fixture.kotana(&["allows"]);
    assert_eq!(
        allows.stdout,
        "src/bindings.ts:1: [generated] not checked: // Code generated from schema.json.\nsrc/lib.rs:1: [generated] not checked: // @generated\n",
        "{}",
        allows.stderr
    );
    assert!(
        allows
            .stderr
            .contains("0 allow(s), 0 path pattern(s) not checked, 2 generated file(s) not checked"),
        "{}",
        allows.stderr
    );
    let map = fixture.kotana(&["map"]);
    fixture.write(
        "src/notes.ts",
        "export const label = \"do not edit\";\nexport class NoteManager {}\n",
    );
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(
        outcome.findings_of("vague"),
        ["src/notes.ts:2: [vague] `NoteManager` uses \"manager\". Name the mechanism."],
        "{}",
        outcome.stdout
    );
    assert_eq!(
        map.stdout, "src/peer.ts  (1 lines)\n  export class Peer  :1\n",
        "{}",
        map.stderr
    );
}

#[test]
fn only_the_named_files_are_reported_in_hook_mode() {
    let fixture = Fixture::new();
    fixture
        .rule("vague", VAGUE_NAMES)
        .write("src/a.rs", "pub struct AManager;\n")
        .write("src/b.rs", "pub struct BManager;\n");
    let outcome = fixture.kotana(&["check", "src/b.rs"]);
    assert_eq!(outcome.code, 1);
    assert!(
        outcome.stdout.contains("BManager") && !outcome.stdout.contains("AManager"),
        "{}",
        outcome.stdout
    );
}

#[test]
fn a_named_directory_checks_every_file_under_it() {
    let fixture = Fixture::new();
    fixture
        .rule("vague", VAGUE_NAMES)
        .write("Packages/Core/Sources/a.rs", "pub struct AManager;\n")
        .write("Packages/CoreKit/b.rs", "pub struct BManager;\n")
        .write("src/c.rs", "pub struct CManager;\n");
    for outcome in [
        fixture.kotana(&["check", "Packages/Core"]),
        fixture.kotana(&["check", "Packages/Core/"]),
        run_in(&fixture.root.join("Packages"), &["check", "Core"]),
    ] {
        assert_eq!(outcome.code, 1, "{}", outcome.stderr);
        assert_eq!(outcome.findings_of("vague").len(), 1, "{}", outcome.stdout);
        assert!(outcome.stdout.contains("AManager"), "{}", outcome.stdout);
    }
    let everything = run_in(&fixture.root.join("Packages"), &["check", ".."]);
    assert_eq!(everything.findings_of("vague").len(), 3, "{}", everything.stdout);
}

#[test]
fn a_named_path_that_is_missing_or_outside_the_project_is_an_error() {
    let fixture = Fixture::new();
    fixture
        .rule("vague", VAGUE_NAMES)
        .write("src/a.rs", "pub struct AManager;\n");
    let missing = fixture.kotana(&["check", "src/a.rs", "nope.rs"]);
    assert_eq!(missing.code, 2, "{}", missing.stdout);
    assert!(missing.stderr.contains("cannot read nope.rs"), "{}", missing.stderr);
    let outside = fixture.kotana(&["check", "/"]);
    assert_eq!(outside.code, 2, "{}", outside.stdout);
    assert!(
        outside.stderr.contains("/ is outside the project"),
        "{}",
        outside.stderr
    );
    let mapped = fixture.kotana(&["map", "nope"]);
    assert_eq!(mapped.code, 2, "{}", mapped.stdout);
}

#[test]
fn every_built_in_and_template_rule_proves_itself() {
    let fixture = Fixture::new();
    let presets = run_in(&fixture.root, &["preset"]).stdout;
    for name in presets.lines().filter(|line| line.starts_with("rules/")) {
        let text = run_in(&fixture.root, &["preset", name]).stdout;
        if name == "rules/layers.toml" || name == "rules/forbid.toml" {
            fixture.write(&format!(".kotana/dependency-{name}"), &text);
        } else {
            fixture.write(&format!(".kotana/{name}"), &text);
        }
    }
    let dependencies = fixture.kotana(&["check", "--rules", ".kotana/dependency-rules"]);
    assert!(!dependencies.stderr.contains("rule error"), "{}", dependencies.stderr);
    assert!(
        dependencies.stdout.contains("[layers]") && dependencies.stdout.contains("[forbid]"),
        "{}",
        dependencies.stdout
    );
    fixture
        .write("src/main.rs", "fn main() {}\n")
        .write("base-unit/src/lib.rs", "pub fn add(a: u32, b: u32) -> u32 { a + b }\n")
        .write("Sources/App/App.swift", "let x = 1\n")
        .write(
            "Package.swift",
            "// swift-tools-version: 6.2\nimport PackageDescription\n\nlet package = Package(name: \"App\", targets: [.target(name: \"App\", swiftSettings: [.treatAllWarnings(as: .error)])])\n",
        )
        .write(
            "Tests/AppTests/AppTests.swift",
            "import Testing\n\n@Test func adds() {\n  #expect(1 + 1 == 2)\n}\n",
        )
        .write("web/a.ts", "export const y = 1;\n")
        .write("README.md", "# x\n");
    let outcome = fixture.kotana(&["check"]);
    assert!(!outcome.stderr.contains("rule error"), "{}", outcome.stderr);
    assert_eq!(outcome.code, 0, "{}\n{}", outcome.stdout, outcome.stderr);
}

const FILE_SIZE: &str = r#"
message = "Split the file by concern."

[signals]
file_lines = 4
type_members = 2

[[example]]
lang = "rust"
bad = ["fn a() {}\nfn b() {}\nfn c() {}\nfn d() {}\nfn e() {}", "struct S;\nimpl S {\n    fn a() {}\n    fn b() {}\n    fn c() {}\n}"]
good = ["fn a() {}\nfn b() {}\nfn c() {}\nfn d() {}", "struct S;\nimpl S { fn a() {} fn b() {} }"]
"#;

#[test]
fn a_signals_rule_fails_a_file_or_type_that_grows_past_its_limit() {
    let fixture = Fixture::new();
    fixture
        .rule("size", FILE_SIZE)
        .write(
            "src/lib.rs",
            "pub struct Big;\nimpl Big {\n    fn a() {}\n    fn b() {}\n}\n",
        )
        .write("src/more.rs", "use crate::Big;\nimpl Big {\n    fn c() {}\n}\n")
        .write(
            "src/table.rs",
            "// kotana-allow: size a generated table\nfn a() {}\nfn b() {}\nfn c() {}\nfn d() {}\n",
        );
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 1, "{}", outcome.stderr);
    assert_eq!(
        outcome
            .stdout
            .lines()
            .filter(|line| line.starts_with("src/"))
            .collect::<Vec<_>>(),
        [
            "src/lib.rs:1: [size] 5 lines, more than 4. Split the file by concern.",
            "src/lib.rs:1: [size] `Big` has 3 members across 2 file(s), more than 2. Split the file by concern.",
        ],
        "{}",
        outcome.stdout
    );
    fixture.write(
        "src/grown.rs",
        "fn a() {}\nfn b() {}\nfn c() {}\nfn d() {}\nfn e() {}\n",
    );
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 1, "{}", outcome.stderr);
    assert!(
        outcome.stdout.contains("src/grown.rs:1: [size] 5 lines, more than 4."),
        "{}",
        outcome.stdout
    );
}

#[test]
fn rules_lists_kotana_rules_and_native_configs() {
    let fixture = Fixture::new();
    fixture
        .rule("vague", VAGUE_NAMES)
        .write("Cargo.toml", "[package]\nname = \"x\"\n[lints.clippy]\ntodo = \"deny\"\n")
        .write("clippy.toml", "disallowed-methods = [{ path = \"std::time::Instant::now\", reason = \"Time is an input.\" }]\n")
        .write(".swiftlint.yml", "custom_rules:\n  clock:\n    regex: Date.now\n    message: Use SystemClock.\n")
        .write("eslint.config.js", "export default [{ rules: { \"no-restricted-syntax\": [\"error\", { selector: \"X\", message: \"Use the owner.\" }] } }];\n")
        .write(
            "tsconfig.json",
            "{\n  // Effect diagnostics\n  \"compilerOptions\": { \"plugins\": [{ \"name\": \"@effect/language-service\", \"diagnosticSeverity\": { \"globalDateInEffect\": \"error\" } }] },\n}\n",
        );
    let outcome = fixture.kotana(&["rules"]);
    for expected in [
        "vague [names]",
        "clippy",
        "todo",
        "disallowed_methods std::time::Instant::now",
        "Time is an input.",
        "swiftlint",
        "Use SystemClock.",
        "eslint",
        "Use the owner.",
        "globalDateInEffect",
        "tsconfig.json",
    ] {
        assert!(
            outcome.stdout.contains(expected),
            "missing {expected}:\n{}",
            outcome.stdout
        );
    }
}

#[test]
fn a_single_star_glob_stays_inside_one_directory() {
    let fixture = Fixture::new();
    fixture
        .rule(
            "no-loose-features",
            r#"
message = "Put features in a domain directory."
include = ["Features/*.swift"]
[files]
allow = []
[[example]]
bad = ["Features/Destination.swift"]
good = ["Features/Navigation/Destination.swift"]
"#,
        )
        .write("Features/Loose.swift", "struct Loose {}\n")
        .write("Features/Navigation/Destination.swift", "struct Destination {}\n");
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 1, "{}", outcome.stderr);
    assert!(outcome.stdout.contains("Features/Loose.swift"), "{}", outcome.stdout);
    assert!(!outcome.stdout.contains("Destination.swift"), "{}", outcome.stdout);
}

#[test]
fn hidden_files_are_checked_unless_git_ignores_them() {
    let fixture = Fixture::new();
    fixture
        .rule(
            "no-tokens",
            r#"
message = "Read the token from the environment."
include = ["**/*"]
[pattern]
regex = 'token=\w+'
[[example]]
lang = "rust"
bad = "let line = \"token=abc\";"
good = "let line = std::env::var(\"TOKEN\");"
"#,
        )
        .rule(
            "npmrc",
            "message = \"Keep the registry setting.\"\ninclude = [\".npmrc\"]\n[required]\nregex = 'registry='\n[[example]]\npath = \".npmrc\"\nbad = \"save-exact=true\"\ngood = \"registry=x\"\n",
        )
        .write(".gitignore", ".secrets/\n")
        .write(".npmrc", "token=abc\n")
        .write(".claude/skills/check/scripts/run.ts", "const line = 'token=abc';\n")
        .write(".secrets/local.env", "token=abc\n")
        .write(".git/config", "token=abc\n");
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 1, "{}{}", outcome.stdout, outcome.stderr);
    let lines: Vec<&str> = outcome
        .stdout
        .lines()
        .filter(|line| !line.starts_with("    |"))
        .collect();
    assert_eq!(
        lines,
        [
            ".claude/skills/check/scripts/run.ts:1: [no-tokens] Read the token from the environment.",
            ".npmrc: [npmrc] nothing here matches `registry=`. Keep the registry setting.",
            ".npmrc:1: [no-tokens] Read the token from the environment.",
        ],
        "{}",
        outcome.stdout
    );
}

#[test]
fn a_closed_pipe_ends_output_quietly() {
    let fixture = Fixture::new();
    let body: String = (0..5000).map(|index| format!("struct Type{index} {{}}\n")).collect();
    fixture.write("Big.swift", &body);
    let mut child = Command::new(env!("CARGO_BIN_EXE_kotana"))
        .current_dir(&fixture.root)
        .args(["tree", "Big.swift"])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("kotana runs");
    drop(child.stdout.take());
    let output = child.wait_with_output().expect("kotana exits");
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty(), "{}", String::from_utf8_lossy(&output.stderr));
}

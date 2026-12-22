mod fixture;

use fixture::*;

#[test]
fn a_syntax_pattern_has_one_owner_file() {
    let fixture = Fixture::new();
    fixture
        .rule(
            "clock",
            "message = \"Time comes from SystemClock.\"\nexclude = [\"**/SystemClock.swift\"]\n[pattern]\nsyntax = \"Date.now\"\nlang = \"swift\"\n[[example]]\nlang = \"swift\"\nbad = \"let t = Date.now\"\ngood = \"let t = clock.now\"\n",
        )
        .write("Sources/Core/SystemClock.swift", "struct SystemClock { var now: Date { Date.now } }\n")
        .write("Sources/Core/Feed.swift", "func stamp() -> Date {\n    return Date.now\n}\n// Date.now in a comment is fine\n");
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 1);
    assert!(
        outcome.stdout.contains("Sources/Core/Feed.swift:2: [clock]"),
        "{}",
        outcome.stdout
    );
    assert_eq!(outcome.stdout.matches("[clock]").count(), 1, "{}", outcome.stdout);
}

#[test]
fn a_regex_pattern_skips_comments_unless_asked() {
    let fixture = Fixture::new();
    fixture
        .rule(
            "skip",
            // kotana-allow: no-skipped-tests fixture text for the skip rule itself
            "message = \"Never skip a test.\"\n[pattern]\nregex = '\\bit\\.skip\\b'\n[[example]]\nlang = \"ts\"\nbad = \"it.skip('x', () => {});\"\n",
        )
        // kotana-allow: no-skipped-tests fixture text for the skip rule itself
        .write("a.test.ts", "// it.skip is banned\nit.skip('loads', () => {});\n");
    let outcome = fixture.kotana(&["check"]);
    let found = outcome.findings_of("skip").join("\n");
    assert!(
        found.contains("a.test.ts:2:") && !found.contains("a.test.ts:1:"),
        "{}",
        outcome.stdout
    );
}

#[test]
fn a_required_pattern_flags_files_that_lack_it() {
    let fixture = Fixture::new();
    fixture
        .rule(
            "mac-files-use-appkit",
            r#"
message = "Platform-neutral Swift belongs in Shared/."
include = ["AppMac/**/*.swift"]
[required]
syntax = "import AppKit"
lang = "swift"
[[example]]
lang = "swift"
bad = "import Foundation\nstruct FeedModel {}"
good = "import AppKit\nfinal class FeedView: NSView {}"
"#,
        )
        .write(
            "AppMac/FeedView.swift",
            "import AppKit\nfinal class FeedView: NSView {}\n",
        )
        .write(
            "AppMac/Feed/FeedModel.swift",
            "import Foundation\n// import AppKit\nstruct FeedModel {}\n",
        );
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 1, "{}", outcome.stderr);
    assert!(
        outcome.stdout.contains(
            "AppMac/Feed/FeedModel.swift: [mac-files-use-appkit] nothing here matches `import AppKit`. Platform-neutral Swift belongs in Shared/."
        ),
        "{}",
        outcome.stdout
    );
    assert_eq!(
        outcome.findings_of("mac-files-use-appkit").len(),
        1,
        "{}",
        outcome.stdout
    );
}

#[test]
fn a_required_pattern_can_apply_to_each_item() {
    let fixture = Fixture::new();
    fixture
        .rule(
            "tests-must-assert",
            r##"
message = "A test must assert."
[required]
within = "function_item"
marker = '#\[test\]'
regex = '\bassert(_eq|_ne)?!'
lang = "rust"
[[example]]
lang = "rust"
bad = "#[test]\nfn t() { let x = 1; }"
good = ["#[test]\nfn t() -> Result<(), ()> { assert_eq!(1, 1); Ok(()) }", "fn helper() {}"]
"##,
        )
        .rule(
            "ts-tests-expect",
            r#"
message = "A test must expect something."
[required]
within = "it($$$)"
syntax = "expect($$$)"
lang = "ts"
[[example]]
lang = "ts"
bad = "it('loads', () => { load(); });"
good = "it('loads', () => { expect(load()).toBe(1); });"
"#,
        )
        .write(
            "src/lib.rs",
            "fn parse() -> u8 { 1 }\n\n#[test]\nfn parses_without_asserting() {\n    let _ = parse();\n}\n\n#[test]\nfn parses_one() {\n    assert_eq!(parse(), 1);\n}\n",
        )
        .write(
            "web/load.test.ts",
            "it('loads', () => {\n  load();\n});\nit('counts', () => {\n  expect(count()).toBe(2);\n});\n",
        );
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 1, "{}", outcome.stderr);
    assert!(
        outcome.stdout.contains(
            "src/lib.rs:4: [tests-must-assert] nothing in this `function_item` matches `\\bassert(_eq|_ne)?!`. A test must assert."
        ),
        "{}",
        outcome.stdout
    );
    assert!(
        outcome
            .stdout
            .contains("web/load.test.ts:1: [ts-tests-expect] nothing in this `it($$$)` matches `expect($$$)`."),
        "{}",
        outcome.stdout
    );
    assert_eq!(
        outcome.findings_of("tests-must-assert").len() + outcome.findings_of("ts-tests-expect").len(),
        2,
        "{}",
        outcome.stdout
    );
}

#[test]
fn rust_syntax_patterns_bind_inside_macro_arguments() {
    let fixture = Fixture::new();
    fixture
        .rule(
            "no-self-comparison",
            r#"
message = "Compare against an expected value, not the same expression."
[pattern]
syntax = "assert_eq!($A, $A)"
lang = "rust"
[[example]]
lang = "rust"
bad = "fn t() { assert_eq!(f(1), f(1)); }"
good = "fn t() { assert_eq!(f(1), 2); }"
"#,
        )
        .write(
            "src/lib.rs",
            "#[test]\nfn compares() {\n    assert_eq!(parse(1), parse(1));\n    assert_eq!(parse(1), 2);\n    let items = vec![parse(1)];\n}\n",
        );
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 1, "{}", outcome.stderr);
    assert!(
        outcome.stdout.contains("src/lib.rs:3: [no-self-comparison]"),
        "{}",
        outcome.stdout
    );
    assert_eq!(
        outcome.stdout.matches("[no-self-comparison]").count(),
        1,
        "{}",
        outcome.stdout
    );
}

#[test]
fn a_selector_matches_a_node_that_only_parses_in_context() {
    let fixture = Fixture::new();
    fixture
        .rule(
            "no-empty-error-arm",
            concat!(
                r#"
message = "Handle the error."
[pattern]
"#,
                // kotana-allow: no-swallowed-errors this rule fixture quotes a swallowed error as data
                r#"syntax = "match $X { Err(_) => {} }"
selector = "match_arm"
lang = "rust"
[[example]]
lang = "rust"
"#,
                // kotana-allow: no-swallowed-errors this rule fixture quotes a swallowed error as data
                r#"bad = "fn f(r: Result<u8, ()>) { match r { Ok(v) => drop(v), Err(_) => {} } }"
good = "fn f(r: Result<u8, ()>) { match r { Ok(v) => drop(v), Err(e) => panic!(\"{e:?}\") } }"
"#,
            ),
        )
        .write(
            "src/lib.rs",
            // kotana-allow: no-swallowed-errors this rule fixture quotes a swallowed error as data
            "fn f(r: Result<u8, ()>) {\n    match r {\n        Ok(v) => drop(v),\n        Err(_) => {}\n    }\n    match r {\n        Ok(v) => drop(v),\n        Err(e) => drop(e),\n    }\n}\n",
        );
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 1, "{}{}", outcome.stdout, outcome.stderr);
    assert!(
        outcome.stdout.contains("src/lib.rs:4: [no-empty-error-arm]"),
        "{}",
        outcome.stdout
    );
    assert_eq!(
        outcome.stdout.matches("[no-empty-error-arm]").count(),
        1,
        "{}",
        outcome.stdout
    );
}

#[test]
fn a_required_marker_reads_only_the_item_head() {
    let fixture = Fixture::new();
    fixture
        .rule(
            "tests-assert",
            r##"
message = "A test must assert."
[required]
within = "function_item"
marker = '#\[test\]'
regex = '\bassert(_eq|_ne)?!'
lang = "rust"
[[example]]
lang = "rust"
bad = "#[test]\nfn t() { let x = 1; }"
good = "fn is_test(line: &str) -> bool { line.trim() == \"#[test]\" }"
"##,
        )
        .rule(
            "swift-tests-expect",
            r##"
message = "A test must expect something."
[required]
within = "function_declaration"
marker = '@Test'
regex = '#expect'
lang = "swift"
[[example]]
lang = "swift"
bad = "@Test func loads() { load() }"
good = "func names() -> [String] { [\"@Test\"] }"
"##,
        )
        .write(
            "src/lib.rs",
            "pub fn is_test_attribute(line: &str) -> bool {\n    line.trim() == \"#[test]\"\n}\n\n#[test]\nfn silent() {\n    let _ = 1;\n}\n",
        )
        .write(
            "Tests/LoadTests.swift",
            "func attributeNames() -> [String] { [\"@Test\"] }\n\n@Test func loads() {\n  load()\n}\n",
        );
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 1, "{}{}", outcome.stdout, outcome.stderr);
    assert!(
        outcome.stdout.contains("src/lib.rs:6: [tests-assert]"),
        "{}",
        outcome.stdout
    );
    assert!(
        outcome.stdout.contains("Tests/LoadTests.swift:3: [swift-tests-expect]"),
        "{}",
        outcome.stdout
    );
    assert_eq!(
        outcome.findings_of("tests-assert").len() + outcome.findings_of("swift-tests-expect").len(),
        2,
        "{}",
        outcome.stdout
    );
}

#[test]
fn the_skipped_tests_rule_passes_the_swiftui_disabled_modifier() {
    let fixture = Fixture::new();
    fixture
        .write(
            "App/SaveButton.swift",
            "import SwiftUI\n\nstruct SaveButton: View {\n  let isSaving: Bool\n\n  var body: some View {\n    Button(\"Save\") {}\n      .disabled(isSaving)\n  }\n}\n",
        )
        .write(
            "Tests/LoadTests.swift",
            // kotana-allow: no-skipped-tests this fixture is the disabled test the preset must catch
            "@Test(\"loads\", .tags(.slow),\n      .disabled(\"flaky\"))\nfunc loads() {}\n",
        );
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 1, "{}{}", outcome.stdout, outcome.stderr);
    assert!(
        outcome.stdout.contains("Tests/LoadTests.swift:1: [no-skipped-tests]"),
        "{}",
        outcome.stdout
    );
    assert_eq!(
        outcome.stdout.matches("[no-skipped-tests]").count(),
        1,
        "{}",
        outcome.stdout
    );
}

#[test]
fn a_regex_pattern_may_read_only_comments_and_prose() {
    let fixture = Fixture::new();
    fixture
        .rule(
            "prose",
            r#"
message = "In prose, say end-to-end test, not the tool's name."
include = ["**/*.ts", "**/*.md"]
[pattern]
regex = '\bplaywright\b'
in_comments = "only"
[[example]]
lang = "ts"
bad = "// start playwright first\nconst a = 1;"
good = "import { chromium } from 'playwright-core';"
[[example]]
path = "notes.md"
bad = "Run playwright before merging."
"#,
        )
        .write(
            "src/run.ts",
            "import { chromium } from 'playwright-core';\n/**\n * Opens the playwright browser.\n */\nexport const run = () => chromium.launch({ name: 'playwright' }); // playwright\n",
        )
        .write("README.md", "# Tests\n\nThe end-to-end tests use playwright.\n");
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 1, "{}", outcome.stderr);
    assert_eq!(
        outcome.findings_of("prose"),
        [
            "README.md:3: [prose] In prose, say end-to-end test, not the tool's name.",
            "src/run.ts:3: [prose] In prose, say end-to-end test, not the tool's name.",
            "src/run.ts:5: [prose] In prose, say end-to-end test, not the tool's name.",
        ],
        "{}",
        outcome.stdout
    );
    fixture.rule(
        "prose",
        "message = \"m\"\n[pattern]\nsyntax = \"playwright\"\nlang = \"ts\"\nin_comments = \"only\"\n[[example]]\nlang = \"ts\"\nbad = \"playwright\"\n",
    );
    let syntax = fixture.kotana(&["check"]);
    assert!(
        syntax
            .stderr
            .contains("`in_comments = \"only\"` reads comment text, so it needs a `regex`"),
        "{}",
        syntax.stderr
    );
    fixture.rule(
        "prose",
        "message = \"m\"\n[pattern]\nregex = \"x\"\nin_comments = \"sometimes\"\n[[example]]\nlang = \"ts\"\nbad = \"// x\"\n",
    );
    let unknown = fixture.kotana(&["check"]);
    assert!(
        unknown
            .stderr
            .contains("`in_comments` is true, false or \"only\", not \"sometimes\""),
        "{}",
        unknown.stderr
    );
}

#[test]
fn the_swift_6_rule_reads_build_settings_and_allows_a_migrating_xcconfig() {
    let fixture = Fixture::new();
    fixture
        .write(
            "App.xcodeproj/project.pbxproj",
            "\t\t\t\tSWIFT_VERSION = 6.0;\n\t\t\t\tSWIFT_VERSION = 5.0;\n",
        )
        .write(
            "Config/Legacy.xcconfig",
            "// kotana-allow: swift-6-language-mode the legacy target still has Sendable errors to fix\nSWIFT_VERSION = 5\n",
        )
        .write("Package.swift", "// swift-tools-version:5.9\nimport PackageDescription\n");
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 1, "{}{}", outcome.stdout, outcome.stderr);
    let found: Vec<&str> = outcome
        .findings_of("swift-6-language-mode")
        .into_iter()
        .map(|line| line.split(" [").next().unwrap_or(line))
        .collect();
    assert_eq!(
        found,
        ["App.xcodeproj/project.pbxproj:2:", "Package.swift:1:"],
        "{}",
        outcome.stdout
    );
    assert!(outcome.stderr.contains("1 allowed inline"), "{}", outcome.stderr);
}

#[test]
fn a_required_match_inside_a_strings_text_does_not_count() {
    let fixture = Fixture::new();
    fixture
        .rule(
            "strict-mode",
            "message = \"Run in strict mode.\"\ninclude = [\"**/*.js\"]\n[required]\nregex = '^\"use strict\";'\n[[example]]\nlang = \"js\"\nbad = \"const a = 1;\"\ngood = \"\\\"use strict\\\";\\nconst a = 1;\"\n",
        )
        .write(
            "src/lib.rs",
            "fn run(_source: &str) {}\n\n#[test]\nfn lints_a_fixture() {\n    let source = \"assert_eq!(1, 2)\";\n    run(source);\n}\n\n#[test]\nfn lints_a_raw_fixture() {\n    run(r#\"assert!(true)\"#);\n}\n\n#[test]\nfn checks_the_fixture() {\n    run(\"x\");\n    assert_eq!(1, 1);\n}\n",
        )
        .write(
            "Tests/AppTests/LintTests.swift",
            "import Testing\n\n@Test func lintsAFixture() {\n  run(\"#expect(1 == 2)\")\n}\n\n@Test func lintsAMultiLineFixture() {\n  run(\"\"\"\n  #expect(1 == 2)\n  \"\"\")\n}\n",
        )
        .write(
            "web/lint.test.ts",
            "import { it } from 'vitest';\n\nit('lints a fixture', () => {\n  run(`expect(1).toBe(2)`);\n});\n",
        )
        .write("web/strict.js", "\"use strict\";\nconst a = 1;\n")
        .write("web/loose.js", "const note = '\"use strict\";';\n");
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 1, "{}{}", outcome.stdout, outcome.stderr);
    let located = |rule: &str| -> Vec<String> {
        outcome
            .findings_of(rule)
            .iter()
            .map(|line| line.split(" [").next().unwrap_or(line).to_string())
            .collect()
    };
    assert_eq!(
        located("rust-tests-assert"),
        ["src/lib.rs:4:", "src/lib.rs:10:"],
        "{}",
        outcome.stdout
    );
    assert_eq!(
        located("swift-tests-assert"),
        ["Tests/AppTests/LintTests.swift:3:", "Tests/AppTests/LintTests.swift:7:"],
        "{}",
        outcome.stdout
    );
    assert_eq!(
        located("ts-tests-assert"),
        ["web/lint.test.ts:3:"],
        "{}",
        outcome.stdout
    );
    assert_eq!(located("strict-mode"), ["web/loose.js:"], "{}", outcome.stdout);
}

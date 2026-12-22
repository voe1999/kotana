mod fixture;

use fixture::*;

#[test]
fn a_vague_type_name_fails_the_check_with_the_rule_message() {
    let fixture = Fixture::new();
    fixture
        .rule("vague", VAGUE_NAMES)
        .write("src/lib.rs", "pub struct PeerManager;\npub struct PeerStore;\n");
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 1, "{}", outcome.stderr);
    assert!(
        outcome
            .stdout
            .contains("src/lib.rs:1: [vague] `PeerManager` uses \"manager\". Name the mechanism."),
        "{}",
        outcome.stdout
    );
    assert!(!outcome.stdout.contains("PeerStore"));
}

#[test]
fn a_vague_file_or_directory_name_is_reported_once_per_path() {
    let fixture = Fixture::new();
    fixture
        .rule("vague", VAGUE_NAMES)
        .write("src/utils/mod.rs", "pub struct Clock;\n");
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 1);
    assert_eq!(
        outcome
            .findings_of("vague")
            .iter()
            .filter(|line| line.contains("path name `utils`"))
            .count(),
        1,
        "{}",
        outcome.stdout
    );
}

#[test]
fn an_enum_case_is_checked_under_the_case_role_not_the_type_role() {
    let fixture = Fixture::new();
    fixture
        .rule("vague", VAGUE_NAMES)
        .rule(
            "case-words",
            "message = \"Name the case.\"\n[names]\ndeny = [\"utils\"]\nroles = [\"case\"]\n[[example]]\nlang = \"rust\"\nbad = \"enum Kind { Utils }\"\ngood = \"struct Utils;\"\n",
        )
        .write("src/lib.rs", "pub enum Source { Manager, Utils }\n")
        .write("Sources/App/Style.swift", "enum Style {\n  case manager\n  case utils(count: Int)\n}\n")
        .write("web/style.ts", "export enum Style { Manager, Utils = 2 }\n");
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 1, "{}{}", outcome.stdout, outcome.stderr);
    assert!(!outcome.stdout.contains("[vague]"), "{}", outcome.stdout);
    for place in ["src/lib.rs:1:", "Sources/App/Style.swift:3:", "web/style.ts:1:"] {
        assert!(
            outcome.stdout.contains(&format!("{place} [case-words]")),
            "{place}\n{}",
            outcome.stdout
        );
    }
    assert_eq!(outcome.stdout.matches("[case-words]").count(), 3, "{}", outcome.stdout);
}

#[test]
fn a_swift_type_named_like_its_target_is_reported() {
    let fixture = Fixture::new();
    fixture
        .rule(
            "shadows",
            "message = \"Rename the module.\"\n[names]\nmodule_name = \"forbidden\"\nroles = [\"type\"]\n[[example]]\nlang = \"swift\"\npath = \"Sources/Tag/Tag.swift\"\nbad = \"struct Tag {}\"\ngood = \"struct TagParser {}\"\n",
        )
        .write("Packages/Code/Sources/QRCode/QRCode.swift", "struct QRCode {}\nstruct Matrix {}\n")
        .write("Packages/Code/Sources/Tags/Tag.swift", "struct Tag {}\n")
        .write("Packages/Code/Tests/QRCodeTests/QRCode.swift", "struct QRCodeTests {}\n")
        .write("src/regex.rs", "pub struct Regex;\n");
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 1, "{}{}", outcome.stdout, outcome.stderr);
    assert!(
        outcome
            .stdout
            .contains("Packages/Code/Sources/QRCode/QRCode.swift:1: [shadows] `QRCode` has the name of its module. Rename the module."),
        "{}",
        outcome.stdout
    );
    assert_eq!(outcome.stdout.matches("[shadows]").count(), 1, "{}", outcome.stdout);
    fixture.rule(
        "empty",
        "message = \"m\"\n[names]\nroles = [\"type\"]\n[[example]]\nlang = \"swift\"\nbad = \"struct A {}\"\n",
    );
    let broken = fixture.kotana(&["check"]);
    assert!(
        broken
            .stderr
            .contains("[names] needs `deny` words, a `words` vocabulary, or `module_name = \"forbidden\"`"),
        "{}",
        broken.stderr
    );
}

#[test]
fn an_inline_allow_needs_a_reason() {
    let fixture = Fixture::new();
    fixture
        .rule("vague", VAGUE_NAMES)
        .write("src/lib.rs", "// kotana-allow: vague the platform requires this name\npub struct PeerManager;\n// kotana-allow: vague\npub struct DriveManager;\n");
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 1);
    let vague = outcome.findings_of("vague").join("\n");
    assert!(!vague.contains("PeerManager"), "{}", outcome.stdout);
    assert!(
        vague.contains("`DriveManager`") && vague.contains("needs a reason"),
        "{}",
        outcome.stdout
    );
    assert!(outcome.stderr.contains("1 allowed inline"), "{}", outcome.stderr);
}

#[test]
fn there_is_no_baseline_to_hide_findings_in() {
    let fixture = Fixture::new();
    fixture
        .rule("vague", VAGUE_NAMES)
        .write("src/lib.rs", "pub struct PeerManager;\n");
    let flag = fixture.kotana(&["check", "--write-baseline"]);
    assert_eq!(flag.code, 2, "{}", flag.stderr);
    fixture.write(".kotana/baseline.json", "[]\n");
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 2, "{}{}", outcome.stdout, outcome.stderr);
    assert!(
        outcome.stderr.contains("kotana has no baseline: every finding fails"),
        "{}",
        outcome.stderr
    );
}

#[test]
fn a_rule_whose_bad_example_passes_is_a_broken_rule() {
    let fixture = Fixture::new();
    fixture
        .rule("weak", "message = \"m\"\n[names]\ndeny = [\"manager\"]\n[[example]]\nlang = \"rust\"\nbad = \"struct SessionStore;\"\n")
        .write("src/lib.rs", "pub struct Clock;\n");
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 2);
    assert!(
        outcome.stderr.contains("bad example 1 is not caught"),
        "{}",
        outcome.stderr
    );
}

#[test]
fn a_rule_without_a_bad_example_does_not_load() {
    let fixture = Fixture::new();
    fixture
        .rule("unproven", "message = \"m\"\n[names]\ndeny = [\"manager\"]\n")
        .write("src/lib.rs", "pub struct Clock;\n");
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 2);
    assert!(outcome.stderr.contains("add an [[example]]"), "{}", outcome.stderr);
}

#[test]
fn a_rule_that_matches_no_files_is_a_broken_rule() {
    let fixture = Fixture::new();
    fixture
        .rule("vague", &format!("include = [\"Sources/**\"]\n{VAGUE_NAMES}"))
        .write("src/lib.rs", "pub struct Clock;\n");
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 2);
    assert!(outcome.stderr.contains("matched no files"), "{}", outcome.stderr);
}

#[test]
fn comments_are_banned_except_tagged_ones_in_every_language() {
    let fixture = Fixture::new();
    fixture
        .rule(
            "comments",
            "message = \"No comments.\"\n[comments]\nallow = ['^//\\s*SAFETY:']\n[[example]]\nlang = \"swift\"\nbad = \"// note\\nlet x = 1\"\ngood = \"// SAFETY: reason\\nlet x = 1\"\n",
        )
        .write("a.rs", "// SAFETY: checked above\nfn a() {}\n/// docs\nfn b() {}\n")
        .write("b.swift", "/* block */\nlet y = 2\n")
        .write("c.ts", "const url = \"https://example.com\";\n");
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 1);
    let found = outcome.findings_of("comments").join("\n");
    assert!(found.contains("a.rs:3:"), "{}", outcome.stdout);
    assert!(found.contains("b.swift:1:"), "{}", outcome.stdout);
    assert!(
        !found.contains("a.rs:1:") && !found.contains("c.ts"),
        "{}",
        outcome.stdout
    );
}

#[test]
fn a_file_allowlist_flags_new_markdown_files() {
    let fixture = Fixture::new();
    fixture
        .rule("markdown", "message = \"No new Markdown.\"\ninclude = [\"**/*.md\"]\n[files]\nallow = [\"README.md\"]\n[[example]]\nbad = \"docs/x.md\"\ngood = \"README.md\"\n")
        .write("README.md", "# x\n")
        .write("docs/notes.md", "# y\n");
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 1);
    assert!(
        outcome.stdout.contains("docs/notes.md: [markdown] No new Markdown."),
        "{}",
        outcome.stdout
    );
    assert!(!outcome.stdout.contains("README.md:"), "{}", outcome.stdout);
}

#[test]
fn a_run_of_line_comments_is_one_comment() {
    let fixture = Fixture::new();
    fixture
        .rule(
            "comments",
            r#"
message = "No comments except SAFETY notes."
[comments]
allow = ['^//\s*SAFETY:']
[[example]]
lang = "rust"
bad = ["// explain\nfn f() {}"]
good = ["// SAFETY: note\n// that continues\nfn f() {}"]
"#,
        )
        .write(
            "src/lib.rs",
            "// SAFETY: the pointer comes from Box::into_raw above\n// and is not used after this call.\npub struct Token;\n\nfn a() {}\n// narrates\n// the next line\nfn b() {} // trailing\n// not joined to the trailing comment\n",
        );
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 1, "{}", outcome.stderr);
    assert_eq!(
        outcome.findings_of("comments"),
        [
            "src/lib.rs:6: [comments] No comments except SAFETY notes.",
            "src/lib.rs:8: [comments] No comments except SAFETY notes.",
            "src/lib.rs:9: [comments] No comments except SAFETY notes.",
        ],
        "{}",
        outcome.stdout
    );
}

#[test]
fn an_allowed_name_that_no_longer_exists_is_reported() {
    let fixture = Fixture::new();
    fixture
        .rule(
            "deviation-tests",
            r#"
message = "A deviation test needs a row in DEVIATIONS.md and an entry in `allow`."
[names]
deny = ["differs from upstream"]
allow = ["a_differs_from_upstream", "b_differs_from_upstream"]
roles = ["function"]
[[example]]
lang = "rust"
bad = "fn parses_differs_from_upstream() {}"
good = "fn parses_like_upstream() {}"
"#,
        )
        .write(
            "src/lib.rs",
            "#[test]\nfn a_differs_from_upstream() {}\n#[test]\nfn c_differs_from_upstream() {}\n",
        );
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 1, "{}", outcome.stderr);
    assert!(
        outcome
            .stdout
            .contains("src/lib.rs:4: [deviation-tests] `c_differs_from_upstream` uses \"differs from upstream\"."),
        "{}",
        outcome.stdout
    );
    assert!(
        outcome.stdout.contains(
            ".kotana/rules/deviation-tests.toml: [deviation-tests] `allow` lists `b_differs_from_upstream`, but nothing declares that name any more"
        ),
        "{}",
        outcome.stdout
    );
    assert_eq!(
        outcome.stdout.matches("[deviation-tests]").count(),
        2,
        "{}",
        outcome.stdout
    );
}

#[test]
fn a_vocabulary_names_the_words_outside_it() {
    let fixture = Fixture::new();
    fixture
        .rule(
            "glossary",
            r#"
message = "Build type names from the glossary; add a word to docs/domain.md first."
[names]
words = ["Order", "line", "Invoice", "Customer"]
roles = ["type"]
[[example]]
lang = "ts"
bad = ["type OrderCache = {};", "interface InvoiceStoreManager {}"]
good = ["type OrderLine = {};", "function cacheCustomer() {}"]
"#,
        )
        .write(
            "src/order.ts",
            "export type OrderLine = { invoice: string };\nexport class InvoiceStoreStore {}\nexport function loadAll() {}\n",
        );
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
            "src/order.ts:2: [glossary] `InvoiceStoreStore` uses \"store\", not in `words`. Build type names from the glossary; add a word to docs/domain.md first."
        ],
        "{}",
        outcome.stdout
    );
    fixture.rule(
        "phrases",
        "message = \"m\"\n[names]\nwords = [\"OrderLine\"]\n[[example]]\nlang = \"ts\"\nbad = \"type A = {};\"\n",
    );
    let broken = fixture.kotana(&["check"]);
    assert!(
        broken
            .stderr
            .contains("`words` lists single words; `OrderLine` is not one word"),
        "{}",
        broken.stderr
    );
}

#[test]
fn an_allow_above_an_items_attributes_and_comments_applies_to_it() {
    let fixture = Fixture::new();
    fixture
        .rule(
            "size-limits",
            "message = \"Split the type.\"\ninclude = [\"src/**\"]\n[signals]\ntype_members = 1\n[[example]]\nlang = \"rust\"\nbad = \"pub struct W;\\nimpl W { pub fn a(&self) {} pub fn b(&self) {} }\"\n",
        )
        .rule(
            "big",
            "message = \"No Big classes.\"\ninclude = [\"web/**\"]\n[pattern]\nregex = '\\bclass Big'\n[[example]]\nlang = \"ts\"\nbad = \"class Big {}\"\n",
        )
        .write(
            "src/lib.rs",
            "// kotana-allow: size-limits mirrors an upstream class\n#[derive(Clone)]\n#[cfg_attr(\n    test,\n    derive(Debug)\n)]\n/// A wide type.\npub struct Wide;\nimpl Wide {\n    pub fn a(&self) {}\n    pub fn b(&self) {}\n}\n",
        )
        .write(
            "web/allowed.ts",
            "// kotana-allow: big mirrors the schema\n@Component({\n  selector: 'big',\n})\n/** The big one. */\nexport class BigOne {}\n",
        )
        .write(
            "web/blank.ts",
            "// kotana-allow: big mirrors the schema\n\nexport class BigTwo {}\n",
        )
        .write(
            "web/code.ts",
            "// kotana-allow: big mirrors the schema\nregister(\n  'big',\n);\nexport class BigThree {}\n",
        )
        .write(
            "web/block.ts",
            "// kotana-allow: big mirrors the schema\nfunction setup() {\n}\nexport class BigFour {}\n",
        )
        .write(
            "web/smiley.ts",
            "// kotana-allow: big mirrors the schema\nconst size = 1;\n// the old name stays :)\nexport class BigFive {}\n",
        );
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 1, "{}", outcome.stderr);
    assert_eq!(
        outcome.findings_of("big"),
        [
            "web/blank.ts:3: [big] No Big classes.",
            "web/block.ts:4: [big] No Big classes.",
            "web/code.ts:5: [big] No Big classes.",
            "web/smiley.ts:4: [big] No Big classes.",
        ],
        "{}",
        outcome.stdout
    );
    assert!(outcome.stderr.contains("2 allowed inline"), "{}", outcome.stderr);
}

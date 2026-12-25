mod fixture;

use fixture::*;

#[test]
fn the_built_in_rules_apply_without_any_rule_files() {
    let fixture = Fixture::new();
    fixture
        .write(
            "src/lib.rs",
            "pub struct PeerManager;\n\nfn add(a: u8) -> u8 {\n    // add one\n    a + 1\n}\n",
        )
        .write("src/store.rs", "/// Keeps the peers.\npub struct PeerStore;\n");
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 1, "{}{}", outcome.stdout, outcome.stderr);
    assert_eq!(
        outcome
            .stdout
            .lines()
            .filter(|line| line.contains(": ["))
            .map(|line| line.split("] ").next().unwrap_or(line))
            .collect::<Vec<_>>(),
        ["src/lib.rs:1: [no-vague-names", "src/lib.rs:4: [no-comments"],
        "{}",
        outcome.stdout
    );
    let rules = fixture.kotana(&["rules"]);
    assert!(
        rules.stdout.contains("no-comments [comments]") && rules.stdout.contains("built in: no-comments"),
        "{}",
        rules.stdout
    );
    let shown = fixture.kotana(&["rules", "no-comments"]);
    assert_eq!(shown.code, 0, "{}", shown.stderr);
    assert!(shown.stdout.starts_with("message = \"No comments"), "{}", shown.stdout);
}

#[test]
fn a_rule_file_cannot_replace_a_built_in_rule() {
    let fixture = Fixture::new();
    fixture
        .rule(
            "no-comments",
            "message = \"Comments are fine.\"\ninclude = [\"nothing/**\"]\n[comments]\nallow = ['.*']\n[[example]]\nlang = \"rust\"\nbad = \"fn f() {}\"\n",
        )
        .write("src/lib.rs", "// narrates\nfn f() {}\n");
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 2, "{}{}", outcome.stdout, outcome.stderr);
    assert!(
        outcome
            .stderr
            .contains(".kotana/rules/no-comments.toml has the name of a rule built into kotana, which always applies"),
        "{}",
        outcome.stderr
    );
}

#[test]
fn allows_lists_every_allow_with_its_reason() {
    let fixture = Fixture::new();
    fixture
        .write(
            "src/lib.rs",
            "// kotana-allow: no-vague-names the protocol names it this way\npub struct PeerManager;\n",
        )
        .write(
            "Sources/App/Bridge.swift",
            "/* kotana-allow: no-blocking-waits a C callback must return synchronously */\nlet x = 1\n",
        );
    let outcome = fixture.kotana(&["allows"]);
    assert_eq!(outcome.code, 0, "{}", outcome.stderr);
    assert_eq!(
        outcome.stdout.lines().collect::<Vec<_>>(),
        [
            "Sources/App/Bridge.swift:1: [no-blocking-waits] a C callback must return synchronously",
            "src/lib.rs:1: [no-vague-names] the protocol names it this way",
        ],
        "{}",
        outcome.stdout
    );
    assert!(
        outcome.stderr.contains("2 allow(s), 0 path pattern(s) not checked"),
        "{}",
        outcome.stderr
    );
    assert_eq!(
        fixture.kotana(&["check"]).code,
        0,
        "{}",
        fixture.kotana(&["check"]).stdout
    );
}

#[test]
fn a_path_marked_vendored_or_generated_in_gitattributes_is_not_checked_and_is_listed() {
    let fixture = Fixture::new();
    fixture
        .write(
            ".gitattributes",
            "# old/** linguist-vendored\n/Vendor/** linguist-vendored\nbundle.js linguist-generated=true\nweb/** -linguist-generated\ngen/*.rs linguist-generated\n",
        )
        .write(
            "Vendor/lib/peer.rs",
            "// narrates\n// kotana-allow: no-vague-names upstream names it\npub struct PeerManager;\n",
        )
        .write("web/build/bundle.js", "// narrates\nvar a = 1;\n")
        .write("gen/table.rs", "// narrates\nfn table() {}\n")
        .write("gen/nested/table.rs", "// narrates\nfn nested() {}\n")
        .write("web/app.js", "// narrates\nconst b = 1;\n")
        .write("src/Vendor/peer.rs", "// narrates\npub struct PeerStore;\n");
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(
        outcome
            .stdout
            .lines()
            .filter(|line| line.contains(": ["))
            .map(|line| line.split(" [").next().unwrap_or(line))
            .collect::<Vec<_>>(),
        ["gen/nested/table.rs:1:", "src/Vendor/peer.rs:1:", "web/app.js:1:"],
        "{}",
        outcome.stdout
    );
    let allows = fixture.kotana(&["allows"]);
    assert_eq!(
        allows.stdout.lines().collect::<Vec<_>>(),
        [
            ".gitattributes:2: [linguist-vendored] not checked: /Vendor/**",
            ".gitattributes:3: [linguist-generated] not checked: bundle.js",
            ".gitattributes:5: [linguist-generated] not checked: gen/*.rs",
        ],
        "{}",
        allows.stdout
    );
    assert!(
        allows.stderr.contains("0 allow(s), 3 path pattern(s) not checked"),
        "{}",
        allows.stderr
    );
}

#[test]
fn an_allow_on_line_one_covers_a_finding_about_the_files_path() {
    let fixture = Fixture::new();
    fixture
        .rule(
            "registry",
            "message = \"Keep the registry setting.\"\ninclude = [\"**/*.npmrc\"]\n[required]\nregex = 'registry='\n[[example]]\npath = \"a.npmrc\"\nbad = \"save-exact=true\"\ngood = \"registry=x\"\n",
        )
        .write(
            "tests/misc_parsing.rs",
            "// kotana-allow: no-vague-names mirrors the upstream test file's name\n#[test]\nfn parses_lists() {\n    assert!(true);\n}\n",
        )
        .write("tests/misc_lists.rs", "#[test]\nfn parses_lists() {\n    assert!(true);\n}\n")
        .write("web/.npmrc", "# kotana-allow: registry this package installs from the default registry\nsave-exact=true\n")
        .write("app/.npmrc", "save-exact=true\n");
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 1, "{}{}", outcome.stdout, outcome.stderr);
    let paths = |rule: &str| -> Vec<String> {
        outcome
            .findings_of(rule)
            .iter()
            .map(|line| line.split(':').next().unwrap_or(line).to_string())
            .collect()
    };
    assert_eq!(paths("no-vague-names"), ["tests/misc_lists.rs"], "{}", outcome.stdout);
    assert_eq!(paths("registry"), ["app/.npmrc"], "{}", outcome.stdout);
    assert!(outcome.stderr.contains("2 allowed inline"), "{}", outcome.stderr);
}

#[test]
fn an_allow_is_read_only_from_a_comment_in_code() {
    let fixture = Fixture::new();
    fixture
        .write(
            "src/lib.rs",
            "pub const NOTE: &str = \"// kotana-allow: no-vague-names inside a string literal\";\npub fn format_helper() {}\npub struct CacheManager; pub const SAME: &str = \"kotana-allow: no-vague-names on the same line\";\n",
        )
        .write(
            "web/notes.ts",
            "export const note = `\n// kotana-allow: no-vague-names inside a template string\n`;\nexport class NoteManager {}\n",
        )
        .write(
            "src/kept.rs",
            "pub fn read() {} // kotana-allow: no-vague-names the next line mirrors a platform name\npub struct PlatformManager;\n",
        );
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 1, "{}{}", outcome.stdout, outcome.stderr);
    assert_eq!(
        outcome
            .findings_of("no-vague-names")
            .iter()
            .map(|line| line.split(" [").next().unwrap_or(line))
            .collect::<Vec<_>>(),
        ["src/lib.rs:2:", "src/lib.rs:3:", "web/notes.ts:4:"],
        "{}",
        outcome.stdout
    );
    let allows = fixture.kotana(&["allows"]);
    assert_eq!(
        allows.stdout.lines().collect::<Vec<_>>(),
        ["src/kept.rs:1: [no-vague-names] the next line mirrors a platform name"],
        "{}",
        allows.stdout
    );
}

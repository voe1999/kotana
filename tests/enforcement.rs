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
        .write("web/app.js", "// narrates\nvar b = 1;\n")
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

mod fixture;

use fixture::*;

const RENDER: &str = r#"
message = "Rendering prints nothing."
[pattern]
regex = '\bprint\('
lang = "swift"
within = "function_declaration"
marker = '^[^{]*\bfunc\s+render\b'
[[example]]
lang = "swift"
bad = "func render() { print(1) }"
good = "func load() { print(1) }"
"#;

const MEMBERS: &str = r#"
message = "A model exposes no var."
[pattern]
regex = '(?m)^[ \t]*(?:var|func)\b'
lang = "swift"
within = "class_declaration"
marker = '@Model\b'
outside = ["function_declaration", "class_declaration"]
[[example]]
lang = "swift"
bad = "@Model final class Note {\n  var title = \"\"\n}"
good = "@Model final class Note {\n  let title: String\n  private func rename() {\n    var next = title\n  }\n}"
"#;

const CLOCK: &str = r#"
message = "A reducer reads no clock."
[pattern]
syntax = "Date.now"
lang = "swift"
within = ["function_declaration", "init_declaration"]
marker = '\breduce\b'
[[example]]
lang = "swift"
bad = "func reduce() { let t = Date.now }"
good = "func stamp() { let t = Date.now }"
"#;

#[test]
fn a_pattern_within_an_item_matches_only_inside_marked_items_and_stops_at_outside_kinds() {
    let fixture = Fixture::new();
    fixture
        .rule("render", RENDER)
        .rule("members", MEMBERS)
        .rule("clock", CLOCK)
        .write(
            "Sources/App/View.swift",
            "func render() {\n  rows.forEach { print($0) }\n}\nfunc load() {\n  print(2)\n}\n",
        )
        .write(
            "Sources/App/Note.swift",
            "@Model final class Note {\n  let id: Int\n  var title = \"\"\n  private func rename() {\n    var next = title\n  }\n  struct Draft {\n    var body = \"\"\n  }\nfunc unindented() {}\n}\nfinal class Plain {\n  var count = 0\n}\n",
        )
        .write(
            "Sources/App/Reduce.swift",
            "func reduce() {\n  let t = Date.now\n}\nfunc stamp() {\n  let t = Date.now\n  let u = reduce(Date.now)\n}\n",
        );
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 1, "{}{}", outcome.stdout, outcome.stderr);
    assert_eq!(
        outcome.findings_of("render"),
        ["Sources/App/View.swift:2: [render] Rendering prints nothing."],
        "{}",
        outcome.stdout
    );
    assert_eq!(
        outcome.findings_of("members"),
        [
            "Sources/App/Note.swift:3: [members] A model exposes no var.",
            "Sources/App/Note.swift:10: [members] A model exposes no var.",
        ],
        "{}",
        outcome.stdout
    );
    assert_eq!(
        outcome.findings_of("clock"),
        ["Sources/App/Reduce.swift:2: [clock] A reducer reads no clock."],
        "{}",
        outcome.stdout
    );
}

#[test]
fn a_required_pattern_checks_every_kind_listed_in_within() {
    let fixture = Fixture::new();
    fixture
        .rule(
            "documented",
            r#"
message = "Say who calls it."
[required]
regex = 'caller'
lang = "swift"
within = ["function_declaration", "init_declaration"]
[[example]]
lang = "swift"
bad = "init() {}"
good = "func run() { caller() }"
"#,
        )
        .write(
            "Sources/App/Job.swift",
            "struct Job {\n  init() {}\n  func run() { caller() }\n  func stop() {}\n}\n",
        );
    let outcome = fixture.kotana(&["check"]);
    let lines: Vec<&str> = outcome
        .findings_of("documented")
        .into_iter()
        .map(|line| line.split(": [").next().unwrap_or(line))
        .collect();
    assert_eq!(
        lines,
        ["Sources/App/Job.swift:2", "Sources/App/Job.swift:4"],
        "{}",
        outcome.stdout
    );
    assert!(
        outcome
            .stdout
            .contains("nothing in this `function_declaration` or `init_declaration` matches `caller`"),
        "{}",
        outcome.stdout
    );
}

#[test]
fn outside_narrows_a_pattern_within_an_item_and_names_real_kinds() {
    let cases = [
        (
            MEMBERS.replace("within = \"class_declaration\"\nmarker = '@Model\\b'\n", ""),
            "`outside` narrows `within`; add `within`",
        ),
        (
            MEMBERS.replace("\"function_declaration\", \"class_declaration\"", "\"function_item\""),
            "`outside = \"function_item\"` is not a syntax node kind",
        ),
        (
            MEMBERS.replace("[pattern]", "[required]"),
            "`outside` belongs to [pattern]",
        ),
        (
            MEMBERS.replace("within = \"class_declaration\"", "within = []"),
            "`within` needs at least one kind or pattern",
        ),
        (
            MEMBERS.replace(
                "outside = [\"function_declaration\", \"class_declaration\"]",
                "outside_marker = 'x'",
            ),
            "`outside_marker` narrows `outside`; add `outside`",
        ),
    ];
    for (rule, expected) in cases {
        let fixture = Fixture::new();
        fixture
            .rule("members", &rule)
            .write("Sources/App/Note.swift", "let x = 1\n");
        let outcome = fixture.kotana(&["check"]);
        assert_eq!(outcome.code, 2, "{rule}\n{}", outcome.stderr);
        assert!(outcome.stderr.contains(expected), "{expected}\n{}", outcome.stderr);
    }
}

#[test]
fn an_outside_marker_stops_only_at_outside_items_whose_head_matches_it() {
    let fixture = Fixture::new();
    fixture
        .rule(
            "ids",
            r#"
message = "Make ids in prepare."
[pattern]
regex = '\bnanoid\('
lang = "ts"
within = "pair"
marker = '^reducers\s*:'
outside = ["method_definition"]
outside_marker = '^prepare\b'
[[example]]
lang = "ts"
bad = "const s = { reducers: { added(state) { state.id = nanoid(); } } };"
good = "const s = { reducers: { added: { reducer(state, action) { state.id = action.payload; }, prepare() { return { payload: nanoid() }; } } } };"
"#,
        )
        .write(
            "web/notes.ts",
            "const s = {\n  reducers: {\n    added: {\n      reducer(state) { state.id = nanoid(); },\n      prepare() { return { payload: nanoid() }; },\n    },\n  },\n};\n",
        );
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(
        outcome.findings_of("ids"),
        ["web/notes.ts:4: [ids] Make ids in prepare."],
        "{}{}",
        outcome.stdout,
        outcome.stderr
    );
}

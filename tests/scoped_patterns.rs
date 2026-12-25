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

#[test]
fn unless_drops_a_match_whose_lines_also_match_it() {
    let fixture = Fixture::new();
    fixture
        .rule(
            "stored",
            r#"
message = "A view keeps no stored var."
[pattern]
regex = '(?m)^[ \t]*var[ \t]+\w+(?:[^{\n]*\{\s*didSet\b)?'
unless = ':[ \t]*[A-Z]\w*View\b'
[[example]]
lang = "swift"
bad = "var count = 0"
good = "var header: HeaderView?"
"#,
        )
        .write(
            "Sources/App/Card.swift",
            "var count = 0\nvar header: HeaderView?\nvar title: String {\n  didSet { render() }\n}\nvar body: BodyView {\n  didSet { render() }\n}\n",
        );
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(
        outcome.findings_of("stored"),
        [
            "Sources/App/Card.swift:1: [stored] A view keeps no stored var.",
            "Sources/App/Card.swift:3: [stored] A view keeps no stored var.",
        ],
        "{}{}",
        outcome.stdout,
        outcome.stderr
    );
}

#[test]
fn unless_belongs_to_pattern() {
    let fixture = Fixture::new();
    fixture
        .rule(
            "documented",
            "message = \"Say who calls it.\"\n[required]\nregex = 'caller'\nunless = 'x'\nlang = \"swift\"\nwithin = \"function_declaration\"\n",
        )
        .write("Sources/App/Job.swift", "func run() {}\n");
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 2, "{}", outcome.stderr);
    assert!(
        outcome.stderr.contains("`unless` belongs to [pattern]"),
        "{}",
        outcome.stderr
    );
}

#[test]
fn unless_reads_whole_lines_without_comments_or_the_next_line() {
    let fixture = Fixture::new();
    fixture
        .rule(
            "commented",
            r#"
message = "A view keeps no stored var."
include = ["Sources/Commented/**"]
[pattern]
regex = '(?m)^[ \t]*var[ \t]+\w+'
unless = ':[ \t]*[A-Z]\w*View\b'
lang = "swift"
[[example]]
lang = "swift"
bad = "var count = 0 // : HeaderView"
good = "var header: HeaderView?"
"#,
        )
        .rule(
            "newline",
            r#"
message = "No var."
include = ["Sources/Newline/**"]
[pattern]
regex = '(?m)^var[^\n]*\n'
unless = 'HeaderView'
[[example]]
lang = "swift"
bad = "var count = 0\nlet header: HeaderView\n"
good = "var header: HeaderView\n"
"#,
        )
        .rule(
            "midline",
            r#"
message = "No count."
include = ["Sources/Midline/**"]
[pattern]
regex = '\bcount\b'
unless = '^let\b'
[[example]]
lang = "swift"
bad = "var count = 0"
good = "let count = 0"
"#,
        )
        .rule(
            "printed",
            r#"
message = "No print."
include = ["Sources/Printed/**"]
[pattern]
syntax = "print($A)"
unless = '\bdebug\b'
lang = "swift"
within = "function_declaration"
marker = '\bfunc\s+render\b'
[[example]]
lang = "swift"
bad = "func render() { print(1) }"
good = "func render() { print(debug) }"
"#,
        )
        .write(
            "Sources/Commented/Card.swift",
            "var count = 0 // : HeaderView\nvar header: HeaderView?\nvar title = \"\" /* : HeaderView */\n",
        )
        .write(
            "Sources/Newline/Card.swift",
            "var count = 0\nlet header: HeaderView\nvar header: HeaderView\n",
        )
        .write("Sources/Midline/Card.swift", "var count = 0\nlet count = 1\n")
        .write(
            "Sources/Printed/Card.swift",
            "func render() {\n  print(1)\n  print(debug)\n}\nfunc load() {\n  print(2)\n}\n",
        );
    let outcome = fixture.kotana(&["check"]);
    let found = |rule| outcome.findings_of(rule).join("\n");
    assert_eq!(
        found("commented"),
        "Sources/Commented/Card.swift:1: [commented] A view keeps no stored var.\nSources/Commented/Card.swift:3: [commented] A view keeps no stored var.",
        "{}{}",
        outcome.stdout,
        outcome.stderr
    );
    assert_eq!(found("newline"), "Sources/Newline/Card.swift:1: [newline] No var.");
    assert_eq!(found("midline"), "Sources/Midline/Card.swift:1: [midline] No count.");
    assert_eq!(found("printed"), "Sources/Printed/Card.swift:2: [printed] No print.");
}

const LAYOUT: &str = r#"
message = "Layout starts no work."
[pattern]
regex = '\bTask\b'
lang = "swift"
within = "function_declaration"
marker = '\bfunc\s+layout\b'
through_calls = ["function_declaration"]
[[example]]
lang = "swift"
bad = "func layout() { Task {} }"
good = "func layout() { size() }"
"#;

#[test]
fn through_calls_reports_a_call_into_a_function_that_reaches_the_pattern() {
    let fixture = Fixture::new();
    fixture
        .rule("layout", LAYOUT)
        .write(
            "Sources/App/Tracker.swift",
            "final class Tracker {\n  func update(_ width: Double) {\n    // schedule() later\n    plan()\n  }\n  private func plan() {\n    self.schedule()\n  }\n  private func schedule() {\n    Task {}\n  }\n  static func reset() {\n    Pool.drain()\n  }\n  func measure() {\n    // Task\n  }\n}\nenum Pool {\n  static func drain() {\n    Task {}\n  }\n}\nfinal class Outbox {\n  func send(_ text: String) {\n    Task {}\n  }\n}\nfunc settle() {\n  Task {}\n}\n",
        )
        .write(
            "Sources/App/View.swift",
            "final class ListView {\n  private let tracker = Tracker()\n  private let store: Store\n  func layout() {\n    tracker.measure()\n    tracker.update(1)\n    Tracker.reset()\n    store.send(\"x\")\n    rows.append(1)\n    CATransaction.commit()\n    super.layout()\n    settle()\n  }\n  func layout(_ again: Int) {\n    // tracker.update(3)\n    let update = 1\n    func schedule() {}\n    switch tracker.update {\n    default: break\n    }\n  }\n}\n",
        )
        .write("Sources/App/Base.swift", "final class Base {\n  func layout(_ x: Double) {\n    Task {}\n  }\n}\n");
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(
        outcome.findings_of("layout"),
        [
            "Sources/App/Base.swift:3: [layout] Layout starts no work.",
            "Sources/App/View.swift:6: [layout] Layout starts no work.",
            "Sources/App/View.swift:7: [layout] Layout starts no work.",
            "Sources/App/View.swift:12: [layout] Layout starts no work.",
        ],
        "{}{}",
        outcome.stdout,
        outcome.stderr
    );
    let scoped = fixture.kotana(&["check", "Sources/App/View.swift"]);
    assert_eq!(scoped.findings_of("layout").len(), 3, "{}", scoped.stdout);
}

#[test]
fn marker_unless_leaves_out_items_whose_head_matches_it() {
    let fixture = Fixture::new();
    fixture
        .rule(
            "stored",
            r#"
message = "A class keeps no var."
[pattern]
regex = '(?m)^[ \t]*var\b'
lang = "swift"
within = "class_declaration"
marker = '\bclass\b'
marker_unless = '@Model\b'
[[example]]
lang = "swift"
bad = "final class Box {\n  var count = 0\n}"
good = "@Model final class Note {\n  var title = \"\"\n}"
"#,
        )
        .write(
            "Sources/App/Models.swift",
            "@Model final class Note {\n  var title = \"\"\n}\nfinal class Box {\n  var count = 0\n}\n",
        );
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(
        outcome.findings_of("stored"),
        ["Sources/App/Models.swift:5: [stored] A class keeps no var."],
        "{}{}",
        outcome.stdout,
        outcome.stderr
    );
}

#[test]
fn through_calls_and_marker_unless_are_checked_where_they_are_written() {
    for (text, error) in [
        (
            "message = \"m\"\n[pattern]\nregex = 'x'\nthrough_calls = [\"function_declaration\"]\n",
            "`through_calls` needs `lang`",
        ),
        (
            "message = \"m\"\n[pattern]\nregex = 'x'\nlang = \"swift\"\nthrough_calls = [\"function_decl\"]\n",
            "`through_calls = \"function_decl\"` is not a syntax node kind",
        ),
        (
            "message = \"m\"\n[pattern]\nregex = 'x'\nlang = \"swift\"\nmarker_unless = 'y'\n",
            "`marker_unless` narrows `within`",
        ),
    ] {
        let fixture = Fixture::new();
        fixture
            .rule("broken", text)
            .write("Sources/App/Job.swift", "func run() {}\n");
        let outcome = fixture.kotana(&["check"]);
        assert_eq!(outcome.code, 2, "{}", outcome.stderr);
        assert!(outcome.stderr.contains(error), "{}", outcome.stderr);
    }
}

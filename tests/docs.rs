mod fixture;

use fixture::*;

const DOCS: &str = r#"
message = "Say in a doc comment what the name does not."
[docs]
exempt = ["kind"]
[[example]]
lang = "ts"
bad = ["export const a = 1;", "/** F. */\nfunction f(x: number) {}"]
good = ["/** A. */\nexport const a = 1;"]
"#;

const CASES: &[(&str, usize)] = &[
    (
        "/**\n * F.\n *\n * @param x - X.\n */\nexport const f = (x: number, y: string) => x;",
        1,
    ),
    ("/**\n * F.\n *\n * @param x - X.\n */\nconst f = x => x;", 0),
    ("/** F. */\nconst f = x => x;", 1),
    (
        "/**\n * L.\n *\n * @param id - The order.\n */\nexport const load = Effect.fn(\"load\")(function* (id: string, at: number) {});",
        1,
    ),
    ("/** P. */\nexport const program = Effect.gen(function* () {});", 0),
    (
        "/** Ids. */\nexport const ids: readonly string[] = orders.map((o) => o.id);",
        0,
    ),
    (
        "/** Table. */\nexport const t = table('t', { id: text('id') }, (t) => [index('i').on(t.id)]);",
        0,
    ),
    (
        "/** Client. */\nexport const client = makeClient((input, init) => fetch(input, init));",
        0,
    ),
    (
        "/** Total. */\nexport const total = traced(\"total\")((order) => order.sum);",
        1,
    ),
    ("/** A. */\nexport const a = 1;", 0),
    ("export const a = 1;", 1),
    (
        "/**\n * F.\n *\n * @param x - X.\n */\nexport function f(x: number, y: string): void {}",
        1,
    ),
    (
        "/**\n * F.\n *\n * @param z - Z.\n */\nfunction f<T extends { a: () => void }>(x: T): void {}",
        2,
    ),
    (
        "/** T. */\nexport type T = {\n  readonly kind: 't';\n  /** A. */\n  readonly a: string;\n  readonly b?: number;\n};",
        1,
    ),
    ("// a narration\n/** A. */\nconst a = 1;", 0),
    (
        "/**\n * F.\n *\n * @param fields - What to set.\n */\nfunction f(fields: {\n  a?: string;\n} = {}): void {}",
        0,
    ),
    (
        "/** T. */\ntype T = {\n  /** D. */\n  data: {\n    items: string;\n  };\n};",
        1,
    ),
    (
        "/**\n * F.\n *\n * @param props.a - A.\n */\nfunction F({ a }: { readonly a: string }) {}",
        0,
    ),
];

#[test]
fn each_case_reports_what_lacks_its_doc_comment() {
    let fixture = Fixture::new();
    fixture.rule("docs", DOCS);
    for (index, (code, _)) in CASES.iter().enumerate() {
        fixture.write(&format!("src/case{index}.ts"), code);
    }
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 1, "{}{}", outcome.stdout, outcome.stderr);
    for (index, (code, expected)) in CASES.iter().enumerate() {
        let prefix = format!("src/case{index}.ts:");
        let found = outcome
            .findings_of("docs")
            .iter()
            .filter(|line| line.starts_with(&prefix))
            .count();
        assert_eq!(found, *expected, "case {index}:\n{code}\n{}", outcome.stdout);
    }
}

#[test]
fn roles_pick_the_declarations_and_members_that_need_a_doc_comment() {
    let fixture = Fixture::new();
    fixture
        .rule(
            "type-docs",
            r#"
message = "Document the types."
[docs]
roles = ["type", "field"]
params = false
[[example]]
lang = "ts"
bad = ["interface Post {}", "/** P. */\ninterface Post {\n  id: string;\n}"]
good = ["/** P. */\ninterface Post {\n  /** I. */\n  id: string;\n}", "function f(x: number) {}"]
"#,
        )
        .write(
            "src/post.tsx",
            "/** Post. */\nexport interface Post {\n  /** Id. */\n  readonly id: string;\n  title?: string;\n  render(width: number): JSX.Element;\n}\n/** Draws. */\nexport function Card(width: number) { return <div>{width}</div>; }\nexport declare enum Kind { A }\nconst limit: { max: number } = { max: 1 };\n",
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
            "src/post.tsx:5: [type-docs] `title` has no doc comment directly above it. Document the types.",
            "src/post.tsx:6: [type-docs] `render` has no doc comment directly above it. Document the types.",
            "src/post.tsx:10: [type-docs] `Kind` has no doc comment directly above it. Document the types.",
        ],
        "{}",
        outcome.stdout
    );
    fixture.rule(
        "module-docs",
        "message = \"m\"\n[docs]\nroles = [\"module\"]\n[[example]]\nlang = \"ts\"\nbad = \"const a = 1;\"\n",
    );
    let broken = fixture.kotana(&["check"]);
    assert!(
        broken
            .stderr
            .contains("[docs] checks the roles type, function, variable and field; `module` is not one of them"),
        "{}",
        broken.stderr
    );
}

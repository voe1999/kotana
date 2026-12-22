mod fixture;

use fixture::*;

const TERMS: &str = r#"
message = "In English text, write each glossary term after its English name and a slash."
include = ["**/*.md", "**/*.ts", "**/*.tsx"]
[terms]
forms = ["{name}/{term}", "{name}`/{term}", "{name}</c>/{term}"]
skip_code_spans = '\p{Han}'
[terms.names]
"退款订单行" = "RefundOrderLine"
"「订单」" = "Order"
"订单行" = "OrderLine"
"发票" = "Invoice"
"客户" = "Customer"
"订单" = "Order"
"退款" = "Refund"
[[example]]
path = "notes.md"
bad = ["the 订单 button", "Order/订单行"]
good = ["the Order/订单 button", "the `取消退款` button"]
[[example]]
lang = "ts"
bad = "// the author's 客户\nconst a = 1;"
good = "const s = `订单 ${x}`;"
"#;

const CASES: &[(&str, &str, usize)] = &[
    ("md", "Opened with Order/「订单」 on a tab", 0),
    ("md", "one root per family (`Order`/订单)", 0),
    ("md", "<c>RefundOrderLine</c>/退款订单行", 0),
    ("md", "Opened with 「订单」 on a tab", 1),
    ("md", "the 订单行 and the 发票", 2),
    ("md", "Order/订单行", 1),
    ("md", "the `取消退款` button", 0),
    ("ts", "const a = 'author\\'s 客户'; /** the author's 客户 */", 1),
    ("tsx", "const p = <p>不订</p>; // 订单行", 1),
    ("ts", "const s = `订单 ${x}`;", 0),
];

#[test]
fn each_term_is_written_after_its_name() {
    let fixture = Fixture::new();
    fixture.rule("terms", TERMS);
    for (index, (extension, text, _)) in CASES.iter().enumerate() {
        fixture.write(&format!("case{index}.{extension}"), &format!("{text}\n"));
    }
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 1, "{}{}", outcome.stdout, outcome.stderr);
    for (index, (extension, text, expected)) in CASES.iter().enumerate() {
        let prefix = format!("case{index}.{extension}:");
        let found = outcome
            .findings_of("terms")
            .iter()
            .filter(|line| line.starts_with(&prefix))
            .count();
        assert_eq!(found, *expected, "case {index}: {text}\n{}", outcome.stdout);
    }
    assert!(
        outcome
            .stdout
            .contains("case5.md:1: [terms] `订单行` is written without its name; write `OrderLine/订单行`."),
        "{}",
        outcome.stdout
    );
}

const NAMED_FILES: &str = r#"
message = "Name only files that exist; fix the name or drop it."
include = ["**/*.md", "**/*.ts"]
[exists]
regex = '`(?:legacy/[^`\n]*|([^`\n]+))`'
each = '(?:^|/)([\w.-]+\.(?:ts|tsx|js|json|md))(?::\d+(?:-\d+)?)?$'
path = "**/{name}"
ignore = ["bundle.js"]
[[example]]
path = "notes.md"
files = ["src/app.ts"]
bad = "see `src/gone.ts`"
good = ["see `src/app.ts:12` and `bundle.js`", "run `npm test`", "see `legacy/Gone.cs`"]
[[example]]
lang = "ts"
files = ["src/app.ts"]
bad = "/** Like `gone.ts`. */\nconst a = 1;"
good = "const a = '`gone.ts`';"
"#;

#[test]
fn a_file_named_in_a_code_span_must_exist_where_git_sees_it() {
    let fixture = Fixture::new();
    fixture
        .rule("named-files", NAMED_FILES)
        .write(".gitignore", "dist/\n")
        .write("apps/web/App.tsx", "export const app = 1;\n")
        .write(".claude/skills/check/GUIDE.md", "Run `apps/web/App.tsx:3-9`.\n")
        .write("dist/widget.js", "\n")
        .write(
            "README.md",
            "# App\n\nStart at `apps/web/App.tsx:12`, then `GUIDE.md`, `widget.js` and `bundle.js`.\nThe old `legacy/src/Gone.ts` is gone, `npm run build` builds, and `Missing.md` is not here.\n",
        )
        .write("src/main.ts", "/** Reads `App.tsx` and `Gone.tsx`. */\nexport const main = '`Gone.json`';\n");
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 1, "{}{}", outcome.stdout, outcome.stderr);
    assert_eq!(
        outcome.findings_of("named-files"),
        [
            "README.md:3: [named-files] `widget.js` names no file: nothing matches `**/widget.js`. Name only files that exist; fix the name or drop it.",
            "README.md:4: [named-files] `Missing.md` names no file: nothing matches `**/Missing.md`. Name only files that exist; fix the name or drop it.",
            "src/main.ts:1: [named-files] `Gone.tsx` names no file: nothing matches `**/Gone.tsx`. Name only files that exist; fix the name or drop it.",
        ],
        "{}",
        outcome.stdout
    );
}

const SCENARIOS: &str = r#"
message = "Every feature row names, in its last cell, at least one scenario that walks it."
include = ["docs/features.md"]
[exists]
regex = '(?m)^\| (?:---|Feature) .*$|^\|.* \| ([^|\n]*) \|$'
each = '`([\w-]+)`'
path = "scenarios/{name}.ts"
min = 1
[[example]]
path = "docs/features.md"
files = ["scenarios/paid-checkout.ts"]
bad = ["| Feature | Scenarios |\n| --- | --- |\n| Checkout | `checkout-gone` |", "| Checkout | none yet |"]
good = "| Feature | Scenarios |\n| --- | --- |\n| Checkout | `paid-checkout` |"
"#;

#[test]
fn each_table_row_names_at_least_one_file_that_exists() {
    let fixture = Fixture::new();
    fixture
        .rule("scenarios", SCENARIOS)
        .write("scenarios/paid-checkout.ts", "\n")
        .write("scenarios/refund-search.ts", "\n")
        .write(
            "docs/features.md",
            "# Features\n\n| Feature | Test | Scenarios |\n| --- | --- | --- |\n| Checkout page | `checkout.spec.ts` | `paid-checkout` |\n| Search | `search.spec.ts` | `refund-search`, `refund-filter` |\n| Header | `header.spec.ts` | none |\n",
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
            "docs/features.md:6: [scenarios] `refund-filter` names no file: nothing matches `scenarios/refund-filter.ts`. Every feature row names, in its last cell, at least one scenario that walks it.",
            "docs/features.md:7: [scenarios] `none` names 0 of the at least 1 expected. Every feature row names, in its last cell, at least one scenario that walks it.",
        ],
        "{}",
        outcome.stdout
    );
}

#[test]
fn reading_all_of_a_code_file_includes_its_strings() {
    let fixture = Fixture::new();
    fixture
        .rule(
            "terms",
            "message = \"Pair it.\"\n[terms]\nread = \"all\"\n[terms.names]\n\"订单\" = \"Order\"\n[[example]]\nlang = \"ts\"\nbad = \"const a = '订单';\"\ngood = \"const a = 'Order/订单';\"\n",
        )
        .write("src/a.ts", "const label = '订单';\n/** Order/订单 */\nconst b = 1;\n");
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 1, "{}{}", outcome.stdout, outcome.stderr);
    assert!(outcome.stdout.starts_with("src/a.ts:1: [terms]"), "{}", outcome.stdout);
    assert_eq!(outcome.stdout.matches("[terms]").count(), 1, "{}", outcome.stdout);
    fixture.rule(
        "forms",
        "message = \"m\"\n[terms]\nforms = [\"{name}\"]\n[terms.names]\n\"订单\" = \"Order\"\n[[example]]\npath = \"a.md\"\nbad = \"订单\"\n",
    );
    let broken = fixture.kotana(&["check"]);
    assert!(
        broken
            .stderr
            .contains("each of `forms` holds `{term}` once; `{name}` does not"),
        "{}",
        broken.stderr
    );
}

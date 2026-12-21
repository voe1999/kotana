mod fixture;

use fixture::*;

const UNIQUE: &str = r#"
message = "Give each exported name one home and import it from there."
exclude = ["**/*.test.ts"]
[unique]
allow = ["Props"]
"#;

#[test]
fn an_exported_name_declared_in_two_units_is_reported_at_each() {
    let fixture = Fixture::new();
    fixture
        .rule("unique-exports", UNIQUE)
        .write("packages/orders/package.json", "{ \"name\": \"@x/orders\" }\n")
        .write(
            "packages/orders/src/total.ts",
            "export type Total = { amount: number };\nexport function parseOrder(text: string) {\n  return text;\n}\nexport default function Page() {\n  return 1;\n}\nfunction helper() {\n  return 1;\n}\nexport const Props = 1;\n",
        )
        .write("packages/orders/src/total.test.ts", "export const sample = 1;\n")
        .write("packages/billing/package.json", "{ \"name\": \"@x/billing\" }\n")
        .write(
            "packages/billing/src/total.ts",
            "export interface Total {\n  amount: number;\n}\nexport const parseOrder = (text: string) => text;\nexport default function Page() {\n  return 2;\n}\nfunction helper() {\n  return 2;\n}\nexport const Props = 2;\n",
        )
        .write("packages/billing/src/total.test.ts", "export const sample = 2;\n")
        .write(
            "Sources/Core/Money.swift",
            "public struct Money {\n    public let amount: Int\n}\nstruct Hidden {}\nlet open = true\n",
        )
        .write(
            "Sources/App/Money.swift",
            "@MainActor public final class Money {\n    public let amount: Int\n}\nstruct Hidden {}\nlet open = true\n",
        )
        .write("packages/billing/src/fees.ts", "export const rate = 1;\n")
        .write("packages/billing/src/tax.ts", "export const rate = 2;\n");
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 1, "{}", outcome.stderr);
    let money = "`Money` is exported from 2 units: `App` at Sources/App/Money.swift:1, `Core` at Sources/Core/Money.swift:1. Give each exported name one home and import it from there.";
    let total = "`Total` is exported from 2 units: `@x/billing` at packages/billing/src/total.ts:1, `@x/orders` at packages/orders/src/total.ts:1. Give each exported name one home and import it from there.";
    let parse = "`parseOrder` is exported from 2 units: `@x/billing` at packages/billing/src/total.ts:4, `@x/orders` at packages/orders/src/total.ts:2. Give each exported name one home and import it from there.";
    assert_eq!(
        outcome
            .stdout
            .lines()
            .filter(|line| line.contains(": ["))
            .collect::<Vec<_>>(),
        [
            format!("Sources/App/Money.swift:1: [unique-exports] {money}"),
            format!("Sources/Core/Money.swift:1: [unique-exports] {money}"),
            format!("packages/billing/src/total.ts:1: [unique-exports] {total}"),
            format!("packages/billing/src/total.ts:4: [unique-exports] {parse}"),
            format!("packages/orders/src/total.ts:1: [unique-exports] {total}"),
            format!("packages/orders/src/total.ts:2: [unique-exports] {parse}"),
        ],
        "{}",
        outcome.stdout
    );
}

#[test]
fn a_rust_crate_shares_only_what_it_declares_pub() {
    let fixture = Fixture::new();
    fixture.write(
        "Cargo.toml",
        "[workspace]\nresolver = \"3\"\nmembers = [\"a\", \"b\"]\n",
    );
    write_crate(&fixture, "a", "a", "");
    write_crate(&fixture, "b", "b", "");
    fixture
        .rule("unique-exports", UNIQUE)
        .write(
            "a/src/lib.rs",
            "pub struct Ledger;\npub(crate) fn settle() {}\nfn round() {}\n",
        )
        .write(
            "b/src/lib.rs",
            "pub enum Ledger {}\npub(crate) fn settle() {}\nfn round() {}\n",
        );
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 1, "{}", outcome.stderr);
    let lines: Vec<&str> = outcome.stdout.lines().filter(|line| line.contains(": [")).collect();
    assert_eq!(lines.len(), 2, "{}", outcome.stdout);
    assert!(
        lines[0].starts_with("a/src/lib.rs:1: [unique-exports] `Ledger` is exported from 2 units: `a` at a/src/lib.rs:1, `b` at b/src/lib.rs:1."),
        "{}",
        outcome.stdout
    );
}

mod fixture;

use fixture::*;

#[test]
fn a_forbid_may_allow_imports_guarded_by_if() {
    let fixture = Fixture::new();
    let rule = |conditional: &str| {
        format!(
            "message = \"Shared code stays platform neutral.\"\n[forbid]\nunits = {{ shared = \"Shared/**\" }}\nfrom = [\"shared\"]\nto = [\"UIKit\", \"AppKit\"]\n{conditional}"
        )
    };
    fixture
        .rule("platform", &rule(""))
        .write(
            "Shared/Bridge.swift",
            "import Foundation\n#if canImport(UIKit)\nimport UIKit\n#else\nimport AppKit\n#endif\n",
        )
        .write("Shared/Feed.swift", "import Foundation\nimport UIKit\n");
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.stdout.matches("[platform]").count(), 3, "{}", outcome.stdout);

    fixture.rule("platform", &rule("conditional_imports = \"allowed\"\n"));
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 1, "{}", outcome.stderr);
    assert!(
        outcome
            .stdout
            .contains("Shared/Feed.swift:2: [platform] `shared` must not depend on `UIKit`."),
        "{}",
        outcome.stdout
    );
    assert_eq!(outcome.stdout.matches("[platform]").count(), 1, "{}", outcome.stdout);
}

#[test]
fn a_transitive_forbid_follows_dev_dependencies_only_on_the_first_hop() {
    let fixture = Fixture::new();
    fixture.write(
        "Cargo.toml",
        "[workspace]\nresolver = \"3\"\nmembers = [\"a\", \"b\", \"c\", \"d\"]\n",
    );
    write_crate(&fixture, "c", "c", "");
    write_crate(&fixture, "b", "b", "\n[dev-dependencies]\nc = { path = \"../c\" }\n");
    write_crate(&fixture, "d", "d", "\n[dependencies]\nc = { path = \"../c\" }\n");
    write_crate(
        &fixture,
        "a",
        "a",
        "\n[dependencies]\nb = { path = \"../b\" }\n\n[dev-dependencies]\nd = { path = \"../d\" }\n",
    );
    fixture.rule(
        "layers",
        "message = \"a must not reach c.\"\n[forbid]\ndev_dependencies = \"include\"\nfrom = \"a\"\nto = \"c\"\ntransitive = true\n",
    );
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 1, "{}", outcome.stderr);
    assert!(
        outcome
            .stdout
            .contains("a/Cargo.toml: [layers] `a` reaches `c` through a -> d -> c."),
        "{}",
        outcome.stdout
    );
    assert_eq!(outcome.stdout.lines().count(), 1, "{}", outcome.stdout);
}

#[test]
fn a_forbid_bans_a_crate_family_by_glob() {
    let fixture = Fixture::new();
    fixture.write(
        "Cargo.toml",
        "[workspace]\nresolver = \"3\"\nmembers = [\"editor-core\", \"editor-view\", \"mid\", \"store\", \"store-internal\"]\n",
    );
    write_crate(&fixture, "store-internal", "store-internal", "");
    write_crate(
        &fixture,
        "store",
        "store",
        "\n[dependencies]\nstore-internal = { path = \"../store-internal\" }\n",
    );
    write_crate(
        &fixture,
        "mid",
        "mid",
        "\n[dependencies]\nstore = { path = \"../store\" }\n",
    );
    write_crate(
        &fixture,
        "editor-core",
        "editor-core",
        "\n[dependencies]\nmid = { path = \"../mid\" }\n",
    );
    write_crate(
        &fixture,
        "editor-view",
        "editor-view",
        "\n[dependencies]\nstore-internal = { path = \"../store-internal\" }\n",
    );
    fixture.rule(
        "layers",
        "message = \"The editor stays storage free.\"\n[forbid]\nfrom = \"editor-*\"\nto = \"store*\"\ntransitive = true\n",
    );
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 1, "{}", outcome.stderr);
    assert!(
        outcome.stdout.contains(
            "editor-core/Cargo.toml: [layers] `editor-core` reaches `store` through editor-core -> mid -> store."
        ),
        "{}",
        outcome.stdout
    );
    assert!(
        outcome
            .stdout
            .contains("editor-view/Cargo.toml:7: [layers] `editor-view` must not depend on `store-internal`."),
        "{}",
        outcome.stdout
    );
    assert_eq!(outcome.stdout.lines().count(), 2, "{}", outcome.stdout);
}

#[test]
fn a_forbid_names_its_units_and_the_old_table_says_where_it_moved() {
    let fixture = Fixture::new();
    fixture
        .rule(
            "typo",
            "message = \"No UI in the core.\"\n[forbid]\nfrom = [\"Kore\"]\nto = [\"UIKit\"]\n",
        )
        .write("Packages/Core/Sources/Core/Store.swift", "import UIKit\n");
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 1, "{}{}", outcome.stdout, outcome.stderr);
    assert!(
        outcome
            .stdout
            .contains("[typo] `from` matches no unit. Units found: Core"),
        "{}",
        outcome.stdout
    );

    fixture.rule(
        "typo",
        "message = \"No UI in the core.\"\n[layers]\norder = [\"Core\"]\n[[layers.forbid]]\nfrom = [\"Core\"]\nto = [\"UIKit\"]\n",
    );
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 2, "{}{}", outcome.stdout, outcome.stderr);
    assert!(
        outcome.stderr.contains("[[layers.forbid]] is now its own rule"),
        "{}",
        outcome.stderr
    );
}

#[test]
fn a_forbid_allowlist_reports_any_module_it_does_not_list_in_the_files_it_includes() {
    let fixture = Fixture::new();
    fixture
        .rule(
            "domain-imports",
            "message = \"Domain source uses only the domain libraries.\"\ninclude = [\"packages/*/src/**\"]\n[forbid]\nfrom = [\"@x/orders\", \"@x/billing\"]\nonly = [\"zod\", \"immutable\", \"@x/*\"]\n",
        )
        .rule(
            "domain-manifests",
            "message = \"Domain packages declare only the domain libraries.\"\ninclude = [\"packages/*/package.json\"]\n[forbid]\nfrom = [\"@x/orders\", \"@x/billing\"]\nonly = [\"zod\", \"immutable\", \"@x/*\"]\ndev_dependencies = \"include\"\n",
        )
        .write("packages/orders/package.json", "{\n  \"name\": \"@x/orders\",\n  \"dependencies\": {\n    \"zod\": \"^4\"\n  }\n}\n")
        .write(
            "packages/billing/package.json",
            "{\n  \"name\": \"@x/billing\",\n  \"dependencies\": {\n    \"@x/orders\": \"*\",\n    \"lodash\": \"^4\"\n  },\n  \"devDependencies\": {\n    \"vitest\": \"^5\"\n  }\n}\n",
        )
        .write(
            "packages/orders/src/order.ts",
            "import { z } from 'zod';\nimport { readFile } from 'node:fs';\nimport { total } from './total.ts';\nimport { post } from '@x/orders/order';\n",
        )
        .write("packages/orders/src/total.ts", "export const total = 1;\n")
        .write("packages/orders/test/post.test.ts", "import { test } from 'vitest';\n")
        .write("packages/billing/src/intent.ts", "import { post } from '@x/orders';\nimport { Map } from 'immutable';\n");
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
            "packages/billing/package.json:5: [domain-manifests] `@x/billing` may depend only on what `only` lists, not on `lodash`. Domain packages declare only the domain libraries.",
            "packages/billing/package.json:8: [domain-manifests] `@x/billing` may depend only on what `only` lists, not on `vitest`. Domain packages declare only the domain libraries.",
            "packages/orders/src/order.ts:2: [domain-imports] `@x/orders` may depend only on what `only` lists, not on `fs`. Domain source uses only the domain libraries.",
        ],
        "{}",
        outcome.stdout
    );
    fixture.rule(
        "both",
        "message = \"m\"\n[forbid]\nfrom = [\"@x/orders\"]\nto = [\"lodash\"]\nonly = [\"zod\"]\n",
    );
    let broken = fixture.kotana(&["check"]);
    assert!(
        broken
            .stderr
            .contains("[forbid] needs exactly one of `to` (the modules banned) or `only` (the modules allowed)"),
        "{}",
        broken.stderr
    );
}

#[test]
fn a_transitive_forbid_follows_only_the_files_its_include_reads() {
    let fixture = Fixture::new();
    fixture
        .write(
            "a/package.json",
            "{ \"name\": \"a\", \"devDependencies\": { \"lodash\": \"*\" } }\n",
        )
        .write("c/package.json", "{ \"name\": \"c\" }\n")
        .write("a/src/s.ts", "export const s = 1;\n")
        .write("a/test/t.ts", "import { c } from 'c';\n")
        .write("c/src/c.ts", "import { chunk } from 'lodash';\nexport const c = chunk;\n")
        .rule(
            "source-only",
            "message = \"a stays off lodash.\"\ninclude = [\"*/src/**\"]\n[forbid]\nfrom = \"a\"\nto = \"lodash\"\ntransitive = true\ndev_dependencies = \"include\"\n",
        )
        .rule(
            "everything",
            "message = \"a stays off lodash.\"\n[forbid]\nfrom = \"a\"\nto = \"lodash\"\ntransitive = true\n",
        );
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 1, "{}", outcome.stderr);
    assert_eq!(
        outcome
            .stdout
            .lines()
            .filter(|line| line.contains(": ["))
            .collect::<Vec<_>>(),
        ["a/package.json: [everything] `a` reaches `lodash` through a -> c -> lodash. a stays off lodash."],
        "{}",
        outcome.stdout
    );
}

#[test]
fn a_cargo_manifest_outside_include_adds_no_edges() {
    let fixture = Fixture::new();
    fixture.write(
        "Cargo.toml",
        "[workspace]\nresolver = \"3\"\nmembers = [\"a\", \"b\", \"c\"]\n",
    );
    write_crate(&fixture, "c", "c", "");
    write_crate(&fixture, "b", "b", "\n[dependencies]\nc = { path = \"../c\" }\n");
    write_crate(&fixture, "a", "a", "\n[dependencies]\nb = { path = \"../b\" }\n");
    fixture
        .rule(
            "source-only",
            "message = \"a must not reach c.\"\ninclude = [\"*/src/**\"]\n[forbid]\nfrom = \"a\"\nto = \"c\"\ntransitive = true\n",
        )
        .rule(
            "manifests",
            "message = \"a must not reach c.\"\n[forbid]\nfrom = \"a\"\nto = \"c\"\ntransitive = true\n",
        );
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 1, "{}", outcome.stderr);
    assert_eq!(
        outcome
            .stdout
            .lines()
            .filter(|line| line.contains(": ["))
            .collect::<Vec<_>>(),
        ["a/Cargo.toml: [manifests] `a` reaches `c` through a -> b -> c. a must not reach c."],
        "{}",
        outcome.stdout
    );
}

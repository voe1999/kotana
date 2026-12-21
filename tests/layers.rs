mod fixture;

use fixture::*;

#[test]
fn swift_targets_may_import_only_lower_layers() {
    let fixture = Fixture::new();
    fixture
        .rule(
            "layers",
            "message = \"Downward only.\"\n[layers]\norder = [\"Model\", \"Core\", \"UI\"]\n",
        )
        .rule(
            "core-without-ui",
            "message = \"The core stays free of UI frameworks.\"\n[forbid]\nfrom = [\"Core\"]\nto = [\"UIKit\"]\n",
        )
        .write(
            "Packages/Model/Sources/Model/Item.swift",
            "import Foundation\nimport Core\n",
        )
        .write("Packages/Core/Sources/Core/Store.swift", "import Model\nimport UIKit\n")
        .write("Packages/UI/Sources/UI/View.swift", "import Core\nimport Model\n")
        .write("Packages/UI/Tests/UITests/ViewTests.swift", "import Model\n");
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 1, "{}", outcome.stderr);
    assert!(
        outcome
            .stdout
            .contains("Item.swift:2: [layers] `Model` depends on `Core`, which sits in a higher layer."),
        "{}",
        outcome.stdout
    );
    assert!(
        outcome.stdout.contains(
            "Store.swift:2: [core-without-ui] `Core` must not depend on `UIKit`. The core stays free of UI frameworks."
        ),
        "{}",
        outcome.stdout
    );
    assert_eq!(outcome.stdout.matches("[layers]").count(), 1, "{}", outcome.stdout);
    assert_eq!(
        outcome.stdout.matches("[core-without-ui]").count(),
        1,
        "{}",
        outcome.stdout
    );
}

#[test]
fn npm_packages_may_use_only_what_their_table_reaches() {
    let fixture = Fixture::new();
    fixture
        .rule(
            "boundaries",
            "message = \"Follow the table.\"\n[layers.may_use]\n\"@x/orders\" = []\n\"@x/billing\" = [\"@x/orders\"]\n\"@x/web\" = [\"@x/billing\"]\n",
        )
        .write("packages/orders/package.json", "{\"name\": \"@x/orders\"}")
        .write("packages/billing/package.json", "{\"name\": \"@x/billing\"}")
        .write("apps/web/package.json", "{\"name\": \"@x/web\"}")
        .write("packages/orders/src/order.ts", "import { invoice } from \"@x/billing/invoice\";\n")
        .write("apps/web/src/main.ts", "import { order } from \"@x/orders\";\nimport { invoice } from \"../../../packages/billing/src/invoice\";\nimport { z } from \"zod\";\n");
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 1, "{}", outcome.stderr);
    assert!(
        outcome.stdout.contains(
            "packages/orders/src/order.ts:1: [boundaries] `@x/orders` may use only no other unit, not `@x/billing`."
        ),
        "{}",
        outcome.stdout
    );
    assert_eq!(outcome.stdout.matches("[boundaries]").count(), 1, "{}", outcome.stdout);
}

#[test]
fn path_units_follow_tsconfig_path_aliases() {
    let fixture = Fixture::new();
    fixture
        .rule(
            "layers",
            "message = \"Features use the kit, never the reverse.\"\n[layers]\norder = [\"kit\", \"features\"]\nunlisted = \"ignore\"\n[layers.units]\nkit = \"web/src/kit/**\"\nfeatures = \"web/src/features/**\"\n",
        )
        .write("web/package.json", "{\"name\": \"web\"}")
        .write("web/tsconfig.base.json", "{\n  // aliases\n  \"compilerOptions\": {\n    \"paths\": { \"@/*\": [\"./src/*\"], \"@/legacy/*\": [\"./src/features/*\"], \"effect\": [\"./node_modules/effect/index.d.ts\"], },\n  },\n}\n")
        .write("web/tsconfig.json", "{ \"extends\": \"./tsconfig.base.json\" }")
        .write("web/src/features/page.ts", "import { Button } from \"@/kit/button\";\nimport { Effect } from \"effect\";\n")
        .write("web/src/kit/button.ts", "import { page } from \"@/legacy/page\";\n")
        .rule(
            "plain-features",
            "message = \"Features stay plain.\"\n[forbid]\nfrom = [\"features\"]\nto = [\"effect\"]\nunits = { features = \"web/src/features/**\" }\n",
        );
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 1, "{}", outcome.stderr);
    assert!(
        outcome.stdout.contains("web/src/features/page.ts:2: [plain-features]"),
        "{}",
        outcome.stdout
    );
    assert_eq!(
        outcome
            .stdout
            .lines()
            .filter(|line| line.contains("[layers]"))
            .collect::<Vec<_>>(),
        [
            "web/src/kit/button.ts:1: [layers] `kit` depends on `features`, which sits in a higher layer. Features use the kit, never the reverse."
        ],
        "{}",
        outcome.stdout
    );
}

#[test]
fn a_unit_missing_from_the_model_is_reported() {
    let fixture = Fixture::new();
    fixture
        .rule("layers", "message = \"m\"\n[layers]\norder = [\"Model\", \"Ghost\"]\n")
        .write("Sources/Model/A.swift", "import Foundation\n")
        .write("Sources/Extra/B.swift", "import Model\n")
        .write("Sources/Lonely/C.swift", "import Foundation\n");
    let outcome = fixture.kotana(&["check"]);
    assert!(
        outcome.stdout.contains("`Extra` is not in any layer"),
        "{}",
        outcome.stdout
    );
    assert!(!outcome.stdout.contains("`Lonely`"), "{}", outcome.stdout);
    assert!(
        outcome
            .stdout
            .contains("the order names `Ghost`, but no unit has that name"),
        "{}",
        outcome.stdout
    );
}

#[test]
fn swift_directory_units_in_one_target_are_linked_by_type_references() {
    let fixture = Fixture::new();
    let rule = |references: &str| {
        format!(
            "message = \"Engine stays at the bottom.\"\n[layers]\norder = [\"engine\", \"platform\"]\nunits = {{ engine = \"Engine/**\", platform = \"Platform/**\" }}\n{references}"
        )
    };
    fixture
        .rule("layers", &rule(""))
        .write("Platform/TokenStore.swift", "final class TokenStore { static let shared = TokenStore() }\nstruct Ticket {}\nstruct Session {}\n")
        .write(
            "Engine/BadEngine.swift",
            "import Foundation\nstruct BadEngine {\n    let session: Session\n    let store: TokenStore\n    func go() { _ = TokenStore.shared }\n}\n",
        )
        .write("Engine/Parser.swift", "struct Parser { let ticket: Ticket? }\nstruct Ticket {}\n")
        .write("Platform/Client.swift", "struct Client { let parser: Parser }\n");
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(
        outcome.code, 0,
        "imports only by default: {}{}",
        outcome.stdout, outcome.stderr
    );

    fixture.rule("layers", &rule("type_references = \"include\"\n"));
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 1, "{}", outcome.stderr);
    assert!(
        outcome.stdout.contains(
            "Engine/BadEngine.swift:4: [layers] `engine` depends on `platform` (type `TokenStore`), which sits in a higher layer."
        ),
        "{}",
        outcome.stdout
    );
    assert!(
        outcome
            .stdout
            .contains("Engine/BadEngine.swift:3: [layers] `engine` depends on `platform` (type `Session`)"),
        "{}",
        outcome.stdout
    );
    assert_eq!(outcome.stdout.matches("[layers]").count(), 2, "{}", outcome.stdout);
}

#[test]
fn a_path_unit_that_matches_no_files_is_reported() {
    let fixture = Fixture::new();
    fixture
        .rule(
            "layers",
            "message = \"Engine stays at the bottom.\"\n[layers]\norder = [\"engine\", \"platform\"]\nunits = { engine = \"Engine\", platform = \"Platform/**\" }\n",
        )
        .write("Engine/Parser.swift", "import Platform\n")
        .write("Platform/Client.swift", "struct Client {}\n");
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 1, "{}", outcome.stderr);
    assert!(
        outcome.stdout.contains(
            "[layers] unit `engine` = \"Engine\" matches no files; a directory needs `Engine/**`, so it checks nothing"
        ),
        "{}",
        outcome.stdout
    );
}

#[test]
fn a_nested_cargo_workspace_excluded_from_the_root_is_still_a_unit() {
    let fixture = Fixture::new();
    fixture.write(
        "Cargo.toml",
        "[workspace]\nresolver = \"3\"\nmembers = [\"a\"]\nexclude = [\"tools/b\"]\n",
    );
    write_crate(&fixture, "a", "a", "");
    write_crate(
        &fixture,
        "tools/b",
        "b",
        "\n[workspace]\n\n[dependencies]\na = { path = \"../../a\" }\n",
    );
    write_crate(&fixture, "a/tests/fixture", "fixture", "");
    fixture.rule(
        "layers",
        "message = \"Downward only.\"\n[layers]\norder = [\"a\", \"b\"]\n",
    );
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 0, "{}{}", outcome.stdout, outcome.stderr);

    fixture.rule(
        "layers",
        "message = \"Downward only.\"\n[layers]\norder = [\"b\", \"a\"]\n",
    );
    let outcome = fixture.kotana(&["check"]);
    assert!(
        outcome
            .stdout
            .contains("tools/b/Cargo.toml:9: [layers] `b` depends on `a`, which sits in a higher layer."),
        "{}{}",
        outcome.stdout,
        outcome.stderr
    );
}

#[test]
fn rust_path_units_inside_one_crate_are_linked_by_module_paths() {
    let fixture = Fixture::new();
    fixture
        .rule(
            "layers",
            "message = \"The domain uses no storage.\"\n[layers]\norder = [\"domain\", \"storage\"]\nunits = { domain = \"src/domain/**\", storage = \"src/storage/**\" }\nunlisted = \"ignore\"\n",
        )
        .rule(
            "entry-without-storage",
            "message = \"The entry point reaches storage through the domain.\"\n[forbid]\nfrom = [\"shop\"]\nto = [\"storage\"]\nunits = { domain = \"src/domain/**\", storage = \"src/storage/**\" }\n",
        )
        .write(
            "Cargo.toml",
            "[package]\nname = \"shop\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        )
        .write("src/lib.rs", "pub mod domain;\npub mod storage;\n")
        .write("src/domain/rules.rs", "use std::collections::BTreeMap;\nuse super::order::Order;\n")
        .write("src/storage/mod.rs", "pub mod db;\n")
        .write(
            "src/storage/db.rs",
            "use crate::domain::order::Order;\npub struct Pool;\npub fn save(_: Order) {}\n",
        )
        .write("src/domain/mod.rs", "pub mod order;\npub mod rules;\npub mod storage;\n")
        .write("src/main.rs", "mod domain;\nmod storage;\nfn main() {\n    storage::db::save(domain::order::Order);\n}\n")
        .write("src/domain/storage.rs", "pub struct Snapshot;\n")
        .write(
            "src/domain/order.rs",
            "use crate::{storage::db::Pool, domain::storage::Snapshot};\npub struct Order;\n\nfn load() -> Snapshot {\n    let _ = crate::storage::db::save(Order);\n    Snapshot\n}\n\n#[cfg(test)]\nmod tests {\n    use super::super::storage::Snapshot;\n    use super::*;\n}\n",
        );
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 1, "{}{}", outcome.stdout, outcome.stderr);
    let lines: Vec<&str> = outcome
        .stdout
        .lines()
        .filter(|line| line.contains("[layers]"))
        .collect();
    assert_eq!(
        lines,
        [
            "src/domain/order.rs:1: [layers] `domain` depends on `storage`, which sits in a higher layer. The domain uses no storage.",
            "src/domain/order.rs:5: [layers] `domain` depends on `storage`, which sits in a higher layer. The domain uses no storage.",
        ],
        "{}",
        outcome.stdout
    );
    let entry: Vec<&str> = outcome
        .stdout
        .lines()
        .filter(|line| line.contains("[entry-without-storage]"))
        .collect();
    assert_eq!(
        entry,
        [
            "src/main.rs:4: [entry-without-storage] `shop` must not depend on `storage`. The entry point reaches storage through the domain."
        ],
        "{}",
        outcome.stdout
    );
}

#[test]
fn a_package_json_dependency_counts_for_the_layers_before_any_file_imports_it() {
    let fixture = Fixture::new();
    fixture
        .rule(
            "boundaries",
            "message = \"Follow the table.\"\n[layers]\norder = [\"@x/orders\", \"@x/billing\"]\n",
        )
        .write(
            "packages/orders/package.json",
            "{\n  \"name\": \"@x/orders\",\n  \"dependencies\": {\n    \"@x/billing\": \"*\"\n  }\n}\n",
        )
        .write(
            "packages/billing/package.json",
            "{\n  \"name\": \"@x/billing\",\n  \"dependencies\": {\n    \"@x/orders\": \"*\"\n  }\n}\n",
        )
        .write("packages/orders/src/order.ts", "export const order = 1;\n");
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
            "packages/orders/package.json:4: [boundaries] `@x/orders` depends on `@x/billing`, which sits in a higher layer. Follow the table."
        ],
        "{}",
        outcome.stdout
    );
}

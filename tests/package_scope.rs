mod fixture;

use fixture::*;

const WEB_PACKAGE: &str = r#"{
  "name": "web",
  "dependencies": { "@reduxjs/toolkit": "2.17.0", "react": "19.3.1", "react-redux": "9.3.3", "shared": "workspace:*" }
}
"#;

const FIXTURE_TOOL: &str = r#"const parsers = new Map<string, Parser>();
let drift = false;
export let skipped = 0;

export function domFrom(html: string): HTMLElement {
  const dom = document.createElement("div");
  dom.innerHTML = html;
  return dom;
}
"#;

fn findings(outcome: &Outcome) -> Vec<String> {
    findings_of(
        outcome,
        &["ts-no-module-state", "ts-no-raw-html", "ts-components-hold-no-state"],
    )
}

#[test]
fn the_react_rules_govern_the_packages_a_react_or_redux_package_runs() {
    let fixture = Fixture::new();
    fixture
        .write("web/package.json", WEB_PACKAGE)
        .write("web/src/package.json", "{ \"type\": \"module\" }\n")
        .write("web/src/cache.ts", FIXTURE_TOOL)
        .write(
            "tools/fixtures/package.json",
            "{ \"type\": \"module\", \"dependencies\": { \"jsdom\": \"20.0.3\" } }\n",
        )
        .write("tools/fixtures/generate.ts", FIXTURE_TOOL)
        .write(
            "tools/build/package.json",
            "{ \"name\": \"build\", \"dependencies\": { \"jsdom\": \"20.0.3\" }, \"devDependencies\": { \"web\": \"workspace:*\" } }\n",
        )
        .write("tools/build/run.ts", FIXTURE_TOOL)
        .write("shared/package.json", "{ \"name\": \"shared\", \"dependencies\": { \"core\": \"workspace:*\" } }\n")
        .write("shared/src/cache.ts", FIXTURE_TOOL)
        .write("core/package.json", "{ \"name\": \"core\" }\n")
        .write("core/src/cache.ts", FIXTURE_TOOL)
        .write("plugins/live/package.json", "{ \"name\": \"live\" }\n")
        .write(
            "plugins/live/client.js",
            "const React = require(\"react\");\nlet open = false;\nexport const Panel = () => React.useState(open);\n",
        )
        .write("scripts/generate.ts", FIXTURE_TOOL)
        .write("site/package.json", "{ \"devDependencies\": { \"vue\": \"3.6.0\" } }\n")
        .write("site/src/render.ts", FIXTURE_TOOL);
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(
        findings(&outcome),
        [
            "core/src/cache.ts:1 ts-no-module-state",
            "core/src/cache.ts:2 ts-no-module-state",
            "core/src/cache.ts:3 ts-no-module-state",
            "core/src/cache.ts:7 ts-no-raw-html",
            "plugins/live/client.js:2 ts-no-module-state",
            "plugins/live/client.js:3 ts-components-hold-no-state",
            "shared/src/cache.ts:1 ts-no-module-state",
            "shared/src/cache.ts:2 ts-no-module-state",
            "shared/src/cache.ts:3 ts-no-module-state",
            "shared/src/cache.ts:7 ts-no-raw-html",
            "site/src/render.ts:7 ts-no-raw-html",
            "web/src/cache.ts:1 ts-no-module-state",
            "web/src/cache.ts:2 ts-no-module-state",
            "web/src/cache.ts:3 ts-no-module-state",
            "web/src/cache.ts:7 ts-no-raw-html",
        ],
        "{}",
        outcome.stdout
    );
}

const HAND_WRITTEN_STORE: &str = r#"import { create } from "zustand";
const sumReducer = (total: number, next: number) => total + next;
export const useCount = create(() => ({ count: [1, 2].reduce(sumReducer, 0) }));
"#;

#[test]
fn the_redux_rules_leave_code_that_no_react_or_redux_package_runs() {
    let fixture = Fixture::new();
    fixture
        .write("web/package.json", WEB_PACKAGE)
        .write("web/src/count.ts", HAND_WRITTEN_STORE)
        .write(
            "site/package.json",
            "{ \"name\": \"site\", \"dependencies\": { \"vue\": \"3.6.0\" } }\n",
        )
        .write("site/src/count.ts", HAND_WRITTEN_STORE)
        .write(
            "server/package.json",
            "{ \"name\": \"server\", \"dependencies\": { \"express\": \"5.2.0\" } }\n",
        )
        .write("server/count.ts", HAND_WRITTEN_STORE);
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(
        findings_of(&outcome, &["ts-redux-with-toolkit", "ts-state-lives-in-the-store"]),
        [
            "web/src/count.ts:1 ts-state-lives-in-the-store",
            "web/src/count.ts:2 ts-redux-with-toolkit",
        ],
        "{}",
        outcome.stdout
    );
}

const SWIFT_PACKAGE: &str = r#"// swift-tools-version: 6.2
import PackageDescription

let package = Package(name: "Reader", platforms: [.iOS(.v26), .macOS(.v26)], targets: [])
"#;

const LINE_READER: &str = r#"import Foundation

public final class LineReader {
    private var buffer = Data()
    public init() {}
}

public actor Pool {
    var idle: [Int] = []
}

public func index() {
    Task { await reindex() }
}
"#;

const SWIFT_STATE_RULES: &[&str] = &[
    "swift-classes-hold-no-state",
    "swift-actors-are-effect-state",
    "swift-no-tasks",
];

#[test]
fn the_swift_state_rules_govern_the_modules_an_app_runs() {
    let fixture = Fixture::new();
    fixture
        .write("Package.swift", SWIFT_PACKAGE)
        .write(
            "Sources/App/Screen.swift",
            "import SwiftUI\n@testable import Core\n\nstruct Screen: View {\n    var body: some View { Text(\"\") }\n}\n",
        )
        .write("Sources/Core/Reader.swift", LINE_READER)
        .write("Sources/Tool/Reader.swift", LINE_READER)
        .write("Server/Package.swift", SWIFT_PACKAGE)
        .write("Server/Sources/Server/Reader.swift", LINE_READER)
        .write("Mac/Mac.xcodeproj/project.pbxproj", "MACOSX_DEPLOYMENT_TARGET = 26.0;\n")
        .write("Mac/Sources/Windows/Main.swift", "#if canImport(AppKit)\nimport AppKit\n#endif\n")
        .write("Mac/Sources/Models/Reader.swift", LINE_READER);
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(
        findings_of(&outcome, SWIFT_STATE_RULES),
        [
            "Mac/Sources/Models/Reader.swift:13 swift-no-tasks",
            "Mac/Sources/Models/Reader.swift:4 swift-classes-hold-no-state",
            "Mac/Sources/Models/Reader.swift:8 swift-actors-are-effect-state",
            "Sources/Core/Reader.swift:13 swift-no-tasks",
            "Sources/Core/Reader.swift:4 swift-classes-hold-no-state",
            "Sources/Core/Reader.swift:8 swift-actors-are-effect-state",
        ],
        "{}",
        outcome.stdout
    );
}

#[test]
fn a_source_file_named_like_a_manifest_starts_no_module() {
    let fixture = Fixture::new();
    fixture
        .write(
            "Mac/Mac.xcodeproj/project.pbxproj",
            "MACOSX_DEPLOYMENT_TARGET = 26.0;\n",
        )
        .write("Mac/Sources/Windows/Main.swift", "import AppKit\n")
        .write(
            "Mac/Sources/Models/Project.swift",
            "struct Project: Hashable {\n    let name: String\n}\n",
        )
        .write("Mac/Sources/Models/Reader.swift", LINE_READER);
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(
        findings_of(&outcome, SWIFT_STATE_RULES),
        [
            "Mac/Sources/Models/Reader.swift:13 swift-no-tasks",
            "Mac/Sources/Models/Reader.swift:4 swift-classes-hold-no-state",
            "Mac/Sources/Models/Reader.swift:8 swift-actors-are-effect-state",
        ],
        "{}",
        outcome.stdout
    );
}

fn findings_of(outcome: &Outcome, rules: &[&str]) -> Vec<String> {
    let mut found: Vec<String> = rules
        .iter()
        .flat_map(|rule| {
            outcome
                .findings_of(rule)
                .into_iter()
                .map(move |line| format!("{} {rule}", line.split(": ").next().unwrap_or(line)))
        })
        .collect();
    found.sort();
    found
}

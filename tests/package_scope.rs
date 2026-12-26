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
    let mut found: Vec<String> = ["ts-no-module-state", "ts-no-raw-html", "ts-components-hold-no-state"]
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

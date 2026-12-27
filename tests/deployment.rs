mod fixture;

use fixture::*;

const OBSERVABLE: &str = r#"
message = "Use @Observable."
include = ["**/*.swift"]
deployment_target = { iOS = "17.0", macOS = "14", macCatalyst = "17" }

[pattern]
regex = '\bObservableObject\b'

[[example]]
lang = "swift"
bad = "final class Library: ObservableObject {}"
good = "@Observable final class Library {}"
"#;

const MODEL: &str = "final class Library: ObservableObject {}\n";

#[test]
fn a_rule_with_a_deployment_target_applies_only_where_every_platform_reaches_it() {
    let fixture = Fixture::new();
    fixture
        .rule("observable", OBSERVABLE)
        .write("App/App.xcodeproj/project.pbxproj", "\t\t\t\tIPHONEOS_DEPLOYMENT_TARGET = 18.0;\n")
        .write("App/Model.swift", MODEL)
        .write("Scripts/Model.swift", MODEL)
        .write(
            "Packages/Old/Package.swift",
            "import PackageDescription\nlet package = Package(name: \"Old\", platforms: [.iOS(.v16), .macOS(.v14)])\n",
        )
        .write("Packages/Old/Sources/Old/Model.swift", MODEL)
        .write(
            "Packages/New/Package.swift",
            "import PackageDescription\nlet package = Package(name: \"New\", platforms: [.iOS(\"17.0\"), .macOS(.v14), .macCatalyst(.v17)])\n",
        )
        .write("Packages/New/Sources/New/Model.swift", MODEL)
        .write(
            "Packages/Watch/Package.swift",
            "import PackageDescription\nlet package = Package(name: \"Watch\", platforms: [.iOS(.v17), .watchOS(.v10)])\n",
        )
        .write("Packages/Watch/Sources/Watch/Model.swift", MODEL)
        .write("Packages/Any/Package.swift", "import PackageDescription\nlet package = Package(name: \"Any\")\n")
        .write("Packages/Any/Sources/Any/Model.swift", MODEL)
        .write(
            "Legacy/project.yml",
            "options:\n  deploymentTarget:\n    iOS: \"17.0\"\ntargets:\n  Legacy:\n    platform: [iOS]\n    deploymentTarget: \"16.1\"\n",
        )
        .write("Legacy/Sources/Model.swift", MODEL)
        .write(
            "Modern/project.yml",
            "options:\n  deploymentTarget:\n    iOS: \"17.0\"\n    macOS: \"14.0\"\n",
        )
        .write("Modern/Sources/Model.swift", MODEL)
        .write(
            "Lowered/Lowered.xcodeproj/project.pbxproj",
            "\t\t\t\tIPHONEOS_DEPLOYMENT_TARGET = 18.0;\n",
        )
        .write("Lowered/Config/Base.xcconfig", "IPHONEOS_DEPLOYMENT_TARGET = 16.0\n")
        .write("Lowered/Sources/Model.swift", MODEL)
        .write(
            "Tuist/Project.swift",
            "import ProjectDescription\nlet project = Project(name: \"T\", targets: [.target(name: \"T\", destinations: .iOS, deploymentTargets: .multiplatform(iOS: \"17.0\", macOS: \"14.0\"))])\n",
        )
        .write("Tuist/Sources/Model.swift", MODEL);
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 1, "{}{}", outcome.stdout, outcome.stderr);
    assert_eq!(
        outcome
            .findings_of("observable")
            .iter()
            .map(|line| line.split(':').next().unwrap_or(line))
            .collect::<Vec<_>>(),
        [
            "App/Model.swift",
            "Modern/Sources/Model.swift",
            "Packages/New/Sources/New/Model.swift",
            "Tuist/Sources/Model.swift",
        ],
        "{}",
        outcome.stdout
    );
}

#[test]
fn a_deployment_target_names_known_platforms_and_goes_with_a_check_of_each_file() {
    let fixture = Fixture::new();
    fixture
        .rule("observable", &OBSERVABLE.replace("macCatalyst", "catalyst"))
        .write("App/Model.swift", MODEL);
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 2, "{}", outcome.stderr);
    assert!(
        outcome.stderr.contains("unknown platform `catalyst`"),
        "{}",
        outcome.stderr
    );
    let fixture = Fixture::new();
    fixture
        .rule(
            "loose",
            "message = \"Keep features in folders.\"\ninclude = [\"*.swift\"]\ndeployment_target = { iOS = \"17\" }\n[files]\nallow = []\n[[example]]\nbad = [\"A.swift\"]\ngood = [\"Features/A.swift\"]\n",
        )
        .write("App/Model.swift", MODEL);
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 2, "{}", outcome.stderr);
    assert!(
        outcome
            .stderr
            .contains("`deployment_target` works only with a check that reads each file"),
        "{}",
        outcome.stderr
    );
    let fixture = Fixture::new();
    fixture
        .rule("observable", &OBSERVABLE.replace("\"17.0\"", "\"seventeen\""))
        .write("App/Model.swift", MODEL);
    let outcome = fixture.kotana(&["check"]);
    assert!(
        outcome
            .stderr
            .contains("`seventeen` in `deployment_target` is not a version"),
        "{}",
        outcome.stderr
    );
}

#[test]
fn depends_on_names_packages_and_goes_with_a_check_of_each_file() {
    let fixture = Fixture::new();
    fixture
        .rule(
            "loose",
            "message = \"Keep features in folders.\"\ninclude = [\"*.ts\"]\ndepends_on = \"react\"\n[files]\nallow = []\n[[example]]\nbad = [\"a.ts\"]\ngood = [\"features/a.ts\"]\n",
        )
        .write("a.ts", "export {};\n");
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 2, "{}", outcome.stderr);
    assert!(
        outcome
            .stderr
            .contains("`depends_on` works only with a check that reads each file"),
        "{}",
        outcome.stderr
    );
    let fixture = Fixture::new();
    fixture
        .rule(
            "observable",
            &OBSERVABLE.replace(
                "deployment_target = { iOS = \"17.0\", macOS = \"14\", macCatalyst = \"17\" }",
                "depends_on = [\"\"]",
            ),
        )
        .write("App/Model.swift", MODEL);
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 2, "{}", outcome.stderr);
    assert!(outcome.stderr.contains("an entry is empty"), "{}", outcome.stderr);
}

#[test]
fn a_source_file_named_like_a_manifest_is_source() {
    let fixture = Fixture::new();
    fixture
        .rule("observable", OBSERVABLE)
        .write(
            "App/App.xcodeproj/project.pbxproj",
            "\t\t\t\tIPHONEOS_DEPLOYMENT_TARGET = 18.0;\n\t\t\t\tSWIFT_TREAT_WARNINGS_AS_ERRORS = YES;\n",
        )
        .write(
            "App/Tracker/Project.swift",
            "struct Project: Hashable {\n    let name: String\n}\n",
        )
        .write("App/Tracker/Model.swift", MODEL)
        .write(
            "App/Shipping/Package.swift",
            "struct Package: Hashable {\n    let weight: Int\n}\n",
        )
        .write("App/Shipping/Model.swift", MODEL);
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 1, "{}{}", outcome.stdout, outcome.stderr);
    assert_eq!(
        outcome
            .findings_of("observable")
            .iter()
            .map(|line| line.split(':').next().unwrap_or(line))
            .collect::<Vec<_>>(),
        ["App/Shipping/Model.swift", "App/Tracker/Model.swift"],
        "{}",
        outcome.stdout
    );
    assert_eq!(
        outcome.findings_of("swift-warnings-are-errors"),
        Vec::<&str>::new(),
        "{}",
        outcome.stdout
    );
    assert!(!outcome.stderr.contains("not applied"), "{}", outcome.stderr);
}

#[test]
fn a_manifest_is_told_by_the_description_it_imports() {
    let fixture = Fixture::new();
    fixture
        .write(
            "Tuist/Project.swift",
            "import ProjectDescription\nimport ProjectDescriptionHelpers\n\nlet project = Project(name: \"T\", targets: [])\n",
        )
        .write(
            "Helped/Project.swift",
            "import ProjectDescriptionHelpers\n\nlet project = Project.app(name: \"H\")\n",
        )
        .write(
            "Set/Project.swift",
            "import ProjectDescription\n\nlet project = Project(name: \"S\", settings: .settings(base: [\"SWIFT_TREAT_WARNINGS_AS_ERRORS\": true]), targets: [])\n",
        )
        .write(
            "Old/Package.swift",
            "// swift-tools-version: 6.2\n@preconcurrency import PackageDescription\n\nlet package = Package(name: \"Old\", targets: [.target(name: \"Old\")])\n",
        );
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 1, "{}{}", outcome.stdout, outcome.stderr);
    assert_eq!(
        outcome
            .findings_of("swift-warnings-are-errors")
            .iter()
            .map(|line| line.split(':').next().unwrap_or(line))
            .collect::<Vec<_>>(),
        ["Helped/Project.swift", "Old/Package.swift", "Tuist/Project.swift"],
        "{}",
        outcome.stdout
    );
}

const SHELL_OPTIONS: &str = r##"
message = "Start every shell script with set -euo pipefail, so a failed command stops it."
include = ["scripts/*"]

[containing]
"scripts/*" = '\A#!.*\b(?:ba|z)?sh\b'

[required]
regex = '(?m)^set -euo pipefail$'

[[example]]
path = "scripts/build"
bad = "#!/bin/sh\ncargo build\n"
good = ["#!/bin/sh\nset -euo pipefail\ncargo build\n", "#!/usr/bin/env python3\nprint(1)\n"]
"##;

#[test]
fn containing_keeps_a_rule_to_the_files_that_hold_a_text() {
    let fixture = Fixture::new();
    fixture
        .rule("shell-options", SHELL_OPTIONS)
        .write("scripts/build", "#!/usr/bin/env bash\ncargo build\n")
        .write("scripts/test", "#!/bin/sh\nset -euo pipefail\ncargo test\n")
        .write("scripts/report", "#!/usr/bin/env python3\nprint(1)\n");
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 1, "{}{}", outcome.stdout, outcome.stderr);
    assert_eq!(
        outcome
            .findings_of("shell-options")
            .iter()
            .map(|line| line.split(':').next().unwrap_or(line))
            .collect::<Vec<_>>(),
        ["scripts/build"],
        "{}",
        outcome.stdout
    );
}

#[test]
fn containing_takes_globs_and_regexes_and_goes_with_a_check_of_each_file() {
    let fixture = Fixture::new();
    fixture
        .rule(
            "loose",
            "message = \"Keep features in folders.\"\ninclude = [\"*.swift\"]\n[containing]\n\"*.swift\" = 'import'\n[files]\nallow = []\n[[example]]\nbad = [\"A.swift\"]\ngood = [\"Features/A.swift\"]\n",
        )
        .write("App/Model.swift", MODEL);
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 2, "{}", outcome.stderr);
    assert!(
        outcome
            .stderr
            .contains("`containing` works only with a check that reads each file"),
        "{}",
        outcome.stderr
    );
    let fixture = Fixture::new();
    fixture
        .rule("shell-options", &SHELL_OPTIONS.replace("sh\\b'", "sh\\b('"))
        .write("scripts/build", "#!/bin/sh\n");
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(outcome.code, 2, "{}", outcome.stderr);
    assert!(outcome.stderr.contains("regex parse error"), "{}", outcome.stderr);
}

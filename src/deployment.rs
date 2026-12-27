use std::collections::BTreeMap;
use std::sync::LazyLock;

use anyhow::{Result, bail};
use regex::Regex;

use crate::source::Project;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(crate) enum Platform {
    Ios,
    MacOs,
    TvOs,
    WatchOs,
    VisionOs,
    MacCatalyst,
}

const PLATFORM_NAMES: &[(&str, Platform)] = &[
    ("iOS", Platform::Ios),
    ("macOS", Platform::MacOs),
    ("tvOS", Platform::TvOs),
    ("watchOS", Platform::WatchOs),
    ("visionOS", Platform::VisionOs),
    ("macCatalyst", Platform::MacCatalyst),
];

const BUILD_SETTING_PLATFORMS: &[(&str, Platform)] = &[
    ("IPHONEOS", Platform::Ios),
    ("MACOSX", Platform::MacOs),
    ("TVOS", Platform::TvOs),
    ("WATCHOS", Platform::WatchOs),
    ("XROS", Platform::VisionOs),
];

fn platform_named(name: &str) -> Option<Platform> {
    PLATFORM_NAMES
        .iter()
        .find(|(known, _)| *known == name)
        .map(|(_, platform)| *platform)
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(crate) struct Version(u32, u32, u32);

impl Version {
    fn parse(text: &str) -> Option<Version> {
        let mut parts = text.trim().split(['.', '_']);
        let major = parts.next()?.parse().ok()?;
        let minor = parts.next().map_or(Some(0), |part| part.parse().ok())?;
        let patch = parts.next().map_or(Some(0), |part| part.parse().ok())?;
        parts.next().is_none().then_some(Version(major, minor, patch))
    }
}

pub(crate) type Targets = BTreeMap<Platform, Version>;

pub(crate) fn compile_minimums(table: &BTreeMap<String, String>) -> Result<Targets> {
    if table.is_empty() {
        bail!("`deployment_target` needs at least one platform");
    }
    table
        .iter()
        .map(|(name, version)| {
            let Some(platform) = platform_named(name) else {
                bail!("unknown platform `{name}` in `deployment_target`; use iOS, macOS, tvOS, watchOS, visionOS or macCatalyst");
            };
            let Some(version) = Version::parse(version) else {
                bail!("`{version}` in `deployment_target` is not a version such as \"17.0\"");
            };
            Ok((platform, version))
        })
        .collect()
}

pub(crate) fn meets(declared: &Targets, minimums: &Targets) -> bool {
    !declared.is_empty()
        && declared
            .iter()
            .all(|(platform, version)| minimums.get(platform).is_some_and(|minimum| version >= minimum))
}

pub(crate) fn short_of(declared: Option<&Targets>, minimums: &Targets) -> Vec<String> {
    declared
        .into_iter()
        .flatten()
        .filter(|(platform, version)| minimums.get(platform).is_none_or(|minimum| *version < minimum))
        .map(|(platform, version)| {
            let name = PLATFORM_NAMES
                .iter()
                .find(|(_, known)| known == platform)
                .map_or("", |(name, _)| name);
            format!("{name} {}.{}", version.0, version.1)
        })
        .collect()
}

pub(crate) struct DeploymentTargets {
    by_directory: BTreeMap<String, Targets>,
}

impl DeploymentTargets {
    pub(crate) fn read(project: &Project, paths: &[String]) -> DeploymentTargets {
        let manifests = manifests(project, paths);
        let mut by_directory: BTreeMap<String, Targets> = manifests
            .iter()
            .filter_map(Manifest::directory)
            .map(|directory| (directory, Targets::new()))
            .collect();
        for manifest in &manifests {
            let Some(directory) = nearest(&by_directory, &manifest.path).map(str::to_string) else {
                continue;
            };
            let targets = by_directory.entry(directory).or_default();
            for (platform, version) in declared_in(manifest.kind, &manifest.text) {
                targets
                    .entry(platform)
                    .and_modify(|lowest| *lowest = (*lowest).min(version))
                    .or_insert(version);
            }
        }
        DeploymentTargets { by_directory }
    }

    pub(crate) fn directory_of(&self, path: &str) -> &str {
        nearest(&self.by_directory, path).unwrap_or_default()
    }

    pub(crate) fn of(&self, path: &str) -> Option<&Targets> {
        nearest(&self.by_directory, path).and_then(|directory| self.by_directory.get(directory))
    }
}

pub(crate) fn nearest<'map, Value>(by_directory: &'map BTreeMap<String, Value>, path: &str) -> Option<&'map str> {
    let mut directory = path;
    while let Some(slash) = directory.rfind('/') {
        directory = &directory[..slash];
        if let Some((key, _)) = by_directory.get_key_value(directory) {
            return Some(key);
        }
    }
    by_directory.get_key_value("").map(|(key, _)| key.as_str())
}

#[derive(Clone, Copy)]
enum ManifestKind {
    BuildSettings,
    SwiftManifest,
    XcodeGen,
}

fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn parent(path: &str) -> &str {
    path.rfind('/').map_or("", |slash| &path[..slash])
}

fn project_directory(path: &str) -> Option<String> {
    let name = file_name(path);
    if name == "project.pbxproj" && parent(path).ends_with(".xcodeproj") {
        return Some(parent(parent(path)).to_string());
    }
    (name == "project.yml" || described_by(name).is_some()).then(|| parent(path).to_string())
}

fn manifest_kind(path: &str) -> Option<ManifestKind> {
    let name = file_name(path);
    if name == "project.pbxproj" || name.ends_with(".xcconfig") {
        Some(ManifestKind::BuildSettings)
    } else if name == "project.yml" {
        Some(ManifestKind::XcodeGen)
    } else if described_by(name).is_some() {
        Some(ManifestKind::SwiftManifest)
    } else {
        None
    }
}

const PACKAGE_DESCRIPTION: &str = "PackageDescription";
const PROJECT_DESCRIPTION: &str = "ProjectDescription";

fn described_by(name: &str) -> Option<&'static str> {
    if name == "Package.swift" || (name.starts_with("Package@swift-") && name.ends_with(".swift")) {
        Some(PACKAGE_DESCRIPTION)
    } else if name == "Project.swift" {
        Some(PROJECT_DESCRIPTION)
    } else {
        None
    }
}

static DESCRIPTION_IMPORT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^[ \t]*(?:@\w+[ \t]+)*import[ \t]+(PackageDescription|ProjectDescription)").expect("static regex")
});

fn imports_description(text: &str, description: &str) -> bool {
    DESCRIPTION_IMPORT
        .captures_iter(text)
        .any(|capture| &capture[1] == description)
}

pub(crate) struct Manifest {
    pub path: String,
    kind: ManifestKind,
    text: String,
}

impl Manifest {
    pub(crate) fn directory(&self) -> Option<String> {
        project_directory(&self.path)
    }

    pub(crate) fn describes_a_package(&self) -> bool {
        described_by(file_name(&self.path)) == Some(PACKAGE_DESCRIPTION)
    }
}

pub(crate) fn manifests(project: &Project, paths: &[String]) -> Vec<Manifest> {
    paths
        .iter()
        .filter_map(|path| {
            let kind = manifest_kind(path)?;
            let text = std::fs::read_to_string(project.root.join(path)).ok()?;
            let named_like_one = described_by(file_name(path));
            named_like_one
                .is_none_or(|description| imports_description(&text, description))
                .then(|| Manifest {
                    path: path.clone(),
                    kind,
                    text,
                })
        })
        .collect()
}

static BUILD_SETTING: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"\b(IPHONEOS|MACOSX|TVOS|WATCHOS|XROS)_DEPLOYMENT_TARGET(\[[^\]\n]*\])*"?\s*[=:]\s*"?([0-9][0-9.]*)"#)
        .expect("static regex")
});
static SWIFTPM_PLATFORM: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"\.(iOS|macOS|tvOS|watchOS|visionOS|macCatalyst)\(\s*\.v([0-9]+(?:_[0-9]+)*)\s*\)"#)
        .expect("static regex")
});
static NAMED_PLATFORM: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"\b(iOS|macOS|tvOS|watchOS|visionOS|macCatalyst)\s*[:(]\s*"([0-9][0-9.]*)""#).expect("static regex")
});
static XCODEGEN_PLATFORM: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^\s*platform:\s*\[?\s*([A-Za-z, ]+?)\s*\]?\s*$"#).expect("static regex"));
static XCODEGEN_TARGET: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^\s*deploymentTarget:\s*"?([0-9][0-9.]*)"?\s*$"#).expect("static regex"));
static XCODEGEN_NAMED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^\s*(iOS|macOS|tvOS|watchOS|visionOS):\s*"?([0-9][0-9.]*)"?\s*$"#).expect("static regex")
});

fn declared_in(kind: ManifestKind, text: &str) -> Vec<(Platform, Version)> {
    match kind {
        ManifestKind::BuildSettings => build_settings(text),
        ManifestKind::SwiftManifest => SWIFTPM_PLATFORM
            .captures_iter(text)
            .chain(NAMED_PLATFORM.captures_iter(text))
            .filter_map(|capture| Some((platform_named(&capture[1])?, Version::parse(&capture[2])?)))
            .collect(),
        ManifestKind::XcodeGen => {
            let mut declared = build_settings(text);
            let mut platforms: Vec<Platform> = Vec::new();
            for line in text.lines() {
                if let Some(capture) = XCODEGEN_PLATFORM.captures(line) {
                    platforms = capture[1]
                        .split(',')
                        .filter_map(|name| platform_named(name.trim()))
                        .collect();
                } else if let Some(capture) = XCODEGEN_TARGET.captures(line) {
                    if let Some(version) = Version::parse(&capture[1]) {
                        declared.extend(platforms.iter().map(|platform| (*platform, version)));
                    }
                } else if let Some(capture) = XCODEGEN_NAMED.captures(line)
                    && let (Some(platform), Some(version)) = (platform_named(&capture[1]), Version::parse(&capture[2]))
                {
                    declared.push((platform, version));
                }
            }
            declared
        }
    }
}

fn build_settings(text: &str) -> Vec<(Platform, Version)> {
    BUILD_SETTING
        .captures_iter(text)
        .filter_map(|capture| {
            let platform = BUILD_SETTING_PLATFORMS
                .iter()
                .find(|(prefix, _)| *prefix == &capture[1])
                .map(|(_, platform)| *platform)?;
            Some((platform, Version::parse(&capture[3])?))
        })
        .collect()
}

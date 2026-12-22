#![allow(dead_code, reason = "each test file uses a different part of the fixture")]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

pub(crate) static NEXT_FIXTURE: AtomicUsize = AtomicUsize::new(0);

pub(crate) struct Fixture {
    pub(crate) root: PathBuf,
}

impl Fixture {
    pub(crate) fn new() -> Fixture {
        let number = NEXT_FIXTURE.fetch_add(1, Ordering::SeqCst);
        let root = std::env::temp_dir().join(format!("kotana-test-{}-{number}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join(".kotana/rules")).expect("fixture directory is writable");
        Fixture { root }
    }

    pub(crate) fn write(&self, path: &str, text: &str) -> &Fixture {
        let target = self.root.join(path);
        std::fs::create_dir_all(target.parent().expect("a file has a parent")).expect("parent is creatable");
        std::fs::write(target, text).expect("fixture file is writable");
        self
    }

    pub(crate) fn rule(&self, id: &str, text: &str) -> &Fixture {
        self.write(&format!(".kotana/rules/{id}.toml"), text)
    }

    pub(crate) fn kotana(&self, arguments: &[&str]) -> Outcome {
        run_in(&self.root, arguments)
    }

    pub(crate) fn git(&self, arguments: &[&str]) {
        let status = Command::new("git")
            .arg("-C")
            .arg(&self.root)
            .args(["-c", "user.name=kotana", "-c", "user.email=kotana@example.com"])
            .args(arguments)
            .output()
            .expect("git runs");
        assert!(
            status.status.success(),
            "git {arguments:?} failed: {}",
            String::from_utf8_lossy(&status.stderr)
        );
    }
}

pub(crate) struct Outcome {
    pub(crate) code: i32,
    pub(crate) stdout: String,
    pub(crate) stderr: String,
}

impl Outcome {
    pub(crate) fn findings_of(&self, rule: &str) -> Vec<&str> {
        let tag = format!(" [{rule}] ");
        self.stdout.lines().filter(|line| line.contains(&tag)).collect()
    }
}

pub(crate) fn run_in(directory: &Path, arguments: &[&str]) -> Outcome {
    let output = Command::new(env!("CARGO_BIN_EXE_kotana"))
        .current_dir(directory)
        .args(arguments)
        .output()
        .expect("kotana runs");
    Outcome {
        code: output.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&output.stdout).to_string(),
        stderr: String::from_utf8_lossy(&output.stderr).to_string(),
    }
}

pub(crate) const VAGUE_NAMES: &str = r#"
message = "Name the mechanism."
[names]
deny = ["manager", "utils"]
roles = ["type", "module", "file"]
[[example]]
lang = "rust"
bad = "struct SessionManager;"
good = "struct SessionStore;"
"#;

pub(crate) fn write_crate(fixture: &Fixture, directory: &str, name: &str, extra: &str) {
    fixture
        .write(
            &format!("{directory}/Cargo.toml"),
            &format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n{extra}"),
        )
        .write(&format!("{directory}/src/lib.rs"), "");
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

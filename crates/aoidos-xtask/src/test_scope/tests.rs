use std::fs;
use std::io;
use std::path::Path;
use std::process::{Command, Output};

use crate::metadata::WorkspaceMetadata;
use crate::paths::Project;
use crate::tools::Staging;

use super::{collect_changed_paths, plan_for_paths};

struct TempDir(Staging);

impl TempDir {
    fn new() -> io::Result<Self> {
        Ok(Self(Staging::create(
            &std::env::temp_dir(),
            "aoidos-xtask-scope",
        )?))
    }

    fn path(&self) -> &Path {
        self.0.path()
    }

    fn project(&self) -> io::Result<Project> {
        Ok(Project::from_root(self.path().canonicalize()?))
    }

    fn write(&self, relative: &str, contents: &str) -> io::Result<()> {
        let path = self.path().join(relative);
        let parent = path
            .parent()
            .ok_or_else(|| io::Error::other("fixture file has no parent"))?;
        fs::create_dir_all(parent)?;
        fs::write(path, contents)
    }

    fn git(&self, args: &[&str]) -> io::Result<Output> {
        Command::new("git")
            .args(["-c", "commit.gpgsign=false"])
            .args(args)
            .current_dir(self.path())
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_INDEX_FILE")
            .env_remove("GIT_OBJECT_DIRECTORY")
            .env_remove("GIT_ALTERNATE_OBJECT_DIRECTORIES")
            .env_remove("GIT_COMMON_DIR")
            .env_remove("GIT_PREFIX")
            .output()
    }

    fn init_git(&self, files: &[&str]) -> io::Result<()> {
        self.git_ok(&["init", "--quiet", "--template="])?;
        fs::create_dir(self.path().join(".empty-hooks"))?;
        self.git_ok(&["config", "core.hooksPath", ".empty-hooks"])?;
        self.git_ok(&["config", "user.email", "xtask@example.invalid"])?;
        self.git_ok(&["config", "user.name", "xtask fixture"])?;
        if files.is_empty() {
            Ok(())
        } else {
            let mut add = vec!["add"];
            add.extend(files.iter().copied());
            self.git_ok(&add)?;
            self.git_ok(&["commit", "--quiet", "-m", "fixture base"])
        }
    }

    fn git_ok(&self, args: &[&str]) -> io::Result<()> {
        let output = self.git(args)?;
        if output.status.success() {
            Ok(())
        } else {
            Err(io::Error::other(format!(
                "git {args:?} failed: {}",
                String::from_utf8_lossy(&output.stderr)
            )))
        }
    }
}

fn cargo_package(name: &str, extra: &str) -> String {
    format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n{extra}")
}

#[test]
fn git_changes_feed_cargo_reverse_dependency_plan() -> Result<(), Box<dyn std::error::Error>> {
    let fixture = TempDir::new()?;
    fixture.write(
        "Cargo.toml",
        "[workspace]\nmembers = [\"crates/base\", \"crates/app\"]\nresolver = \"3\"\n",
    )?;
    fixture.write("crates/base/Cargo.toml", &cargo_package("base", ""))?;
    fixture.write("crates/base/src/lib.rs", "pub fn value() -> u8 { 1 }\n")?;
    fixture.write(
        "crates/app/Cargo.toml",
        &cargo_package("app", "[dependencies]\nbase = { path = \"../base\" }\n"),
    )?;
    fixture.write(
        "crates/app/src/lib.rs",
        "pub fn app() -> u8 { base::value() }\n",
    )?;
    fixture.init_git(&["Cargo.toml", "crates"])?;

    fixture.write("crates/base/src/lib.rs", "pub fn value() -> u8 { 2 }\n")?;
    fixture.write("README.md", "fixture docs\n")?;
    let project = fixture.project()?;
    let changed = collect_changed_paths(&project, None)?;
    assert_eq!(changed, ["README.md", "crates/base/src/lib.rs"]);

    let metadata = WorkspaceMetadata::load_no_deps(&project)?;
    let plan = plan_for_paths(&changed, &metadata, project.root());
    assert!(!plan.docs_only);
    assert!(!plan.full_scope);
    assert_eq!(
        plan.packages,
        ["app", "base"].into_iter().map(str::to_owned).collect()
    );
    Ok(())
}

#[test]
fn git_change_collection_reports_removed_and_added_rename_paths()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = TempDir::new()?;
    fixture.write(
        "Cargo.toml",
        "[workspace]\nmembers = []\nresolver = \"3\"\n",
    )?;
    fixture.write("old.rs", "fn old() {}\n")?;
    fixture.init_git(&["Cargo.toml", "old.rs"])?;
    fs::rename(fixture.path().join("old.rs"), fixture.path().join("new.md"))?;

    let changed = collect_changed_paths(&fixture.project()?, None)?;
    assert_eq!(changed, ["new.md", "old.rs"]);
    Ok(())
}

#[test]
fn invalid_git_base_is_reported_instead_of_planning_empty_scope()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = TempDir::new()?;
    fixture.init_git(&[])?;
    let error = collect_changed_paths(&fixture.project()?, Some("missing-base"))
        .err()
        .ok_or_else(|| io::Error::other("invalid Git base must fail"))?
        .to_string();
    assert!(error.contains("missing-base"), "actual error: {error}");
    Ok(())
}

#[test]
fn external_cargo_target_under_githooks_selects_own_package_and_hook_build()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = TempDir::new()?;
    fixture.write(
        "Cargo.toml",
        "[workspace]\nmembers = [\"crates/xtask\"]\nresolver = \"3\"\n",
    )?;
    fixture.write(
        "crates/xtask/Cargo.toml",
        &cargo_package(
            "xtask",
            "[[bin]]\nname = \"pre-commit\"\npath = \"../../.githooks/hooks.rs\"\n",
        ),
    )?;
    fixture.write(".githooks/hooks.rs", "fn main() { println!(\"hook\"); }\n")?;
    fixture.init_git(&["Cargo.toml", "crates", ".githooks"])?;
    fixture.write(
        ".githooks/hooks.rs",
        "fn main() { println!(\"updated\"); }\n",
    )?;

    let project = fixture.project()?;
    let changed = collect_changed_paths(&project, None)?;
    let metadata = WorkspaceMetadata::load_no_deps(&project)?;
    let plan = plan_for_paths(&changed, &metadata, project.root());
    assert!(!plan.full_scope);
    assert!(plan.hooks);
    assert_eq!(
        plan.packages,
        ["xtask"].into_iter().map(str::to_owned).collect()
    );
    Ok(())
}

#[test]
fn external_cargo_target_with_parent_components_maps_to_member()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = TempDir::new()?;
    fixture.write(
        "Cargo.toml",
        "[workspace]\nmembers = [\"crates/entry\"]\nresolver = \"3\"\n",
    )?;
    fixture.write(
        "crates/entry/Cargo.toml",
        &cargo_package(
            "entry",
            "[[bin]]\nname = \"entry\"\npath = \"../../external/lib.rs\"\n",
        ),
    )?;
    fixture.write("external/lib.rs", "fn main() {}\n")?;
    let project = fixture.project()?;
    let metadata = WorkspaceMetadata::load_no_deps(&project)?;
    let plan = plan_for_paths(&["external/lib.rs".to_owned()], &metadata, project.root());
    assert!(!plan.full_scope);
    assert_eq!(
        plan.packages,
        ["entry"].into_iter().map(str::to_owned).collect()
    );
    Ok(())
}

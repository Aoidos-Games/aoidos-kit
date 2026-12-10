//! 按变更路径与 Cargo 反向依赖闭包计算最小测试与验证范围。

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::Path;

use aoidos_platform::display_portable_path;

use crate::metadata::WorkspaceMetadata;
use crate::paths::Project;
use crate::{Result, command, hooks, layering};

/// 根据变更路径集合计算出的增量验证计划。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ChangePlan {
    pub(crate) full_scope: bool,
    pub(crate) docs_only: bool,
    pub(crate) hooks: bool,
    pub(crate) packages: BTreeSet<String>,
}

pub(crate) fn print_plan(project: &Project, base: Option<&str>) -> Result {
    let changed = collect_changed_paths(project, base)?;
    let metadata = WorkspaceMetadata::load_no_deps(project)?;
    let plan = plan_for_paths(&changed, &metadata, project.root());
    println!(
        "changed_files={}\nfull_scope={}\ndocs_only={}\nhooks={}\npackages={}",
        changed.len(),
        plan.full_scope,
        plan.docs_only,
        plan.hooks,
        plan.packages.iter().cloned().collect::<Vec<_>>().join(",")
    );
    Ok(())
}

pub(crate) fn verify_changed(project: &Project, base: Option<&str>) -> Result {
    let changed = collect_changed_paths(project, base)?;
    if changed.is_empty() {
        println!("当前工作树相对基线无变更，跳过增量验证。");
        return Ok(());
    }
    let metadata = WorkspaceMetadata::load_no_deps(project)?;
    let plan = plan_for_paths(&changed, &metadata, project.root());
    if plan.docs_only {
        println!("仅检测到 Markdown / LICENSE 文档变更，跳过 Rust 编译与测试。");
        return Ok(());
    }

    command::run(project.cargo().args(["fmt", "--all", "--", "--check"]))?;
    layering::check(project)?;

    let mut clippy = project.cargo();
    clippy.arg("clippy");
    let mut test = project.cargo();
    test.arg("test");

    if plan.full_scope {
        clippy.arg("--workspace");
        test.arg("--workspace");
    } else {
        for pkg in &plan.packages {
            clippy.args(["-p", pkg]);
            test.args(["-p", pkg]);
        }
    }
    clippy.args(["--all-targets", "--", "-D", "warnings"]);

    if plan.full_scope || !plan.packages.is_empty() {
        command::run(&mut clippy)?;
        command::run(&mut test)?;
    }
    if plan.full_scope || plan.hooks {
        hooks::check_build(project)?;
    }
    Ok(())
}

fn collect_changed_paths(project: &Project, base: Option<&str>) -> Result<Vec<String>> {
    let mut paths = BTreeSet::new();
    let reference = base.unwrap_or("HEAD");
    if let Ok(output) =
        command::output(
            project
                .command("git")
                .args(["diff", "--name-only", reference]),
        )
    {
        for line in String::from_utf8_lossy(&output.stdout).lines() {
            let trimmed = line.trim();
            if !trimmed.is_empty() {
                paths.insert(trimmed.to_owned());
            }
        }
    }
    if let Ok(output) =
        command::output(
            project
                .command("git")
                .args(["ls-files", "--others", "--exclude-standard"]),
        )
    {
        for line in String::from_utf8_lossy(&output.stdout).lines() {
            let trimmed = line.trim();
            if !trimmed.is_empty() {
                paths.insert(trimmed.to_owned());
            }
        }
    }
    Ok(paths.into_iter().collect())
}

/// 纯函数：由变更相对路径与 workspace 元数据计算反向依赖闭包。
pub(crate) fn plan_for_paths(
    changed_paths: &[String],
    metadata: &WorkspaceMetadata,
    root: &Path,
) -> ChangePlan {
    let mut plan = ChangePlan {
        full_scope: false,
        docs_only: !changed_paths.is_empty(),
        hooks: false,
        packages: BTreeSet::new(),
    };

    let member_prefixes: Vec<(&str, String)> = metadata
        .packages
        .iter()
        .filter_map(|pkg| {
            let rel = pkg.directory.strip_prefix(root).ok()?;
            Some((pkg.name.as_str(), display_portable_path(rel)))
        })
        .collect();

    let mut reverse_deps: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for pkg in &metadata.packages {
        for dep in &pkg.dependencies {
            if metadata.packages.iter().any(|m| m.name == dep.name) {
                reverse_deps
                    .entry(dep.name.as_str())
                    .or_default()
                    .push(pkg.name.as_str());
            }
        }
    }

    let mut direct_packages = VecDeque::new();
    for raw in changed_paths {
        let normalized = raw.replace('\\', "/");
        if normalized.ends_with(".md") || normalized == "LICENSE" {
            continue;
        }
        plan.docs_only = false;

        if normalized.starts_with(".githooks/") {
            plan.hooks = true;
            continue;
        }
        if matches!(
            normalized.as_str(),
            "Cargo.toml"
                | "Cargo.lock"
                | "rust-toolchain.toml"
                | "deny.toml"
                | ".cargo/config.toml"
        ) || normalized.starts_with(".github/")
        {
            plan.full_scope = true;
            continue;
        }
        if let Some((name, _)) = member_prefixes.iter().find(|(_, prefix)| {
            normalized == *prefix || normalized.starts_with(&format!("{prefix}/"))
        }) {
            if *name == "xtask" {
                plan.hooks = true;
            }
            direct_packages.push_back(*name);
        } else {
            plan.full_scope = true;
        }
    }

    if plan.full_scope {
        for pkg in &metadata.packages {
            plan.packages.insert(pkg.name.clone());
        }
        return plan;
    }

    while let Some(pkg) = direct_packages.pop_front() {
        if plan.packages.insert(pkg.to_owned())
            && let Some(dependents) = reverse_deps.get(pkg)
        {
            for &dependent in dependents {
                direct_packages.push_back(dependent);
            }
        }
    }
    plan
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::plan_for_paths;
    use crate::metadata::{DeclaredDependency, WorkspaceMetadata, WorkspacePackage};

    fn sample_metadata() -> WorkspaceMetadata {
        WorkspaceMetadata {
            packages: vec![
                WorkspacePackage {
                    id: "platform#0.1.0".to_owned(),
                    name: "aoidos-platform".to_owned(),
                    manifest_path: PathBuf::from("/repo/crates/aoidos-platform/Cargo.toml"),
                    directory: PathBuf::from("/repo/crates/aoidos-platform"),
                    dependencies: Vec::new(),
                },
                WorkspacePackage {
                    id: "foundation#0.1.0".to_owned(),
                    name: "aoidos-foundation".to_owned(),
                    manifest_path: PathBuf::from("/repo/crates/aoidos-foundation/Cargo.toml"),
                    directory: PathBuf::from("/repo/crates/aoidos-foundation"),
                    dependencies: Vec::new(),
                },
                WorkspacePackage {
                    id: "xtask#0.1.0".to_owned(),
                    name: "xtask".to_owned(),
                    manifest_path: PathBuf::from("/repo/crates/xtask/Cargo.toml"),
                    directory: PathBuf::from("/repo/crates/xtask"),
                    dependencies: vec![DeclaredDependency {
                        name: "aoidos-platform".to_owned(),
                        path: Some(PathBuf::from("/repo/crates/aoidos-platform")),
                        kind: None,
                        optional: false,
                        target: None,
                        rename: None,
                    }],
                },
            ],
        }
    }

    #[test]
    fn docs_only_change_skips_rust_tests() {
        let plan = plan_for_paths(
            &["README.md".to_owned(), "ai-docs/task-index.md".to_owned()],
            &sample_metadata(),
            Path::new("/repo"),
        );
        assert!(plan.docs_only);
        assert!(!plan.full_scope);
        assert!(plan.packages.is_empty());
    }

    #[test]
    fn platform_change_expands_to_reverse_dependent_xtask() {
        let plan = plan_for_paths(
            &["crates/aoidos-platform/src/path.rs".to_owned()],
            &sample_metadata(),
            Path::new("/repo"),
        );
        assert!(!plan.docs_only);
        assert!(!plan.full_scope);
        assert!(plan.packages.contains("aoidos-platform"));
        assert!(plan.packages.contains("xtask"));
        assert!(!plan.packages.contains("aoidos-foundation"));
    }

    #[test]
    fn root_manifest_change_triggers_full_scope() {
        let plan = plan_for_paths(
            &["Cargo.toml".to_owned()],
            &sample_metadata(),
            Path::new("/repo"),
        );
        assert!(plan.full_scope);
        assert_eq!(plan.packages.len(), 3);
    }
}

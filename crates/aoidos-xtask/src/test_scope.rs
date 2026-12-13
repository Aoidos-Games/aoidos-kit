//! 按变更路径与 Cargo 反向依赖闭包计算最小测试与验证范围。

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};

use aoidos_platform::display_portable_path;

use crate::layering::LayeringPolicy;
use crate::metadata::WorkspaceMetadata;
use crate::paths::{Project, normalize_path};
use crate::{Result, command, hooks, layering, run_clippy, run_format};

/// 根据变更路径集合计算出的增量验证计划。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangePlan {
    /// 是否回退全工作区范围。
    pub full_scope: bool,
    /// 是否仅包含 Markdown / `LICENSE` 纯文档变更。
    pub docs_only: bool,
    /// 是否需要复核 Git hook 编译。
    pub hooks: bool,
    /// 直接受影响及其反向依赖闭包内的 workspace 包名集合。
    pub packages: BTreeSet<String>,
}

/// 打印当前工作树（或相对 `base`）的增量验证计划。
///
/// # Errors
/// Git 变更收集或 `cargo metadata` 加载失败时返回错误。
pub fn print_plan(project: &Project, base: Option<&str>) -> Result {
    let changed = collect_changed_paths(project, base)?;
    let metadata = WorkspaceMetadata::load_no_deps(project)?;
    let plan = plan_for_checkout(&changed, &metadata, project.root());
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

/// 对当前工作树变更依次执行增量格式、分层检查、受影响包 Clippy / 测试与 Git hook 构建检查。
///
/// # Errors
/// 任一检查失败时返回错误。
pub fn verify_changed(
    project: &Project,
    base: Option<&str>,
    policy: &LayeringPolicy,
    xtask_package: &str,
    hook_binary: &str,
) -> Result {
    let changed = collect_changed_paths(project, base)?;
    if changed.is_empty() {
        println!("当前工作树相对基线无变更，跳过增量验证。");
        return Ok(());
    }
    let metadata = WorkspaceMetadata::load_no_deps(project)?;
    let plan = plan_for_checkout(&changed, &metadata, project.root());
    if plan.docs_only {
        println!("仅检测到 Markdown / LICENSE 文档变更，跳过 Rust 编译与测试。");
        return Ok(());
    }

    run_format(project, true)?;
    layering::check(project, policy)?;

    let selected: Vec<String> = if plan.full_scope {
        Vec::new()
    } else {
        plan.packages.iter().cloned().collect()
    };

    if plan.full_scope || !selected.is_empty() {
        run_clippy(project, &selected, false)?;
        let mut test = project.cargo();
        test.arg("test");
        if plan.full_scope {
            test.arg("--workspace");
        } else {
            for pkg in &selected {
                test.args(["-p", pkg]);
            }
        }
        command::run(&mut test)?;
    }
    if plan.full_scope || plan.hooks {
        hooks::check_build(project, xtask_package, hook_binary, false)?;
    }
    Ok(())
}

/// 通过 `git diff` 与未跟踪文件收集当前工作区变更路径。
///
/// # Errors
/// Git 命令失败、基线无法解析或变更路径无法解码为 UTF-8 时返回错误。
pub fn collect_changed_paths(project: &Project, base: Option<&str>) -> Result<Vec<String>> {
    let reference = format!("{}^{{tree}}", base.unwrap_or("HEAD"));
    let tree = command::output(project.command("git").args([
        "rev-parse",
        "--verify",
        "--end-of-options",
        &reference,
    ]))?;
    let tree = std::str::from_utf8(&tree.stdout)?.trim_end();
    // 改名按删除和新增报告，避免只看 Rust 文件改名后的 Markdown 路径。
    let tracked = command::output(project.command("git").args([
        "diff",
        "--no-ext-diff",
        "--name-only",
        "-z",
        "--no-renames",
        "--end-of-options",
        tree,
        "--",
    ]))?;
    let untracked = command::output(project.command("git").args([
        "ls-files",
        "--others",
        "--exclude-standard",
        "-z",
        "--",
    ]))?;

    let mut paths = BTreeSet::new();
    for output in [tracked.stdout, untracked.stdout] {
        if !output.is_empty() && !output.ends_with(&[0]) {
            return Err("Git 变更路径列表缺少 NUL 结束符".into());
        }
        paths.extend(
            std::str::from_utf8(&output)?
                .split_terminator('\0')
                .map(str::to_owned),
        );
    }
    Ok(paths.into_iter().collect())
}

/// 纯函数：由 Git 相对路径与 workspace 元数据计算反向依赖闭包。
///
/// Git 使用 `/` 分隔路径，Unix 文件名中的反斜杠保留字面含义。
/// 依赖路径在此入口按字面规范化，不访问文件系统。
pub fn plan_for_paths(
    changed_paths: &[String],
    metadata: &WorkspaceMetadata,
    root: &Path,
) -> ChangePlan {
    plan_with_package_paths(changed_paths, metadata, root, |declared, member| {
        scope_path(declared) == scope_path(member)
    })
}

fn plan_for_checkout(
    changed_paths: &[String],
    metadata: &WorkspaceMetadata,
    root: &Path,
) -> ChangePlan {
    plan_with_package_paths(changed_paths, metadata, root, |declared, member| {
        if declared == member {
            return true;
        }
        match (declared.canonicalize(), member.canonicalize()) {
            (Ok(declared), Ok(member)) => declared == member,
            // 无法确认实际目录时，同名依赖仍纳入检查。
            _ => true,
        }
    })
}

// Windows canonicalize 返回扩展路径，Cargo 常返回普通盘符或 UNC 路径。
// 仅统一选包比较使用的前缀，不修改传给文件系统的路径。
fn scope_path(path: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        use std::path::{Component, Prefix};
        let mut parts = path.components();
        if let Some(Component::Prefix(prefix)) = parts.next() {
            let mut plain = match prefix.kind() {
                Prefix::VerbatimDisk(letter) => PathBuf::from(format!("{}:\\", char::from(letter))),
                Prefix::VerbatimUNC(server, share) => PathBuf::from(r"\\").join(server).join(share),
                _ => return normalize_path(path),
            };
            for part in parts {
                if part != Component::RootDir {
                    plain.push(part.as_os_str());
                }
            }
            return normalize_path(&plain);
        }
    }
    normalize_path(path)
}

fn plan_with_package_paths(
    changed_paths: &[String],
    metadata: &WorkspaceMetadata,
    root: &Path,
    same_package_path: impl Fn(&Path, &Path) -> bool,
) -> ChangePlan {
    let mut plan = ChangePlan {
        full_scope: false,
        docs_only: !changed_paths.is_empty(),
        hooks: false,
        packages: BTreeSet::new(),
    };

    let root = scope_path(root);
    let member_prefixes: Vec<(&str, String)> = metadata
        .packages
        .iter()
        .filter_map(|pkg| {
            let directory = scope_path(&pkg.directory);
            let rel = directory.strip_prefix(&root).ok()?;
            Some((pkg.name.as_str(), display_portable_path(rel)))
        })
        .collect();

    // Cargo target 入口可以通过 `path = "../../.githooks/hooks.rs"` 等方式位于包目录之外。
    // 这些文件仍属于声明它们的 workspace 包，按规范化后的 target 源路径精确归属。
    let mut target_files: BTreeMap<String, Vec<&str>> = BTreeMap::new();
    for package in &metadata.packages {
        for target in &package.targets {
            if let Ok(relative) = scope_path(target).strip_prefix(&root) {
                target_files
                    .entry(display_portable_path(relative))
                    .or_default()
                    .push(&package.name);
            }
        }
    }

    let member_dirs: BTreeMap<_, _> = metadata
        .packages
        .iter()
        .map(|pkg| (pkg.name.as_str(), pkg.directory.as_path()))
        .collect();
    let mut reverse_deps: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for pkg in &metadata.packages {
        for dep in &pkg.dependencies {
            if member_dirs.get(dep.name.as_str()).is_some_and(|directory| {
                // 无声明路径的同名依赖可能由 Cargo patch 指向工作区，仍纳入检查。
                dep.path
                    .as_deref()
                    .is_none_or(|path| same_package_path(path, directory))
            }) {
                reverse_deps
                    .entry(dep.name.as_str())
                    .or_default()
                    .push(pkg.name.as_str());
            }
        }
    }

    let mut direct_packages = VecDeque::new();
    for changed_path in changed_paths {
        let changed_path = changed_path.as_str();
        if changed_path.ends_with(".md") || changed_path == "LICENSE" {
            continue;
        }
        plan.docs_only = false;

        let owners = target_files.get(changed_path);
        if let Some(names) = owners {
            direct_packages.extend(names.iter().copied());
        }
        if changed_path.starts_with(".githooks/") {
            plan.hooks = true;
            continue;
        }
        if matches!(
            changed_path,
            "Cargo.toml"
                | "Cargo.lock"
                | "rust-toolchain.toml"
                | "deny.toml"
                | ".cargo/config.toml"
        ) || changed_path.starts_with(".github/")
        {
            plan.full_scope = true;
            continue;
        }
        if let Some((name, _)) = member_prefixes.iter().find(|(_, prefix)| {
            changed_path == *prefix || changed_path.starts_with(&format!("{prefix}/"))
        }) {
            if *name == "xtask" {
                plan.hooks = true;
            }
            direct_packages.push_back(*name);
        } else if owners.is_none() {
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

    #[cfg(windows)]
    #[test]
    fn scope_matches_windows_extended_and_cargo_paths() {
        for (extended, ordinary) in [
            (r"\\?\C:\repo", r"C:\repo"),
            (r"\\?\UNC\server\share\repo", r"\\server\share\repo"),
        ] {
            let mut metadata = sample_metadata();
            metadata.packages.truncate(1);
            let package = &mut metadata.packages[0];
            package.directory = Path::new(ordinary).join("crates/base");
            package
                .targets
                .push(Path::new(ordinary).join("tools/entry.rs"));
            for changed in ["crates/base/src/lib.rs", "tools/entry.rs"] {
                let plan = plan_for_paths(&[changed.into()], &metadata, Path::new(extended));
                assert!(!plan.full_scope, "{extended} {changed}");
                assert_eq!(plan.packages, ["aoidos-platform".to_owned()].into());
            }
        }
    }

    fn sample_metadata() -> WorkspaceMetadata {
        WorkspaceMetadata {
            packages: vec![
                WorkspacePackage {
                    id: "platform#0.1.0".to_owned(),
                    name: "aoidos-platform".to_owned(),
                    manifest_path: PathBuf::from("/repo/crates/aoidos-platform/Cargo.toml"),
                    directory: PathBuf::from("/repo/crates/aoidos-platform"),
                    targets: Vec::new(),
                    dependencies: Vec::new(),
                },
                WorkspacePackage {
                    id: "aoidos-xtask#0.1.0".to_owned(),
                    name: "aoidos-xtask".to_owned(),
                    manifest_path: PathBuf::from("/repo/crates/aoidos-xtask/Cargo.toml"),
                    directory: PathBuf::from("/repo/crates/aoidos-xtask"),
                    targets: Vec::new(),
                    dependencies: vec![DeclaredDependency {
                        name: "aoidos-platform".to_owned(),
                        path: Some(PathBuf::from("/repo/crates/aoidos-platform")),
                        kind: None,
                        optional: false,
                        target: None,
                        rename: None,
                    }],
                },
                WorkspacePackage {
                    id: "foundation#0.1.0".to_owned(),
                    name: "aoidos-foundation".to_owned(),
                    manifest_path: PathBuf::from("/repo/crates/aoidos-foundation/Cargo.toml"),
                    directory: PathBuf::from("/repo/crates/aoidos-foundation"),
                    targets: Vec::new(),
                    dependencies: Vec::new(),
                },
            ],
        }
    }

    #[test]
    fn shared_entry_selects_all_owners_and_dependents() {
        let mut metadata = sample_metadata();
        for index in [0, 2] {
            metadata.packages[index]
                .targets
                .push(PathBuf::from("/repo/shared/main.rs"));
        }
        let plan = plan_for_paths(&["shared/main.rs".into()], &metadata, Path::new("/repo"));
        assert!(!plan.full_scope);
        assert_eq!(plan.packages.len(), 3);
        assert!(!plan.hooks);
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
    fn platform_change_expands_to_reverse_dependent_aoidos_xtask() {
        let plan = plan_for_paths(
            &["crates/aoidos-platform/src/path.rs".to_owned()],
            &sample_metadata(),
            Path::new("/repo"),
        );
        assert!(!plan.docs_only);
        assert!(!plan.full_scope);
        assert!(plan.packages.contains("aoidos-platform"));
        assert!(plan.packages.contains("aoidos-xtask"));
        assert!(!plan.packages.contains("aoidos-foundation"));
    }

    #[test]
    fn same_named_external_path_does_not_expand_workspace_checks() {
        let mut metadata = sample_metadata();
        metadata.packages[1].dependencies[0].path =
            Some(PathBuf::from("/other/crates/aoidos-platform"));
        let plan = plan_for_paths(
            &["crates/aoidos-platform/src/path.rs".to_owned()],
            &metadata,
            Path::new("/repo"),
        );
        assert_eq!(
            plan.packages.into_iter().collect::<Vec<_>>(),
            ["aoidos-platform"]
        );
    }

    #[test]
    fn literal_backslash_in_git_name_is_not_a_directory_separator() {
        let plan = plan_for_paths(
            &[r"crates/aoidos-platform\path.rs".to_owned()],
            &sample_metadata(),
            Path::new("/repo"),
        );
        assert!(plan.full_scope);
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

#[cfg(all(test, not(miri)))]
#[path = "test_scope/tests.rs"]
mod fixture_tests;

//! 本仓的分层、可移植 feature、变更检查与 Miri 目标。通用解析和调度复用 yuki-xtask。

#[cfg(test)]
mod tests;

use std::collections::BTreeSet;

use yuki_xtask::diagnostics::MiriSpec;
use yuki_xtask::layering::{self, LayerSpec, LayeringPolicy};
use yuki_xtask::metadata::{self, WorkspaceMetadata};
use yuki_xtask::paths::Project;
use yuki_xtask::test_scope::{self, PreparedChanges};
use yuki_xtask::{Result, hooks, run_clippy, run_format, run_rust_tests_locked};

pub(super) const XTASK_PACKAGE: &str = "xtask";
pub(super) const HOOK_BINARY: &str = "kit-git-hook";
pub(super) const PORTABLE_FEATURE_PACKAGES: [&str; 1] = ["aoidos-platform"];

// 工作区内部暂无直接依赖边。各包允许的外部依赖见 ai-docs/standards/layering.md。
const fn layer(package: &'static str, rank: u8) -> LayerSpec {
    LayerSpec {
        package,
        rank,
        allowed: &[],
        zero_required_dependencies: false,
    }
}

const LAYERING_POLICY: LayeringPolicy = LayeringPolicy {
    layers: &[
        layer("aoidos-platform", 1),
        layer("aoidos-foundation", 1),
        layer("aoidos-media", 2),
        layer(XTASK_PACKAGE, 5),
    ],
    forbidden_engine_prefixes: &["bevy", "slint", "wgpu", "ffmpeg-next"],
    max_engine_free_rank: 3,
    forbidden_product_prefixes: &["historia-", "echo-"],
};

const MIRI_SPEC: MiriSpec<'static> = MiriSpec {
    lib_packages: &["aoidos-platform", "aoidos-foundation", "aoidos-media"],
    bin_targets: &[(XTASK_PACKAGE, XTASK_PACKAGE), (XTASK_PACKAGE, HOOK_BINARY)],
};

pub(super) const CI_POLICY: test_scope::CiPolicy<'static> = test_scope::CiPolicy {
    independent_paths: &[],
    // 所有成员都有可解释执行的单测，xtask 的两个二进制共享同一个包名。
    miri_packages: &[],
};

// 选包只缩小测试范围。未指定时保留完整检查，显式的空列表或拼写错误都必须失败。
pub(super) fn with_miri_targets(
    packages: Option<&str>,
    run: impl FnOnce(&MiriSpec<'_>) -> Result,
) -> Result {
    let Some(packages) = packages else {
        return run(&MIRI_SPEC);
    };
    let mut selected = BTreeSet::new();
    for name in packages.split(',') {
        if name.is_empty() {
            return Err("Miri 包名不能为空".into());
        }
        if !MIRI_SPEC.lib_packages.contains(&name)
            && !MIRI_SPEC
                .bin_targets
                .iter()
                .any(|&(package, _)| package == name)
        {
            return Err(format!("未知 Miri 包：{name}").into());
        }
        if !selected.insert(name) {
            return Err(format!("重复的 Miri 包：{name}").into());
        }
    }
    let libraries = MIRI_SPEC
        .lib_packages
        .iter()
        .copied()
        .filter(|name| selected.contains(name))
        .collect::<Vec<_>>();
    let binaries = MIRI_SPEC
        .bin_targets
        .iter()
        .copied()
        .filter(|(owner, _)| selected.contains(owner))
        .collect::<Vec<_>>();
    run(&MiriSpec {
        lib_packages: &libraries,
        bin_targets: &binaries,
    })
}

pub(super) fn validate_packages(selected: &[String]) -> Result {
    for package in selected {
        if !LAYERING_POLICY
            .layers
            .iter()
            .any(|layer| layer.package == package)
        {
            return Err(format!("未知 workspace 包：{package}").into());
        }
    }
    Ok(())
}

pub(super) fn check_layers(project: &Project) -> Result {
    with_workspace(project, &[], validate_layers)
}

fn with_workspace(
    project: &Project,
    paths: &[String],
    inspect: impl FnOnce(&PreparedChanges<'_>) -> Result,
) -> Result {
    let resolved = metadata::load_resolved_locked(project)?;
    let workspace = metadata::parse_workspace_metadata(&resolved)?;
    inspect(&PreparedChanges::new(
        paths,
        &workspace,
        project.root(),
        &resolved,
    ))
}

fn validate_layers(changes: &PreparedChanges<'_>) -> Result {
    let workspace = changes.workspace();
    check_workspace_path_dependencies(workspace)?;
    layering::validate_metadata_with_resolved(workspace, changes.resolved(), &LAYERING_POLICY)
        .map_err(|error| format!("Cargo 分层检查失败：\n{error}").into())
}

// 路径依赖只允许指向本仓成员，防止意外引入工作区外本地路径。
fn check_workspace_path_dependencies(workspace: &WorkspaceMetadata) -> Result {
    for package in &workspace.packages {
        for dependency in &package.dependencies {
            if let Some(path) = &dependency.path
                && !workspace
                    .packages
                    .iter()
                    .any(|member| member.name == dependency.name && member.directory == *path)
            {
                return Err(format!(
                    "{} 引用了工作区外的路径依赖 {} ({})",
                    package.name,
                    dependency.name,
                    path.display()
                )
                .into());
            }
        }
    }
    Ok(())
}

// 全 feature 的元数据和 Clippy 可以覆盖原生绑定。测试链接沿用 quality 的可移植范围。
pub(super) fn verify_changed(project: &Project, base: Option<&str>) -> Result {
    let paths = test_scope::collect_changed_paths(project, base)?;
    if paths.is_empty() {
        println!("当前工作树相对基线无变更，跳过增量验证。");
        return Ok(());
    }
    with_workspace(project, &paths, |changes| {
        let plan = changes.plan()?;
        if plan.docs_only {
            println!("仅检测到 Markdown / LICENSE 文档变更，跳过 Rust 编译与测试。");
            return Ok(());
        }
        run_format(project, true)?;
        validate_layers(changes)?;
        if plan.full_scope || !plan.packages.is_empty() {
            let selected = if plan.full_scope {
                Vec::new()
            } else {
                plan.packages.into_iter().collect()
            };
            run_clippy(project, &selected, true)?;
            run_rust_tests_locked(project, &selected, &PORTABLE_FEATURE_PACKAGES)?;
        }
        if plan.full_scope || plan.hooks {
            hooks::check_build(project, XTASK_PACKAGE, HOOK_BINARY, true)?;
        }
        Ok(())
    })
}

#[cfg(all(test, not(miri)))]
#[test]
fn renamed_path_dependency_must_match_the_real_workspace_member() -> Result {
    let project = Project::from_xtask_manifest(env!("CARGO_MANIFEST_DIR"))?;
    let mut workspace = WorkspaceMetadata::load_no_deps_locked(&project)?;
    check_workspace_path_dependencies(&workspace)?;
    let member = workspace
        .packages
        .iter()
        .find(|pkg| pkg.name == "aoidos-platform")
        .ok_or("缺少平台成员")?;
    let path = member.directory.clone();
    let member_name = member.name.clone();
    let index = workspace
        .packages
        .iter()
        .position(|pkg| pkg.name == XTASK_PACKAGE)
        .ok_or("缺少工程入口")?;
    let dep = workspace.packages[index]
        .dependencies
        .first_mut()
        .ok_or("缺少依赖声明")?;
    dep.name = member_name;
    dep.rename = Some("platform".into());
    dep.path = Some(path);
    dep.source = None;
    check_workspace_path_dependencies(&workspace)?;

    let outside = project.root().join("../aoidos-platform");
    workspace.packages[index].dependencies[0].path = Some(outside.clone());
    let error = check_workspace_path_dependencies(&workspace)
        .err()
        .ok_or("不得接受仓外同名目录")?;
    assert_eq!(
        error.to_string(),
        format!(
            "xtask 引用了工作区外的路径依赖 aoidos-platform ({})",
            outside.display()
        )
    );
    Ok(())
}

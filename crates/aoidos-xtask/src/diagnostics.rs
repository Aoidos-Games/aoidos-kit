//! 运行 Miri、依赖审计（`cargo-deny`）与行覆盖率基线统计（`cargo-llvm-cov`）。

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::Value;

use crate::metadata::{self, WorkspaceMetadata};
use crate::paths::{self, Project};
use crate::tools::{CARGO_DENY, LLVM_COV, NIGHTLY, install_lock};
use crate::{Result, command};

const TOOLCHAIN_INSTALL_TIMEOUT: Duration = Duration::from_secs(900);

/// Miri 检查目标配置。
#[derive(Clone, Copy, Debug)]
pub struct MiriSpec<'a> {
    /// 执行 `--lib` 测试的库 crate 列表。
    pub lib_packages: &'a [&'a str],
    /// 执行 `--bin <name>` 测试的可执行 crate `(package, bin)` 列表。
    pub bin_targets: &'a [(&'a str, &'a str)],
}

/// 按 `deny.toml` 执行 `cargo-deny` 依赖审计（RustSec 公告、许可证与来源）。
///
/// # Errors
/// 工具安装失败或存在审计违规时返回错误。
pub fn dependency_audit(project: &Project, config_path: &str) -> Result {
    dependency_audit_with_lock(project, config_path, false)
}

/// 以 `--locked` 按 `deny.toml` 执行 `cargo-deny` 依赖审计（RustSec 公告、许可证与来源）。
///
/// # Errors
/// `Cargo.lock` 过期、工具安装失败或存在审计违规时返回错误。
pub fn dependency_audit_locked(project: &Project, config_path: &str) -> Result {
    dependency_audit_with_lock(project, config_path, true)
}

fn dependency_audit_with_lock(project: &Project, config_path: &str, locked: bool) -> Result {
    let tool = CARGO_DENY.install(project)?;
    let mut cmd = project.command(tool);
    if locked {
        cmd.arg("--locked");
    }
    cmd.args([
        "--all-features",
        "--config",
        config_path,
        "check",
        "--hide-inclusion-graph",
    ]);
    command::run(&mut cmd)
}

/// 使用锁定的 nightly 工具链在独立 sysroot 上运行 Miri 单元测试。
///
/// # Errors
/// 工具链组件安装、sysroot 构建或任一 Miri 用例失败时返回错误。
pub fn miri(project: &Project, spec: &MiriSpec<'_>) -> Result {
    miri_with_lock(project, spec, false)
}

/// 使用锁定的 nightly 工具链并以 `--locked` 在独立 sysroot 上运行 Miri 单元测试。
///
/// # Errors
/// `Cargo.lock` 过期、工具链组件安装、sysroot 构建或任一 Miri 用例失败时返回错误。
pub fn miri_locked(project: &Project, spec: &MiriSpec<'_>) -> Result {
    miri_with_lock(project, spec, true)
}

fn miri_with_lock(project: &Project, spec: &MiriSpec<'_>, locked: bool) -> Result {
    ensure_rustup_components(project, NIGHTLY, &["miri", "rust-src"])?;
    let sysroot = project.cache().join("miri-sysroot").join(NIGHTLY);
    let miri_command = || {
        let mut cmd = project.command("cargo");
        cmd.env("RUSTUP_TOOLCHAIN", NIGHTLY)
            .arg("miri")
            .env("CARGO_TARGET_DIR", project.root().join("target/miri"))
            .env("MIRI_SYSROOT", &sysroot)
            .env_remove("MIRIFLAGS")
            .env_remove("MIRI")
            .env_remove("MIRI_LIB_SRC")
            .env_remove("MIRI_NO_STD");
        cmd
    };
    {
        let _lock = install_lock(project, "miri-sysroot")?;
        command::run(miri_command().arg("setup"))?;
    }

    if !spec.lib_packages.is_empty() {
        let mut lib_cmd = miri_command();
        lib_cmd.arg("test");
        if locked {
            lib_cmd.arg("--locked");
        }
        for package in spec.lib_packages {
            lib_cmd.args(["-p", package]);
        }
        lib_cmd.arg("--lib");
        command::run(&mut lib_cmd)?;
    }

    for &(package, bin) in spec.bin_targets {
        let mut bin_cmd = miri_command();
        bin_cmd.arg("test");
        if locked {
            bin_cmd.arg("--locked");
        }
        bin_cmd.args(["-p", package, "--bin", bin]);
        command::run(&mut bin_cmd)?;
    }
    Ok(())
}

/// 使用锁定的 nightly 工具链与 AddressSanitizer（`-Zsanitizer=address -Zbuild-std`）运行指定包测试。
///
/// 当前支持 `x86_64-unknown-linux-gnu` 与 `aarch64-apple-darwin` 宿主。
///
/// # Errors
/// 宿主不支持、组件安装失败或任一 sanitizer 测试失败时返回错误。
pub fn sanitize(project: &Project, packages: &[&str], locked: bool) -> Result {
    let output = command::output(
        project
            .command("rustc")
            .env_remove("RUSTUP_TOOLCHAIN")
            .arg("-vV"),
    )?;
    let version = String::from_utf8(output.stdout)?;
    let host = version
        .lines()
        .find_map(|line| line.strip_prefix("host: "))
        .ok_or("rustc -vV 缺少 host 字段")?;
    if !matches!(host, "x86_64-unknown-linux-gnu" | "aarch64-apple-darwin") {
        return Err(format!("当前未接入 {host} 的 Rust AddressSanitizer").into());
    }

    ensure_rustup_components(project, NIGHTLY, &["rust-src"])?;
    let mut cmd = project.command("cargo");
    cmd.env("RUSTUP_TOOLCHAIN", NIGHTLY)
        .env("CARGO_TARGET_DIR", project.root().join("target/asan"))
        .env("CARGO_ENCODED_RUSTFLAGS", "-Zsanitizer=address")
        .env("CARGO_ENCODED_RUSTDOCFLAGS", "-Zsanitizer=address")
        .arg("test");
    if locked {
        cmd.arg("--locked");
    }
    for package in packages {
        cmd.args(["-p", package]);
    }
    cmd.args(["-Zbuild-std", "--target", host]);
    command::run(&mut cmd)
}

/// 运行 `cargo-llvm-cov` 生成全 workspace 覆盖率报告并输出与 `baseline_pct` 的差值。
///
/// # Errors
/// `llvm-tools` / `cargo-llvm-cov` 安装失败或报告解析失败时返回错误。
pub fn coverage(project: &Project, baseline_pct: f64) -> Result {
    let _lock = install_lock(project, "coverage")?;
    let toolchain = project.active_rust_toolchain()?;
    ensure_rustup_components(project, &toolchain, &["llvm-tools"])?;
    let tool = LLVM_COV.install(project)?;

    let out_dir = project.root().join("target/rust-coverage");
    fs::create_dir_all(&out_dir)?;
    let report_path = out_dir.join("report.json");
    let summary_path = out_dir.join("summary.txt");

    let mut cmd = project.command(&tool);
    cmd.env("RUSTUP_TOOLCHAIN", &toolchain)
        .args(["llvm-cov", "--workspace", "--json", "--output-path"])
        .arg(&report_path);
    command::run(&mut cmd)?;

    let raw_metadata = metadata::load_raw(project, "--no-deps")?;
    let mut metadata = metadata::parse_workspace_metadata(&raw_metadata)?;
    let excluded = retain_coverage_targets(&mut metadata, &raw_metadata)?;
    let report: Value = serde_json::from_slice(&fs::read(&report_path)?)?;
    let summary = summarize(&report, &metadata, baseline_pct, Some(&excluded))?;
    fs::write(&summary_path, &summary)?;
    print!("{summary}");
    Ok(())
}

fn retain_coverage_targets(
    metadata: &mut WorkspaceMetadata,
    raw: &Value,
) -> Result<BTreeSet<PathBuf>> {
    // 同一文件可兼作 bin 和 test。保留各包的生产入口，汇总时优先匹配它们。
    let mut excluded = BTreeSet::new();
    for package in metadata::required_array(raw, "packages")? {
        let id = metadata::required_string(package, "id")?;
        let Some(member) = metadata.packages.iter_mut().find(|member| member.id == id) else {
            continue;
        };
        member.targets.clear();
        for target in metadata::required_array(package, "targets")? {
            let source = PathBuf::from(metadata::required_string(target, "src_path")?);
            let kinds = metadata::required_array(target, "kind")?;
            if kinds.iter().any(|kind| {
                matches!(
                    kind.as_str(),
                    Some("test" | "custom-build" | "bench" | "example")
                )
            }) {
                excluded.insert(paths::normalize_path(&source));
            } else {
                member.targets.push(source);
            }
        }
    }
    Ok(excluded)
}

/// 确保指定 Rust 工具链已安装所需 `rustup` 组件；已全部安装时直接跳过网络同步。
///
/// 使用仓库级互斥锁避免并发安装竞争，并在缺失组件时带超时执行 `rustup toolchain install`。
///
/// # Errors
/// 获取组件安装锁超时、安装超时或 `rustup` 执行失败时返回错误。
pub fn ensure_rustup_components(project: &Project, toolchain: &str, components: &[&str]) -> Result {
    let _lock = install_lock(project, "rustup-components")?;
    if let Ok(output) = command::output(project.command("rustup").args([
        "component",
        "list",
        "--installed",
        "--toolchain",
        toolchain,
    ])) {
        let available = String::from_utf8(output.stdout)?;
        if components.iter().all(|component| {
            available.lines().any(|line| {
                line.strip_prefix(component)
                    .is_some_and(|suffix| suffix.is_empty() || suffix.starts_with('-'))
            })
        }) {
            return Ok(());
        }
    }

    let mut cmd = project.command("rustup");
    cmd.env_remove("RUSTUP_TOOLCHAIN").args([
        "toolchain",
        "install",
        toolchain,
        "--profile",
        "minimal",
        "--no-self-update",
    ]);
    for component in components {
        cmd.args(["--component", component]);
    }
    command::timed(&mut cmd, TOOLCHAIN_INSTALL_TIMEOUT)
}

/// 纯函数汇总 LLVM JSON 覆盖率报告中的按包与全仓行覆盖率。
///
/// # Errors
/// 报告缺少必需字段、计数无效或累加溢出时返回错误。
pub fn format_coverage_summary(
    report: &Value,
    metadata: &WorkspaceMetadata,
    baseline_pct: f64,
) -> std::result::Result<String, String> {
    summarize(report, metadata, baseline_pct, None)
}

fn summarize(
    report: &Value,
    metadata: &WorkspaceMetadata,
    baseline_pct: f64,
    excluded: Option<&BTreeSet<PathBuf>>,
) -> std::result::Result<String, String> {
    let files = report["data"]
        .as_array()
        .and_then(|data| data.first())
        .and_then(|entry| entry["files"].as_array())
        .ok_or_else(|| "LLVM 覆盖率报告缺少 data[0].files".to_owned())?;

    let mut per_package: BTreeMap<&str, (u64, u64)> = metadata
        .packages
        .iter()
        .map(|pkg| (pkg.name.as_str(), (0, 0)))
        .collect();

    let directories: Vec<_> = metadata
        .packages
        .iter()
        .map(|package| {
            (
                paths::normalize_path(&package.directory),
                package.name.as_str(),
            )
        })
        .collect();
    let targets: BTreeMap<_, _> = metadata
        .packages
        .iter()
        .flat_map(|package| {
            package
                .targets
                .iter()
                .map(move |path| (paths::normalize_path(path), package.name.as_str()))
        })
        .collect();

    for file in files {
        let filename = file["filename"]
            .as_str()
            .ok_or_else(|| "LLVM 覆盖率报告的 file 缺少 filename 字符串".to_owned())?;
        let path = paths::normalize_path(Path::new(filename));
        // 外置入口只认文件本身，不能把同目录的第三方源码也归入该包。
        let package = directories
            .iter()
            .filter_map(|(dir, name)| Some((path.strip_prefix(dir).ok()?, *name)))
            .min_by_key(|(relative, _)| relative.components().count());
        let relative = package.map_or_else(
            || Path::new(path.file_name().unwrap_or_default()),
            |(p, _)| p,
        );
        let entry = targets.get(&path).copied();
        // 公开汇总函数没有 Cargo kind 信息，只能按相对路径识别测试和构建脚本。
        if (excluded.is_none() || entry.is_none())
            && (is_test_source(relative)
                || relative == Path::new("build.rs")
                || excluded.is_some_and(|files| files.contains(&path)))
        {
            continue;
        }
        let Some(name) = entry.or_else(|| package.map(|(_, name)| name)) else {
            continue;
        };
        let lines = file
            .get("summary")
            .and_then(|summary| summary.get("lines"))
            .ok_or_else(|| format!("LLVM 覆盖率文件缺少 summary.lines：{filename}"))?;
        let covered = lines["covered"]
            .as_u64()
            .ok_or_else(|| format!("LLVM 覆盖率文件缺少有效的 lines.covered：{filename}"))?;
        let count = lines["count"]
            .as_u64()
            .ok_or_else(|| format!("LLVM 覆盖率文件缺少有效的 lines.count：{filename}"))?;
        if covered > count {
            return Err(format!(
                "{filename} 的已覆盖行数 {covered} 超出总行数 {count}"
            ));
        }
        let totals = per_package.entry(name).or_default();
        totals.0 = totals.0.checked_add(covered).ok_or("包覆盖行数溢出")?;
        totals.1 = totals.1.checked_add(count).ok_or("包总行数溢出")?;
    }

    let mut total_covered = 0u64;
    let mut total_count = 0u64;
    let mut out =
        format!("Rust 行覆盖率基线报告（默认 feature，含内联测试，基准 {baseline_pct:.1}%）：\n");
    for (name, (covered, count)) in &per_package {
        total_covered = total_covered
            .checked_add(*covered)
            .ok_or("工作区覆盖行数溢出")?;
        total_count = total_count.checked_add(*count).ok_or("工作区总行数溢出")?;
        write_coverage_row(&mut out, name, *covered, *count, baseline_pct);
    }
    write_coverage_row(&mut out, "TOTAL", total_covered, total_count, baseline_pct);
    Ok(out)
}

fn is_test_source(path: &Path) -> bool {
    path.components()
        .any(|component| component.as_os_str() == "tests")
        || matches!(
            path.file_name().and_then(|name| name.to_str()),
            Some("test.rs" | "tests.rs")
        )
}

fn write_coverage_row(out: &mut String, name: &str, covered: u64, count: u64, baseline_pct: f64) {
    if count == 0 {
        let _ = writeln!(out, "  {name:<20} {covered:>5}/{count:<5} (无可执行行)");
    } else {
        let pct = covered as f64 / count as f64 * 100.0;
        let delta = pct - baseline_pct;
        let _ = writeln!(
            out,
            "  {name:<20} {covered:>5}/{count:<5} ({pct:5.1}%, 差值 {delta:+5.1}%)"
        );
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use serde_json::json;

    use super::{format_coverage_summary, retain_coverage_targets, summarize};
    use crate::metadata;
    use crate::metadata::{WorkspaceMetadata, WorkspacePackage};

    #[test]
    fn summarizes_per_crate_and_total_line_coverage() -> Result<(), String> {
        let metadata = WorkspaceMetadata {
            packages: vec![
                WorkspacePackage {
                    id: "tool#0.1.0".into(),
                    name: "tool".into(),
                    manifest_path: "/tests/repo/tool/Cargo.toml".into(),
                    directory: "/tests/repo/tool".into(),
                    targets: vec!["/tests/repo/tool.rs".into()],
                    dependencies: Vec::new(),
                },
                WorkspacePackage {
                    id: "platform#0.1.0".to_owned(),
                    name: "aoidos-platform".to_owned(),
                    manifest_path: PathBuf::from("/tests/repo/crates/aoidos-platform/Cargo.toml"),
                    directory: PathBuf::from("/tests/repo/crates/aoidos-platform"),
                    targets: vec![
                        PathBuf::from("/tests/repo/crates/aoidos-platform/src/lib.rs"),
                        PathBuf::from("/tests/repo/crates/aoidos-platform/src/path.rs"),
                        PathBuf::from(
                            "/tests/repo/crates/aoidos-platform/../../.githooks/hooks.rs",
                        ),
                    ],
                    dependencies: Vec::new(),
                },
            ],
        };
        let report = json!({
            "data": [{
                "files": [
                    {
                        "filename": "/tests/repo/vendor/helper/src/lib.rs",
                        "summary": { "lines": { "covered": 0, "count": 99 } }
                    },
                    {
                        "filename": "/tests/repo/crates/aoidos-platform/src/path.rs",
                        "summary": { "lines": { "covered": 90, "count": 100 } }
                    },
                    {
                        "filename": "/tests/repo/crates/aoidos-platform/src/lib.rs",
                        "summary": { "lines": { "covered": 7, "count": 10 } }
                    },
                    {
                        "filename": "/tests/repo/crates/aoidos-platform/src/sdk.rs",
                        "summary": { "lines": { "covered": 6, "count": 10 } }
                    },
                    {
                        "filename": "/tests/repo/crates/aoidos-platform/shared.rs",
                        "summary": { "lines": { "covered": 1, "count": 2 } }
                    },
                    {
                        "filename": "/tests/repo/crates/aoidos-platform/src/build.rs",
                        "summary": { "lines": { "covered": 2, "count": 2 } }
                    },
                    {
                        "filename": "/tests/repo/.githooks/hooks.rs",
                        "summary": { "lines": { "covered": 4, "count": 8 } }
                    },
                    {
                        "filename": "/tests/repo/crates/aoidos-platform/tests/integration.rs",
                        "summary": { "lines": { "covered": 100, "count": 100 } }
                    },
                    {
                        "filename": "/tests/repo/crates/aoidos-platform/build.rs",
                        "summary": { "lines": { "covered": 100, "count": 100 } }
                    }
                ]
            }]
        });

        let summary = format_coverage_summary(&report, &metadata, 85.0)?;
        assert!(summary.contains("aoidos-platform"), "{summary}");
        assert!(
            summary
                .lines()
                .any(|row| row.contains("aoidos-platform") && row.contains("110/132")),
            "{summary}"
        );
        assert!(summary.contains("83.3%"), "{summary}");
        assert!(summary.contains("-1.7%"), "{summary}");
        Ok(())
    }

    fn single_package() -> WorkspaceMetadata {
        WorkspaceMetadata {
            packages: vec![WorkspacePackage {
                id: "demo#0.1.0".to_owned(),
                name: "demo".to_owned(),
                manifest_path: PathBuf::from("/repo/demo/Cargo.toml"),
                directory: PathBuf::from("/repo/demo"),
                targets: vec![PathBuf::from("/repo/demo/src/lib.rs")],
                dependencies: Vec::new(),
            }],
        }
    }

    #[test]
    fn reports_zero_executable_lines_explicitly() -> Result<(), String> {
        let report = json!({"data": [{"files": [{
            "filename": "/repo/demo/src/lib.rs",
            "summary": {"lines": {"covered": 0, "count": 0}}
        }]}]});
        let summary = format_coverage_summary(&report, &single_package(), 85.0)?;
        for name in ["demo", "TOTAL"] {
            let row = summary
                .lines()
                .find(|line| line.trim_start().starts_with(name))
                .ok_or_else(|| format!("报告缺少 {name}"))?;
            assert!(
                row.contains("0/0") && row.contains("无可执行行") && !row.contains('%'),
                "{row}"
            );
        }
        Ok(())
    }

    #[test]
    fn rejects_invalid_coverage_metrics() {
        let metadata = single_package();
        for (lines, reason) in [
            (json!({"covered": 0}), "lines.count"),
            (json!({"count": 1}), "lines.covered"),
            (json!({"covered": -1, "count": 1}), "lines.covered"),
            (json!({"covered": 2, "count": 1}), "超出总行数"),
            (json!({"covered": 0, "count": u64::MAX}), "包总行数溢出"),
        ] {
            let report = json!({"data": [{"files": [
                {"filename": "/repo/demo/src/lib.rs", "summary": {"lines": lines}},
                {"filename": "/repo/demo/src/other.rs", "summary": {"lines": {"covered": 0, "count": 1}}}
            ]}]});
            let Err(error) = format_coverage_summary(&report, &metadata, 85.0) else {
                panic!("应拒绝 {lines}")
            };
            assert!(error.contains(reason), "{error}");
        }
    }

    #[test]
    fn coverage_targets_exclude_test_and_custom_build_kinds() -> Result<(), String> {
        let raw = json!({
            "workspace_members": ["pkg#0.1.0"],
            "packages": [{
                "id": "pkg#0.1.0",
                "name": "pkg",
                "manifest_path": "/repo/crates/pkg/Cargo.toml",
                "targets": [
                    {"kind": ["rlib", "cdylib"], "src_path": "/repo/crates/pkg/src/lib.rs"},
                    {"kind": ["test"], "src_path": "/repo/crates/pkg/src/integration.rs"},
                    {"kind": ["test"], "src_path": "/repo/crates/pkg/src/lib.rs"},
                    {"kind": ["custom-build"], "src_path": "/repo/crates/pkg/build.rs"},
                    {"kind": ["bin"], "src_path": "/repo/crates/pkg/src/../.githooks/hooks.rs"}
                ]
            }]
        });
        let mut metadata = metadata::parse_workspace_metadata(&raw)?;
        let excluded =
            retain_coverage_targets(&mut metadata, &raw).map_err(|error| error.to_string())?;
        let report = json!({"data": [{"files": [{
            "filename": "/repo/crates/pkg/src/lib.rs",
            "summary": {"lines": {"covered": 2, "count": 3}}
        }, {
            "filename": "/repo/crates/pkg/src/integration.rs",
            "summary": {"lines": {"covered": 10, "count": 10}}
        }]}]});
        let summary = summarize(&report, &metadata, 85.0, Some(&excluded))?;
        assert!(summary.contains("2/3"), "{summary}");
        assert_eq!(
            metadata.packages[0].targets,
            [
                PathBuf::from("/repo/crates/pkg/src/lib.rs"),
                PathBuf::from("/repo/crates/pkg/src/../.githooks/hooks.rs")
            ]
        );
        Ok(())
    }
}

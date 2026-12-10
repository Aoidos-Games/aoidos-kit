//! 运行 Miri、依赖审计与 85% 行覆盖率基线统计。

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use serde_json::Value;

use crate::metadata::WorkspaceMetadata;
use crate::paths::{MIRI_PACKAGES, Project};
use crate::tools::{NIGHTLY, Tool, install_lock};
use crate::{Result, command};

const LINE_BASELINE: f64 = 85.0;
const TEST_SOURCES: &str = r"(^|[/\\])(tests[/\\]|tests?\.rs$)";

pub(crate) fn dependency_audit(project: &Project) -> Result {
    let tool = Tool::CargoDeny.install(project)?;
    command::run(project.command(tool).args([
        "--all-features",
        "--config",
        "deny.toml",
        "check",
        "--hide-inclusion-graph",
    ]))
}

pub(crate) fn miri(project: &Project) -> Result {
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

    let mut lib_cmd = miri_command();
    lib_cmd.arg("test");
    for package in MIRI_PACKAGES.iter().copied().filter(|pkg| *pkg != "xtask") {
        lib_cmd.args(["-p", package]);
    }
    lib_cmd.arg("--lib");
    command::run(&mut lib_cmd)?;

    let mut xtask_cmd = miri_command();
    xtask_cmd.args(["test", "-p", "xtask", "--bin", "xtask"]);
    command::run(&mut xtask_cmd)
}

pub(crate) fn coverage(project: &Project) -> Result {
    let _lock = install_lock(project, "coverage")?;
    let toolchain = active_toolchain(project)?;
    ensure_rustup_components(project, &toolchain, &["llvm-tools"])?;
    let tool = Tool::LlvmCov.install(project)?;

    let out_dir = project.root().join("target/rust-coverage");
    fs::create_dir_all(&out_dir)?;
    let report_path = out_dir.join("report.json");
    let summary_path = out_dir.join("summary.txt");

    let mut cmd = project.command(&tool);
    cmd.env("RUSTUP_TOOLCHAIN", &toolchain)
        .args([
            "llvm-cov",
            "--workspace",
            "--json",
            "--ignore-filename-regex",
            TEST_SOURCES,
            "--output-path",
        ])
        .arg(&report_path);
    command::run(&mut cmd)?;

    let metadata = WorkspaceMetadata::load_no_deps(project)?;
    let report: Value = serde_json::from_slice(&fs::read(&report_path)?)?;
    let summary = format_coverage_summary(&report, &metadata)?;
    fs::write(&summary_path, &summary)?;
    print!("{summary}");
    Ok(())
}

fn active_toolchain(project: &Project) -> Result<String> {
    let output = command::output(
        project
            .command("rustup")
            .env_remove("RUSTUP_TOOLCHAIN")
            .args(["show", "active-toolchain"]),
    )?;
    String::from_utf8(output.stdout)?
        .split_whitespace()
        .next()
        .map(str::to_owned)
        .ok_or_else(|| "找不到当前工作区的 Rust 工具链".into())
}

fn ensure_rustup_components(project: &Project, toolchain: &str, components: &[&str]) -> Result {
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
    command::run(&mut cmd)
}

fn format_coverage_summary(
    report: &Value,
    metadata: &WorkspaceMetadata,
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

    for file in files {
        let Some(filename) = file["filename"].as_str() else {
            continue;
        };
        let path = Path::new(filename);
        let Some(pkg) = metadata
            .packages
            .iter()
            .find(|pkg| path.starts_with(&pkg.directory))
        else {
            continue;
        };
        let covered = file["summary"]["lines"]["covered"].as_u64().unwrap_or(0);
        let count = file["summary"]["lines"]["count"].as_u64().unwrap_or(0);
        if let Some(totals) = per_package.get_mut(pkg.name.as_str()) {
            totals.0 += covered;
            totals.1 += count;
        }
    }

    let mut total_covered = 0u64;
    let mut total_count = 0u64;
    let mut out = String::from("Rust 行覆盖率基线报告（基准 85.0%）：\n");
    for (name, (covered, count)) in &per_package {
        total_covered += covered;
        total_count += count;
        let pct = percentage(*covered, *count);
        let delta = pct - LINE_BASELINE;
        let _ = writeln!(
            out,
            "  {name:<20} {covered:>5}/{count:<5} ({pct:5.1}%, 差值 {delta:+5.1}%)"
        );
    }
    let total_pct = percentage(total_covered, total_count);
    let total_delta = total_pct - LINE_BASELINE;
    let _ = writeln!(
        out,
        "  {:<20} {total_covered:>5}/{total_count:<5} ({total_pct:5.1}%, 差值 {total_delta:+5.1}%)",
        "TOTAL"
    );
    Ok(out)
}

fn percentage(covered: u64, count: u64) -> f64 {
    if count == 0 {
        100.0
    } else {
        (covered as f64 / count as f64) * 100.0
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use serde_json::json;

    use super::format_coverage_summary;
    use crate::metadata::{WorkspaceMetadata, WorkspacePackage};

    #[test]
    fn summarizes_per_crate_and_total_line_coverage() -> Result<(), String> {
        let metadata = WorkspaceMetadata {
            packages: vec![WorkspacePackage {
                id: "platform#0.1.0".to_owned(),
                name: "aoidos-platform".to_owned(),
                manifest_path: PathBuf::from("/repo/crates/aoidos-platform/Cargo.toml"),
                directory: PathBuf::from("/repo/crates/aoidos-platform"),
                dependencies: Vec::new(),
            }],
        };
        let report = json!({
            "data": [{
                "files": [
                    {
                        "filename": "/repo/crates/aoidos-platform/src/path.rs",
                        "summary": { "lines": { "covered": 90, "count": 100 } }
                    }
                ]
            }]
        });

        let summary = format_coverage_summary(&report, &metadata)?;
        assert!(summary.contains("aoidos-platform"), "{summary}");
        assert!(summary.contains("90.0%"), "{summary}");
        assert!(summary.contains("+5.0%"), "{summary}");
        Ok(())
    }
}

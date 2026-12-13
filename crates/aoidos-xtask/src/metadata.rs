//! 统一调用并解析 `cargo metadata`，供分层检查、覆盖率统计与测试范围规划复用。

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

use crate::paths::{self, Project};
use crate::{Result, command};

/// 从 `cargo metadata --no-deps` 提取的 workspace 成员集合。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceMetadata {
    /// workspace 成员包列表。
    pub packages: Vec<WorkspacePackage>,
}

/// 单个 workspace 成员包的路径、目标源文件与直接依赖声明。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspacePackage {
    /// Cargo 包唯一 ID。
    pub id: String,
    /// 包名。
    pub name: String,
    /// `Cargo.toml` 绝对路径。
    pub manifest_path: PathBuf,
    /// 包所在目录。
    pub directory: PathBuf,
    /// 该包所有 Cargo target（`lib`、`bin`、`test` 等）的 `src_path`。
    pub targets: Vec<PathBuf>,
    /// 直接依赖声明列表。
    pub dependencies: Vec<DeclaredDependency>,
}

/// `Cargo.toml` 中声明的单个直接依赖条目。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeclaredDependency {
    /// 真实依赖包名。
    pub name: String,
    /// 若为路径依赖则记录其路径。
    pub path: Option<PathBuf>,
    /// 依赖类型（`None` 表示 normal，`Some("dev")` / `Some("build")`）。
    pub kind: Option<String>,
    /// 是否为可选依赖。
    pub optional: bool,
    /// 目标平台限定表达式。
    pub target: Option<String>,
    /// 重命名别名。
    pub rename: Option<String>,
}

impl WorkspaceMetadata {
    /// 执行 `cargo metadata --no-deps --format-version 1` 并解析 workspace 成员。
    ///
    /// # Errors
    /// `cargo metadata` 执行失败或 JSON 结构不合法时返回错误。
    pub fn load_no_deps(project: &Project) -> Result<Self> {
        let mut cargo = project.cargo();
        Self::load_no_deps_with(&mut cargo, false)
    }

    /// 执行 `cargo metadata --locked --no-deps --format-version 1` 并解析 workspace 成员。
    ///
    /// # Errors
    /// `Cargo.lock` 过期、命令执行失败或 JSON 结构不合法时返回错误。
    pub fn load_no_deps_locked(project: &Project) -> Result<Self> {
        let mut cargo = project.cargo();
        Self::load_no_deps_with(&mut cargo, true)
    }

    /// 使用调用方指定的 Cargo 命令加载并解析 `--no-deps` 元数据。
    ///
    /// # Errors
    /// `cargo metadata` 执行失败或 JSON 结构不合法时返回错误。
    pub fn load_no_deps_with(cargo: &mut Command, locked: bool) -> Result<Self> {
        let raw = load_raw_with(cargo, "--no-deps", locked)?;
        parse_workspace_metadata(&raw).map_err(Into::into)
    }

    /// 识别指定成员对其他 workspace 成员的路径依赖。
    pub fn workspace_dependencies<'a>(&'a self, package: &'a WorkspacePackage) -> Vec<&'a str> {
        let member_dirs: BTreeMap<&str, PathBuf> = self
            .packages
            .iter()
            .map(|member| {
                (
                    member.name.as_str(),
                    paths::normalize_path(&member.directory),
                )
            })
            .collect();
        let mut result = Vec::new();
        for dependency in &package.dependencies {
            let Some(member_dir) = member_dirs.get(dependency.name.as_str()) else {
                continue;
            };
            if dependency
                .path
                .as_deref()
                .is_some_and(|path| paths::normalize_path(path) == *member_dir)
            {
                result.push(dependency.name.as_str());
            }
        }
        result
    }
}

/// 执行指定 scope（如 `--no-deps` 或 `--all-features`）的 `cargo metadata` 并返回原始 JSON。
///
/// # Errors
/// `cargo metadata` 执行失败或 JSON 解析失败时返回错误。
pub fn load_raw(project: &Project, scope: &str) -> Result<Value> {
    let mut cargo = project.cargo();
    load_raw_with(&mut cargo, scope, false)
}

/// 以 `--locked` 执行指定 scope 的 `cargo metadata` 并返回原始 JSON。
///
/// # Errors
/// `Cargo.lock` 过期、命令执行失败或 JSON 解析失败时返回错误。
pub fn load_raw_locked(project: &Project, scope: &str) -> Result<Value> {
    let mut cargo = project.cargo();
    load_raw_with(&mut cargo, scope, true)
}

fn load_raw_with(cargo: &mut Command, scope: &str, locked: bool) -> Result<Value> {
    cargo.arg("metadata");
    if locked {
        cargo.arg("--locked");
    }
    let output = command::output(cargo.args([scope, "--format-version", "1"]))?;
    serde_json::from_slice(&output.stdout)
        .map_err(|error| format!("无法读取 Cargo 元数据：{error}").into())
}

/// 纯函数解析 `cargo metadata --format-version 1` JSON 中的 workspace 成员。
///
/// # Errors
/// 必需字段缺失或类型不匹配时返回可读错误说明。
pub fn parse_workspace_metadata(
    metadata: &Value,
) -> std::result::Result<WorkspaceMetadata, String> {
    let mut member_ids = required_array(metadata, "workspace_members")?
        .iter()
        .map(|id| {
            id.as_str()
                .ok_or_else(|| "workspace member id 不是字符串".to_owned())
        })
        .collect::<std::result::Result<BTreeSet<_>, _>>()?;

    let mut packages = Vec::new();
    for package in required_array(metadata, "packages")? {
        let id = required_string(package, "id")?;
        if !member_ids.remove(id) {
            continue;
        }
        let name = required_string(package, "name")?;
        let manifest = required_string(package, "manifest_path")?;
        let directory = Path::new(manifest)
            .parent()
            .ok_or_else(|| format!("{name} 的 manifest 缺少父目录：{manifest}"))?
            .to_path_buf();
        let targets = parse_targets(package)?;
        let dependencies = parse_dependencies(package)?;

        packages.push(WorkspacePackage {
            id: id.to_owned(),
            name: name.to_owned(),
            manifest_path: PathBuf::from(manifest),
            directory,
            targets,
            dependencies,
        });
    }

    if let Some(missing) = member_ids.first() {
        return Err(format!("workspace member 在 packages 中缺失：{missing}"));
    }

    Ok(WorkspaceMetadata { packages })
}

fn parse_targets(package: &Value) -> std::result::Result<Vec<PathBuf>, String> {
    let Some(raw_targets) = package.get("targets") else {
        return Ok(Vec::new());
    };
    let targets = raw_targets
        .as_array()
        .ok_or_else(|| "metadata 字段 targets 不是数组".to_owned())?;
    targets
        .iter()
        .map(|target| required_string(target, "src_path").map(PathBuf::from))
        .collect()
}

fn parse_dependencies(package: &Value) -> std::result::Result<Vec<DeclaredDependency>, String> {
    let Some(raw_dependencies) = package.get("dependencies") else {
        return Ok(Vec::new());
    };
    let dependencies = raw_dependencies
        .as_array()
        .ok_or_else(|| "metadata 字段 dependencies 不是数组".to_owned())?;
    dependencies
        .iter()
        .map(|dependency| {
            let name = required_string(dependency, "name")?.to_owned();
            let path = dependency
                .get("path")
                .and_then(Value::as_str)
                .map(PathBuf::from);
            let kind = dependency
                .get("kind")
                .and_then(Value::as_str)
                .map(str::to_owned);
            let optional = dependency
                .get("optional")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let target = dependency
                .get("target")
                .and_then(Value::as_str)
                .map(str::to_owned);
            let rename = dependency
                .get("rename")
                .and_then(Value::as_str)
                .map(str::to_owned);
            Ok(DeclaredDependency {
                name,
                path,
                kind,
                optional,
                target,
                rename,
            })
        })
        .collect()
}

/// 读取 JSON 对象中的必需数组字段。
///
/// # Errors
/// 字段缺失或非数组时返回错误。
pub fn required_array<'a>(value: &'a Value, key: &str) -> std::result::Result<&'a [Value], String> {
    value
        .get(key)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .ok_or_else(|| format!("metadata 字段 {key} 缺失或不是数组"))
}

/// 读取 JSON 对象中的必需字符串字段。
///
/// # Errors
/// 字段缺失或非字符串时返回错误。
pub fn required_string<'a>(value: &'a Value, key: &str) -> std::result::Result<&'a str, String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("metadata 字段 {key} 缺失或不是字符串"))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use serde_json::json;

    use super::parse_workspace_metadata;

    #[test]
    fn parses_workspace_members_and_workspace_dependencies() -> Result<(), String> {
        let raw = json!({
            "workspace_members": [
                "path+file:///repo/crates/aoidos-platform#aoidos-platform@0.1.0",
                "path+file:///repo/crates/aoidos-xtask#aoidos-xtask@0.1.0"
            ],
            "packages": [
                {
                    "id": "path+file:///repo/crates/aoidos-platform#aoidos-platform@0.1.0",
                    "name": "aoidos-platform",
                    "manifest_path": "/repo/crates/aoidos-platform/Cargo.toml",
                    "dependencies": []
                },
                {
                    "id": "path+file:///repo/crates/aoidos-xtask#aoidos-xtask@0.1.0",
                    "name": "aoidos-xtask",
                    "manifest_path": "/repo/crates/aoidos-xtask/Cargo.toml",
                    "dependencies": [
                        {
                            "name": "aoidos-platform",
                            "path": "/repo/crates/aoidos-xtask/../aoidos-platform",
                            "kind": null,
                            "optional": false,
                            "target": null,
                            "rename": null
                        }
                    ]
                }
            ]
        });

        let workspace = parse_workspace_metadata(&raw)?;
        assert_eq!(workspace.packages.len(), 2);
        assert_eq!(
            workspace.packages[0].directory,
            PathBuf::from("/repo/crates/aoidos-platform")
        );
        assert_eq!(
            workspace.workspace_dependencies(&workspace.packages[1]),
            vec!["aoidos-platform"]
        );
        Ok(())
    }

    #[test]
    fn rejects_missing_workspace_member() {
        let missing_member = json!({
            "workspace_members": ["missing#0.1.0"],
            "packages": []
        });
        let error = parse_workspace_metadata(&missing_member)
            .err()
            .unwrap_or_default();
        assert!(
            error.contains("workspace member 在 packages 中缺失"),
            "实际错误：{error}"
        );
    }
}

#[cfg(test)]
#[path = "metadata/tests.rs"]
mod validation_tests;

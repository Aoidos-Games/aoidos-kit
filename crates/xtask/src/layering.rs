//! 使用 Cargo 元数据检查 `aoidos-kit` workspace 的分层边界与外部依赖红线。

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde_json::Value;

use crate::metadata::{
    self, DeclaredDependency, WorkspaceMetadata, required_array, required_string,
};
use crate::paths::{self, Project};

struct Layer {
    package: &'static str,
    rank: u8,
    allowed: &'static [&'static str],
    zero_dependencies: bool,
}

// 与 ai-docs/standards/layering.md 的允许边一同维护。
const LAYERS: &[Layer] = &[
    Layer {
        package: "aoidos-platform",
        rank: 1,
        allowed: &[],
        zero_dependencies: true,
    },
    Layer {
        package: "aoidos-foundation",
        rank: 1,
        allowed: &[],
        zero_dependencies: false,
    },
    Layer {
        package: "xtask",
        rank: 5,
        allowed: &["aoidos-platform"],
        zero_dependencies: false,
    },
];

const FORBIDDEN_ENGINE_PREFIXES: &[&str] = &["bevy", "slint", "wgpu", "ffmpeg-next"];
const FORBIDDEN_PRODUCT_PREFIXES: &[&str] = &["historia-", "echo-"];

struct Member<'a> {
    layer: &'a Layer,
    directory: PathBuf,
    dependencies: Vec<DeclaredDependency>,
}

pub(crate) fn check(project: &Project) -> crate::Result {
    let metadata = WorkspaceMetadata::load_no_deps(project)?;
    let validate = |error| format!("Cargo 分层检查失败：\n{error}");
    let members = map_workspace_members(metadata, LAYERS).map_err(validate)?;
    if validate_declared_edges(&members).map_err(validate)? {
        let resolved = metadata::load_raw(project, "--all-features")?;
        validate_resolved_edges(&members, &resolved).map_err(validate)?;
    }
    Ok(())
}

fn map_workspace_members<'a>(
    metadata: WorkspaceMetadata,
    layers: &'a [Layer],
) -> Result<BTreeMap<String, Member<'a>>, String> {
    let mut members = BTreeMap::new();
    for package in metadata.packages {
        let layer = layers
            .iter()
            .find(|layer| layer.package == package.name)
            .ok_or_else(|| {
                format!(
                    "workspace crate 未登记分层：{}（{}）",
                    package.name,
                    package.manifest_path.display()
                )
            })?;
        members.insert(
            package.id,
            Member {
                layer,
                directory: package.directory,
                dependencies: package.dependencies,
            },
        );
    }
    Ok(members)
}

fn validate_declared_edges(members: &BTreeMap<String, Member<'_>>) -> Result<bool, String> {
    let mut resolve_needed = false;
    let mut violations = Vec::new();
    for source in members.values() {
        for dependency in &source.dependencies {
            if let Some(violation) = direct_dependency_violation(source.layer, dependency) {
                violations.push(violation);
                continue;
            }
            let Some(destination) = members
                .values()
                .find(|member| member.layer.package == dependency.name)
            else {
                continue;
            };
            let Some(path) = dependency.path.as_deref() else {
                resolve_needed = true;
                continue;
            };
            if paths::normalize_path(path) == paths::normalize_path(&destination.directory)
                && let Some(violation) = edge_violation(
                    source.layer,
                    destination.layer,
                    dependency.kind.as_deref(),
                    dependency.target.as_deref(),
                    Some(dependency),
                )
            {
                violations.push(violation);
            }
        }
    }
    if violations.is_empty() {
        Ok(resolve_needed)
    } else {
        Err(violations.join("\n"))
    }
}

fn validate_resolved_edges(
    members: &BTreeMap<String, Member<'_>>,
    resolved: &Value,
) -> Result<(), String> {
    let mut violations = Vec::new();
    for node in required_array(&resolved["resolve"], "nodes")? {
        let id = required_string(node, "id")?;
        let Some(source) = members.get(id) else {
            continue;
        };
        for edge in required_array(node, "deps")? {
            let destination_id = required_string(edge, "pkg")?;
            let Some(destination) = members.get(destination_id) else {
                continue;
            };
            let alias = required_string(edge, "name")?;
            for kind in required_array(edge, "dep_kinds")? {
                let kind_name = kind["kind"].as_str();
                let target = kind["target"].as_str();
                let declaration = source.dependencies.iter().find(|declaration| {
                    declaration.name == destination.layer.package
                        && declaration.kind.as_deref() == kind_name
                        && declaration.target.as_deref() == target
                        && declaration
                            .rename
                            .as_deref()
                            .is_none_or(|name| name.replace('-', "_") == alias)
                });
                if let Some(violation) = edge_violation(
                    source.layer,
                    destination.layer,
                    kind_name,
                    target,
                    declaration,
                ) {
                    violations.push(violation);
                }
            }
        }
    }
    if violations.is_empty() {
        Ok(())
    } else {
        Err(violations.join("\n"))
    }
}

fn direct_dependency_violation(source: &Layer, dependency: &DeclaredDependency) -> Option<String> {
    let destination = dependency.name.as_str();
    let is_forbidden_engine = FORBIDDEN_ENGINE_PREFIXES.iter().any(|prefix| {
        destination == *prefix
            || destination.starts_with(&format!("{prefix}_"))
            || destination.starts_with(&format!("{prefix}-"))
    });
    let is_forbidden_product = FORBIDDEN_PRODUCT_PREFIXES
        .iter()
        .any(|prefix| destination.starts_with(prefix));

    let reason = if source.zero_dependencies {
        "零依赖基础 crate 禁止声明任何外部或工作区依赖"
    } else if is_forbidden_product {
        "aoidos-kit 禁止反向依赖产品或业务层 crate"
    } else if source.rank <= 3 && is_forbidden_engine {
        "L1–L3 基础与核心层禁止依赖渲染/UI/媒体引擎框架"
    } else {
        return None;
    };
    let description = dependency_description(
        dependency.kind.as_deref(),
        dependency.target.as_deref(),
        Some(dependency),
    );
    Some(format!(
        "禁止的直接依赖：{} (L{}) -> {destination}（{description}）：{reason}",
        source.package, source.rank,
    ))
}

fn edge_violation(
    source: &Layer,
    destination: &Layer,
    kind: Option<&str>,
    target: Option<&str>,
    declaration: Option<&DeclaredDependency>,
) -> Option<String> {
    let reason = if source.rank <= destination.rank {
        "依赖必须指向严格更低的等级"
    } else if !source.allowed.contains(&destination.package) {
        "依赖边未登记"
    } else {
        return None;
    };
    let description = dependency_description(kind, target, declaration);
    Some(format!(
        "禁止的 workspace 依赖边：{} (L{}) -> {} (L{})（{description}）：{reason}",
        source.package, source.rank, destination.package, destination.rank,
    ))
}

fn dependency_description(
    kind: Option<&str>,
    target: Option<&str>,
    declaration: Option<&DeclaredDependency>,
) -> String {
    let mut description = kind.unwrap_or("normal").to_owned();
    if declaration.is_some_and(|value| value.optional) {
        description.push_str(", optional");
    }
    if let Some(target) = target {
        description.push_str(", target = ");
        description.push_str(target);
    }
    if let Some(alias) = declaration.and_then(|value| value.rename.as_deref()) {
        description.push_str(", rename = ");
        description.push_str(alias);
    }
    description
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{LAYERS, map_workspace_members, validate_declared_edges};
    use crate::metadata::parse_workspace_metadata;

    fn validate_fixture(raw: &serde_json::Value) -> Result<(), String> {
        let metadata = parse_workspace_metadata(raw)?;
        let members = map_workspace_members(metadata, LAYERS)?;
        validate_declared_edges(&members).map(|_| ())
    }

    #[test]
    fn accepts_valid_kit_workspace_graph() {
        let raw = json!({
            "workspace_members": [
                "platform#0.1.0",
                "foundation#0.1.0",
                "xtask#0.1.0"
            ],
            "packages": [
                {
                    "id": "platform#0.1.0",
                    "name": "aoidos-platform",
                    "manifest_path": "/repo/crates/aoidos-platform/Cargo.toml",
                    "dependencies": []
                },
                {
                    "id": "foundation#0.1.0",
                    "name": "aoidos-foundation",
                    "manifest_path": "/repo/crates/aoidos-foundation/Cargo.toml",
                    "dependencies": [
                        { "name": "glam", "path": null, "kind": null, "optional": false }
                    ]
                },
                {
                    "id": "xtask#0.1.0",
                    "name": "xtask",
                    "manifest_path": "/repo/crates/xtask/Cargo.toml",
                    "dependencies": [
                        { "name": "aoidos-platform", "path": "/repo/crates/aoidos-platform", "kind": null, "optional": false },
                        { "name": "serde_json", "path": null, "kind": null, "optional": false }
                    ]
                }
            ]
        });
        assert_eq!(validate_fixture(&raw), Ok(()));
    }

    #[test]
    fn rejects_external_dependency_in_zero_dep_platform() {
        let raw = json!({
            "workspace_members": ["platform#0.1.0"],
            "packages": [
                {
                    "id": "platform#0.1.0",
                    "name": "aoidos-platform",
                    "manifest_path": "/repo/crates/aoidos-platform/Cargo.toml",
                    "dependencies": [
                        { "name": "serde", "path": null, "kind": null, "optional": true }
                    ]
                }
            ]
        });
        let error = validate_fixture(&raw).err().unwrap_or_default();
        assert!(error.contains("零依赖基础 crate"), "实际错误：{error}");
    }

    #[test]
    fn rejects_engine_or_product_dependency_and_same_rank_edge() {
        let raw = json!({
            "workspace_members": ["platform#0.1.0", "foundation#0.1.0"],
            "packages": [
                {
                    "id": "platform#0.1.0",
                    "name": "aoidos-platform",
                    "manifest_path": "/repo/crates/aoidos-platform/Cargo.toml",
                    "dependencies": []
                },
                {
                    "id": "foundation#0.1.0",
                    "name": "aoidos-foundation",
                    "manifest_path": "/repo/crates/aoidos-foundation/Cargo.toml",
                    "dependencies": [
                        { "name": "bevy_math", "path": null, "kind": null, "optional": false },
                        { "name": "historia-core", "path": null, "kind": null, "optional": false },
                        { "name": "aoidos-platform", "path": "/repo/crates/aoidos-platform", "kind": null, "optional": false }
                    ]
                }
            ]
        });
        let error = validate_fixture(&raw).err().unwrap_or_default();
        assert!(error.contains("bevy_math"), "实际错误：{error}");
        assert!(error.contains("historia-core"), "实际错误：{error}");
        assert!(error.contains("严格更低的等级"), "实际错误：{error}");
    }

    #[test]
    fn rejects_unregistered_workspace_crate() {
        let raw = json!({
            "workspace_members": ["mystery#0.1.0"],
            "packages": [
                {
                    "id": "mystery#0.1.0",
                    "name": "aoidos-mystery",
                    "manifest_path": "/repo/crates/aoidos-mystery/Cargo.toml",
                    "dependencies": []
                }
            ]
        });
        let error = validate_fixture(&raw).err().unwrap_or_default();
        assert!(error.contains("未登记分层"), "实际错误：{error}");
    }
}

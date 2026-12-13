use std::collections::BTreeMap;
use std::path::PathBuf;

use serde_json::json;

use super::{
    LayerSpec, LayeringPolicy, Member, direct_dependency_violation, map_workspace_members,
    validate_declared_edges, validate_resolved_edges,
};
use crate::metadata::{DeclaredDependency, WorkspaceMetadata, WorkspacePackage};

const LAYERS: &[LayerSpec] = &[
    LayerSpec {
        package: "aoidos-platform",
        rank: 1,
        allowed: &[],
        zero_required_dependencies: true,
    },
    LayerSpec {
        package: "aoidos-foundation",
        rank: 2,
        allowed: &["aoidos-platform"],
        zero_required_dependencies: false,
    },
    LayerSpec {
        package: "consumer",
        rank: 4,
        allowed: &["aoidos-foundation"],
        zero_required_dependencies: false,
    },
    LayerSpec {
        package: "xtask",
        rank: 5,
        allowed: &["aoidos-foundation"],
        zero_required_dependencies: false,
    },
];

const POLICY: LayeringPolicy = LayeringPolicy {
    layers: LAYERS,
    forbidden_engine_prefixes: &["bevy", "ffmpeg-next"],
    max_engine_free_rank: 3,
    engine_adapters: &["consumer"],
    forbidden_product_prefixes: &["historia-", "echo-"],
};

fn package(id: &str, name: &str, dependencies: Vec<DeclaredDependency>) -> WorkspacePackage {
    let directory = PathBuf::from(format!("/repo/crates/{name}"));
    WorkspacePackage {
        id: id.to_owned(),
        name: name.to_owned(),
        manifest_path: directory.join("Cargo.toml"),
        directory,
        targets: Vec::new(),
        dependencies,
    }
}

fn dependency(name: &str, path: Option<&str>) -> DeclaredDependency {
    DeclaredDependency {
        name: name.to_owned(),
        path: path.map(PathBuf::from),
        kind: None,
        optional: false,
        target: None,
        rename: None,
    }
}

fn members_with_edge() -> Result<BTreeMap<String, Member<'static>>, String> {
    map_workspace_members(
        WorkspaceMetadata {
            packages: vec![
                package("p", "aoidos-platform", vec![]),
                package(
                    "f",
                    "aoidos-foundation",
                    vec![dependency(
                        "aoidos-platform",
                        Some("/repo/crates/aoidos-platform"),
                    )],
                ),
                package(
                    "c",
                    "consumer",
                    vec![dependency(
                        "aoidos-foundation",
                        Some("/repo/crates/aoidos-foundation"),
                    )],
                ),
            ],
        },
        LAYERS,
    )
}

#[test]
fn rejects_unregistered_members_with_manifest_context() -> Result<(), String> {
    let result = map_workspace_members(
        WorkspaceMetadata {
            packages: vec![package("unknown#1", "new-crate", vec![])],
        },
        LAYERS,
    );
    let error = match result {
        Err(error) => error,
        Ok(_) => return Err("unregistered member unexpectedly passed".to_owned()),
    };
    let manifest = package("unknown#1", "new-crate", vec![])
        .manifest_path
        .display()
        .to_string();
    assert!(error.contains("new-crate"), "actual error: {error}");
    assert!(error.contains(&manifest));
    Ok(())
}

#[test]
fn declared_workspace_paths_are_normalized_and_only_unknown_path_needs_resolve()
-> Result<(), String> {
    let mut metadata = WorkspaceMetadata {
        packages: vec![
            package("p", "aoidos-platform", vec![]),
            package(
                "f",
                "aoidos-foundation",
                vec![dependency(
                    "aoidos-platform",
                    Some("/repo/crates/other/../aoidos-platform"),
                )],
            ),
        ],
    };
    let members = map_workspace_members(metadata.clone(), LAYERS)?;
    assert_eq!(validate_declared_edges(&members, &POLICY), Ok(false));

    metadata.packages[1].dependencies[0].path = None;
    let members = map_workspace_members(metadata, LAYERS)?;
    assert_eq!(validate_declared_edges(&members, &POLICY), Ok(true));
    Ok(())
}

#[test]
fn direct_dependency_redlines_check_prefix_boundaries_and_dependency_kind() -> Result<(), String> {
    let platform = &LAYERS[0];
    for forbidden in ["bevy", "bevy_math", "bevy-math", "ffmpeg-next"] {
        let mut dep = dependency(forbidden, None);
        dep.optional = true;
        dep.kind = Some("build".to_owned());
        let error = match direct_dependency_violation(platform, &dep, &POLICY) {
            Some(error) => error,
            None => return Err(format!("{forbidden} should trigger the dependency redline")),
        };
        assert!(
            error.contains(forbidden) && error.contains("引擎框架"),
            "{error}"
        );
        assert!(error.contains("build"));
    }
    let mut unrelated = dependency("bevyish", None);
    unrelated.optional = true;
    assert_eq!(
        direct_dependency_violation(platform, &unrelated, &POLICY),
        None
    );
    assert_eq!(
        direct_dependency_violation(&LAYERS[2], &dependency("bevy", None), &POLICY),
        None
    );

    let xtask = &LAYERS[3];
    for forbidden in ["bevy", "bevy_math", "bevy-math"] {
        let error = direct_dependency_violation(xtask, &dependency(forbidden, None), &POLICY)
            .ok_or_else(|| format!("non-adapter L5 xtask should reject {forbidden}"))?;
        assert!(
            error.contains(forbidden) && error.contains("只有登记的引擎适配器 crate"),
            "{error}"
        );
    }

    // 即使错误地将低层级包列入 engine_adapters，max_engine_free_rank 红线仍然优先拦截。
    let misconfigured = LayeringPolicy {
        engine_adapters: &["aoidos-foundation"],
        ..POLICY
    };
    let error = direct_dependency_violation(&LAYERS[1], &dependency("bevy", None), &misconfigured)
        .ok_or_else(|| "low-rank crate must remain engine-free".to_owned())?;
    assert!(error.contains("底层基础与核心 crate"), "{error}");
    Ok(())
}

#[test]
fn resolved_edges_report_rank_and_unregistered_edge_violations() -> Result<(), String> {
    let members = members_with_edge()?;
    let upward = json!({
        "resolve": { "nodes": [{ "id": "p", "deps": [{
            "pkg": "f", "name": "aoidos_foundation",
            "dep_kinds": [{ "kind": null, "target": null }]
        }] }] }
    });
    let error = match validate_resolved_edges(&members, &upward) {
        Err(error) => error,
        Ok(()) => return Err("higher-ranked dependency unexpectedly passed".to_owned()),
    };
    assert!(error.contains("严格更低的等级"), "actual error: {error}");

    let undeclared = json!({
        "resolve": { "nodes": [{ "id": "c", "deps": [{
            "pkg": "p", "name": "unexpected_alias",
            "dep_kinds": [{ "kind": "dev", "target": "cfg(unix)" }]
        }] }] }
    });
    let error = match validate_resolved_edges(&members, &undeclared) {
        Err(error) => error,
        Ok(()) => return Err("undeclared workspace edge unexpectedly passed".to_owned()),
    };
    assert!(error.contains("依赖边未登记"), "actual error: {error}");
    assert!(error.contains("dev, target = cfg(unix)"));
    Ok(())
}

#[test]
fn resolved_edges_skip_nonmembers_and_allow_registered_dependencies() -> Result<(), String> {
    let members = members_with_edge()?;
    let raw = json!({
        "resolve": { "nodes": [
            { "id": "third-party", "deps": [{ "pkg": "p", "name": "unused", "dep_kinds": [] }] },
            { "id": "c", "deps": [{ "pkg": "f", "name": "aoidos_foundation",
                "dep_kinds": [{ "kind": null, "target": null }] }] }
        ] }
    });
    assert_eq!(validate_resolved_edges(&members, &raw), Ok(()));
    Ok(())
}

#[test]
fn resolved_metadata_shape_errors_name_the_missing_field() -> Result<(), String> {
    let members = members_with_edge()?;
    let nodes_error = validate_resolved_edges(&members, &json!({ "resolve": {} }))
        .err()
        .ok_or_else(|| "missing nodes unexpectedly passed".to_owned())?;
    assert_eq!(nodes_error, "metadata 字段 nodes 缺失或不是数组");
    let deps_error = validate_resolved_edges(
        &members,
        &json!({ "resolve": { "nodes": [{ "id": "f" }] } }),
    )
    .err()
    .ok_or_else(|| "missing deps unexpectedly passed".to_owned())?;
    assert_eq!(deps_error, "metadata 字段 deps 缺失或不是数组");
    let name_error = validate_resolved_edges(
        &members,
        &json!({ "resolve": { "nodes": [{ "id": "f", "deps": [{ "pkg": "p" }] }] } }),
    )
    .err()
    .ok_or_else(|| "missing name unexpectedly passed".to_owned())?;
    assert_eq!(name_error, "metadata 字段 name 缺失或不是字符串");
    Ok(())
}

#[test]
fn resolved_edge_keeps_matching_renamed_declaration_in_diagnostic() -> Result<(), String> {
    let mut members = members_with_edge()?;
    let mut declaration = dependency("aoidos-platform", None);
    declaration.optional = true;
    declaration.kind = Some("dev".into());
    declaration.target = Some("cfg(unix)".into());
    declaration.rename = Some("portable-base".into());
    members
        .get_mut("c")
        .ok_or("缺少测试成员")?
        .dependencies
        .push(declaration);
    let raw = json!({"resolve": {"nodes": [{"id":"c","deps":[{
        "pkg":"p","name":"portable_base","dep_kinds":[{"kind":"dev","target":"cfg(unix)"}]
    }]}]}});
    let Err(error) = validate_resolved_edges(&members, &raw) else {
        return Err("未登记的依赖边应被拒绝".into());
    };
    for field in ["optional", "cfg(unix)", "portable-base"] {
        assert!(error.contains(field), "{error}");
    }
    Ok(())
}

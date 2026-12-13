use std::path::Path;

use serde_json::json;

use super::parse_workspace_metadata;

#[test]
fn invalid_workspace_records_identify_the_missing_field() {
    for (raw, field) in [
        (json!({"packages":[]}), "workspace_members"),
        (json!({"workspace_members": [7]}), "member id"),
        (json!({"workspace_members":[]}), "packages"),
    ] {
        let Err(error) = parse_workspace_metadata(&raw) else {
            panic!("应拒绝 {raw}")
        };
        assert!(error.contains(field), "{error}");
    }
}

#[test]
fn rejects_malformed_member_or_target_before_planning() {
    let member = json!({"id":"app", "name":"app", "manifest_path":"/repo/app/Cargo.toml"});
    for (key, value, field) in [
        ("name", json!(null), "name"),
        ("manifest_path", json!("/"), "父目录"),
        ("targets", json!(null), "targets"),
        ("targets", json!([{}]), "src_path"),
        ("dependencies", json!({}), "dependencies"),
        ("dependencies", json!([{}]), "name"),
    ] {
        let mut broken = member.clone();
        broken[key] = value;
        let raw = json!({"workspace_members":["app"],"packages":[broken]});
        let Err(error) = parse_workspace_metadata(&raw) else {
            panic!("应拒绝 {raw}")
        };
        assert!(error.contains(field), "{error}");
    }
}

#[test]
fn keeps_target_and_rename_metadata_but_excludes_external_namesakes() -> Result<(), String> {
    let workspace = parse_workspace_metadata(&json!({
        "workspace_members": ["base", "app"],
        "packages": [
            {"id":"external"},
            {"id":"base", "name":"base", "manifest_path":"/repo/base/Cargo.toml"},
            {"id":"app", "name":"app", "manifest_path":"/repo/app/Cargo.toml",
             "targets":[{"src_path":"/repo/shared/hook.rs"}],
             "dependencies":[
                 {"name":"base", "path":"/repo/app/../base", "kind":"build",
                  "target":"cfg(unix)", "optional":true, "rename":"portable"},
                 {"name":"base", "path":"/elsewhere/base"},
                 {"name":"base", "path":null},
                 {"name":"external", "path":"/repo/external"}
             ]}
        ]
    }))?;
    let [base, app] = workspace.packages.as_slice() else {
        return Err("成员集合包含了工作区外部的包".into());
    };
    assert!(workspace.workspace_dependencies(base).is_empty());
    assert_eq!(workspace.workspace_dependencies(app), ["base"]);
    assert_eq!(app.targets, [Path::new("/repo/shared/hook.rs")]);
    let dependency = &app.dependencies[0];
    assert_eq!(dependency.kind.as_deref(), Some("build"));
    assert_eq!(dependency.target.as_deref(), Some("cfg(unix)"));
    assert_eq!(dependency.rename.as_deref(), Some("portable"));
    assert!(dependency.optional);
    assert!(!app.dependencies[1].optional);
    Ok(())
}

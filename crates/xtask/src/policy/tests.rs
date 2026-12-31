//! 以实际目标清单验证增量选择，不启动外部工具链。

use super::*;

#[test]
fn miri_selects_only_requested_libraries_and_owned_binaries() -> Result {
    with_miri_targets(Some("aoidos-media"), |spec| {
        assert_eq!(spec.lib_packages, ["aoidos-media"]);
        assert!(spec.bin_targets.is_empty());
        Ok(())
    })?;
    with_miri_targets(Some("xtask"), |spec| {
        assert!(spec.lib_packages.is_empty());
        assert_eq!(
            spec.bin_targets,
            [("xtask", "xtask"), ("xtask", "kit-git-hook")]
        );
        Ok(())
    })?;
    with_miri_targets(Some("xtask,aoidos-foundation,aoidos-platform"), |spec| {
        assert_eq!(spec.lib_packages, ["aoidos-platform", "aoidos-foundation"]);
        assert_eq!(spec.bin_targets, MIRI_SPEC.bin_targets);
        Ok(())
    })
}

#[test]
fn default_and_full_plans_cover_every_member() -> Result {
    let all = LAYERING_POLICY
        .layers
        .iter()
        .map(|layer| layer.package)
        .collect::<Vec<_>>()
        .join(",");
    for selection in [None, Some(all.as_str())] {
        with_miri_targets(selection, |spec| {
            assert_eq!(spec.lib_packages, MIRI_SPEC.lib_packages);
            assert_eq!(spec.bin_targets, MIRI_SPEC.bin_targets);
            Ok(())
        })?;
    }
    Ok(())
}

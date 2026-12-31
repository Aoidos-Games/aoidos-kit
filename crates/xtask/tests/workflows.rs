//! 校验跨文件的版本和缓存交接，工作流语法由 actionlint 检查。

use yuki_xtask::Result;

const MANIFEST: &str = include_str!("../../../Cargo.toml");
const CI: &str = include_str!("../../../.github/workflows/ci.yml");
const INSTALL: &str = include_str!("../../../.github/actions/linux-apt-install/action.yml");

#[test]
fn regular_ci_uses_linux_and_full_diagnostics_keep_both_media_targets() -> Result {
    let mut matrices = 0;
    for line in CI.lines().map(str::trim) {
        if let Some(runner) = line.strip_prefix("runs-on: ") {
            assert!(
                matches!(runner, "ubuntu-24.04" | "${{ matrix.runner }}"),
                "{line}"
            );
        }
        if let Some(matrix) = line.strip_prefix("runner: ") {
            if matrix == "*runners" {
                continue;
            }
            let (full, regular) = matrix.split_once(" || ").ok_or("缺少普通 CI 平台")?;
            let targets = if matrix.starts_with("&runners ") {
                r#"["ubuntu-24.04","windows-2025","macos-26"]"#
            } else {
                r#"["ubuntu-24.04","macos-26"]"#
            };
            assert!(
                full.ends_with(&format!("inputs.full-quality && '{targets}'")),
                "{line}"
            );
            assert_eq!(regular, r#"'["ubuntu-24.04"]') }}"#);
            matrices += 1;
        }
    }
    assert_eq!(matrices, 2);
    let (_, native) = CI.split_once("  native-media:").ok_or("缺少原生回归")?;
    assert!(native.contains("matrix.runner == 'macos-26' && 'macos-arm64' || 'linux-x64'"));
    assert!(
        native.contains("hashFiles(format('.github/scripts/media-{0}.sha256', env.SDK_TARGET))")
    );
    assert!(
        native.contains("checksums=\"$GITHUB_WORKSPACE/.github/scripts/media-$SDK_TARGET.sha256\"")
    );
    Ok(())
}

#[test]
fn cargo_and_shared_actions_pin_one_yuki_revision() -> Result {
    let revision = |name: &str| {
        MANIFEST
            .lines()
            .find(|line| line.starts_with(&format!("{name} = ")))
            .and_then(|line| line.split_once("rev = \""))
            .and_then(|(_, tail)| tail.split_once('"'))
            .map(|(rev, _)| rev)
            .ok_or_else(|| format!("缺少 {name} 的完整 rev"))
    };
    let rev = revision("yuki-platform")?;
    assert_eq!(revision("yuki-xtask")?, rev);
    assert_eq!(rev.len(), 40);
    assert!(rev.bytes().all(|b| b.is_ascii_hexdigit()));
    for yaml in [CI, INSTALL] {
        let actions = yaml
            .lines()
            .filter_map(|line| line.split_once("uses: Yuki-Nagori/yuki-kit/"))
            .map(|(_, reference)| reference);
        for action in actions {
            let (_, pin) = action.split_once('@').ok_or("共享 Action 缺少固定提交")?;
            assert_eq!(pin.split_whitespace().next(), Some(rev), "{action}");
        }
    }
    assert!(INSTALL.contains("/linux-apt-install@"));
    assert!(INSTALL.contains("packages: ${{ inputs.packages }}"));
    Ok(())
}

fn in_order(mut source: &str, markers: &[&str]) -> Result {
    for marker in markers {
        (_, source) = source
            .split_once(marker)
            .ok_or_else(|| format!("找不到预期步骤或顺序不符：{marker}"))?;
    }
    Ok(())
}

#[test]
fn test_jobs_share_a_bounded_cache_and_reuse_the_restored_key() -> Result {
    in_order(
        CI,
        &[
            "  test-l1:",
            "steps: &tests",
            "/rust-deps-cache@",
            "id: sccache",
            "/rust-sccache@",
            "selection: ${{ matrix.package }}",
            "size: 128M",
            "cargo test-rust",
            "if: success()",
            "/rust-sccache@",
            "mode: save",
            "key: ${{ steps.sccache.outputs.key }}",
            "cache-hit: ${{ steps.sccache.outputs.cache-hit }}",
            "  test-l2:",
            "steps: *tests",
        ],
    )?;
    assert_eq!(CI.matches("/rust-sccache@").count(), 2);
    Ok(())
}

#[test]
fn miri_consumes_the_affected_package_union() -> Result {
    in_order(
        CI,
        &[
            "  scope:",
            "packages: ${{ steps.plan.outputs.packages }}",
            "  miri:",
            "if: needs.scope.outputs.miri == 'true'",
            "PACKAGES: ${{ join(fromJSON(needs.scope.outputs.packages), ',') }}",
            r#"cargo ub-check --isolated --packages="$PACKAGES" ${{ github.event_name == 'pull_request' && !inputs.full-quality && '--quick' || '' }}"#,
            "  native-media:",
        ],
    )
}

#[test]
fn nightly_and_native_sdk_publish_only_after_success() -> Result {
    for (job, restore, producer) in [
        ("  miri:", "restore", "miri-provision"),
        ("  native-media:", "sdk-cache", "native-sdk"),
    ] {
        in_order(
            CI,
            &[
                job,
                &format!("id: {restore}"),
                "/path-cache@",
                &format!("id: {producer}"),
                "github.ref == 'refs/heads/main'",
                "/path-cache@",
                "mode: save",
                &format!("steps.{restore}.outputs.cache-hit"),
                &format!("steps.{producer}.outcome == 'success'"),
            ],
        )?;
    }
    Ok(())
}

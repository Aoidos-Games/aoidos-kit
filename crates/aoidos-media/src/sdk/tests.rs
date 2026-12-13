use super::*;

#[test]
fn parses_all_sdk_names_and_rejects_unpublished_values() -> Result<(), MediaError> {
    for target in [
        SdkTarget::WinX64,
        SdkTarget::LinuxX64,
        SdkTarget::MacOsArm64,
    ] {
        assert_eq!(SdkTarget::parse(target.as_str())?, target);
    }
    assert_eq!(SdkTarget::parse(" linux-x64 ")?, SdkTarget::LinuxX64);
    assert!(matches!(
        SdkTarget::parse("macos-x64"),
        Err(MediaError::UnsupportedTarget(target)) if target == "macos-x64"
    ));

    let packages = [
        SdkPackage::Ffmpeg,
        SdkPackage::MediaBridge,
        SdkPackage::LibAss,
        SdkPackage::HarfBuzz,
        SdkPackage::FreeType,
        SdkPackage::FriBidi,
    ];
    for package in packages {
        assert_eq!(SdkPackage::parse(package.as_str())?, package);
    }
    assert_eq!(
        SdkPackage::Ffmpeg.archive_filename(SdkTarget::WinX64),
        "aoidos-sdk-ffmpeg-win-x64.zip"
    );
    assert_eq!(
        SdkPackage::LibAss.archive_filename(SdkTarget::MacOsArm64),
        "aoidos-sdk-libass-macos-arm64.tar.gz"
    );
    assert!(matches!(
        SdkPackage::parse("core"),
        Err(MediaError::UnsupportedPackage(name)) if name == "core"
    ));
    Ok(())
}

#[test]
fn sdk_target_mapping_requires_a_published_host_architecture() {
    assert_eq!(
        SdkTarget::from_host_and_arch(HostOs::Windows, "x86_64"),
        Some(SdkTarget::WinX64)
    );
    assert_eq!(
        SdkTarget::from_host_and_arch(HostOs::Linux, "x86_64"),
        Some(SdkTarget::LinuxX64)
    );
    assert_eq!(
        SdkTarget::from_host_and_arch(HostOs::Macos, "aarch64"),
        Some(SdkTarget::MacOsArm64)
    );
    for pair in [
        (HostOs::Windows, "aarch64"),
        (HostOs::Linux, "i686"),
        (HostOs::Macos, "x86_64"),
        (HostOs::Other, "x86_64"),
    ] {
        assert_eq!(SdkTarget::from_host_and_arch(pair.0, pair.1), None);
    }
    assert_eq!(
        SdkTarget::current(),
        SdkTarget::from_host_and_arch(aoidos_platform::host::HOST_OS, std::env::consts::ARCH)
    );
}

#[test]
fn lock_parser_reports_missing_or_invalid_metadata() {
    for (input, field) in [
        ("", "sdk_version"),
        ("sdk_version = \"\"\nabi_major = 1", "sdk_version"),
        ("sdk_version = \"1.0\"", "abi_major"),
        ("sdk_version = \"1.0\"\nabi_major = invalid", "abi_major"),
    ] {
        assert!(
            matches!(SdkLock::parse(input), Err(MediaError::InvalidSdkLock(reason)) if reason.contains(field)),
            "{input}"
        );
    }
}

#[test]
fn lock_parser_rejects_incomplete_artifacts_and_invalid_digests() {
    let header = "sdk_version = \"1.0\"\nabi_major = 1\n[media.linux-x64.ffmpeg]";
    let filename = "filename = \"aoidos-sdk-ffmpeg-linux-x64.tar.gz\"";
    for (body, field) in [
        (filename.to_owned(), "sha256"),
        (format!("sha256 = \"{}\"", "a".repeat(64)), "filename"),
        (
            format!("{filename}\nsha256 = \"{}\"", "g".repeat(64)),
            "sha256",
        ),
        (format!("{filename}\nsha256 = \"abc\""), "sha256"),
    ] {
        let input = format!("{header}\n{body}");
        assert!(
            matches!(SdkLock::parse(&input), Err(MediaError::InvalidSdkLock(reason)) if reason.contains(field)),
            "{input}"
        );
    }
}

#[test]
fn rejects_malformed_assignments_without_losing_the_line_number() {
    for suffix in [
        "not an assignment",
        "media = []",
        "[media..ffmpeg]",
        "other.key = 1",
        "[media.linux-x64.ffmpeg",
    ] {
        let input = format!("sdk_version = \"1.0\"\nabi_major = 1\n{suffix}");
        assert!(
            matches!(SdkLock::parse(&input), Err(MediaError::InvalidSdkLock(reason)) if reason.contains("第 3 行")),
            "{suffix}"
        );
    }
}

#[test]
fn sdk_layout_maps_platform_library_names() {
    let root = PathBuf::from("/opt/aoidos-sdk");
    let linux = SdkRuntimeLayout::new(&root, HostOs::Linux);
    assert_eq!(linux.sdk_root(), root);
    assert_eq!(linux.library_dir(), root.join("lib"));
    assert_eq!(linux.include_dir(), root.join("include"));
    assert_eq!(linux.shared_library_filename("custom"), "libcustom.so");

    let other = SdkRuntimeLayout::new(&root, HostOs::Other);
    assert_eq!(other.shared_library_filename("custom"), "libcustom.so");

    let windows = SdkRuntimeLayout::new(&root, HostOs::Windows);
    for (name, expected) in [
        ("avcodec", "avcodec-61.dll"),
        ("avutil", "avutil-59.dll"),
        ("avfilter", "avfilter-10.dll"),
        ("swresample", "swresample-5.dll"),
        ("swscale", "swscale-8.dll"),
        ("custom", "custom.dll"),
    ] {
        assert_eq!(windows.shared_library_filename(name), expected);
    }
}

#[cfg(not(miri))]
#[test]
fn windows_sdk_library_directory_prefers_bin_and_falls_back_to_lib() -> std::io::Result<()> {
    use std::fs;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct Scratch(PathBuf);
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    static NEXT_ID: AtomicU64 = AtomicU64::new(0);
    let root = std::env::temp_dir().join(format!(
        "aoidos-media-sdk-test-{}-{}",
        std::process::id(),
        NEXT_ID.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir(&root)?;
    let _scratch = Scratch(root.clone());
    fs::create_dir(root.join("lib"))?;

    let layout = SdkRuntimeLayout::new(&root, HostOs::Windows);
    assert_eq!(layout.library_dir(), root.join("lib"));
    fs::create_dir(root.join("bin"))?;
    assert_eq!(layout.library_dir(), root.join("bin"));
    Ok(())
}

#[test]
fn version_is_one_literal_and_hash_inside_quotes_is_data() -> Result<(), MediaError> {
    let lock = SdkLock::parse("sdk_version = \"1#dev\" # 注释\nabi_major = 1")?;
    assert_eq!(lock.sdk_version, "1#dev");
    for value in [
        r#""1""2""#,
        r#""1" "extra""#,
        r#""1\q""#,
        r#""unterminated"#,
    ] {
        let input = format!("sdk_version = {value}\nabi_major = 1");
        assert!(
            matches!(SdkLock::parse(&input), Err(MediaError::InvalidSdkLock(reason)) if reason.contains("第 1 行")),
            "{input}"
        );
    }
    Ok(())
}

#[test]
fn scalar_keys_cannot_also_be_tables() {
    let root = "sdk_version = \"1\"\nabi_major = 1\n";
    for suffix in [
        "[sdk_version]",
        "extra = 1\n[extra.child]",
        "[other]\nkey = 1\n[other.key]",
        "[other.key.child]\n[other]\nkey = 1",
    ] {
        assert!(
            matches!(SdkLock::parse(&format!("{root}{suffix}")), Err(MediaError::InvalidSdkLock(reason)) if reason.contains("冲突")),
            "{suffix}"
        );
    }
    assert!(SdkLock::parse(&format!("{root}[other.key.child]\n[other]\nkey2 = 1")).is_ok());
}

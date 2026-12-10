//! `aoidos-media` 构建脚本：仅在启用 `native-ffmpeg` 或 `native-libass` 时
//! 指向 `aoidos-sdk` 预编译动态库目录并发出链接指令；默认构建零本机依赖，
//! 无需安装 `libclang` 或 C++ 编译器。

use std::env;
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-env-changed=AOIDOS_SDK_DIR");
    println!("cargo:rerun-if-env-changed=AOIDOS_SDK_MEDIA_LIB_DIR");

    let enable_ffmpeg = env::var_os("CARGO_FEATURE_NATIVE_FFMPEG").is_some();
    let enable_libass = env::var_os("CARGO_FEATURE_NATIVE_LIBASS").is_some();
    if !enable_ffmpeg && !enable_libass {
        return;
    }

    if let Some(lib_dir) = resolve_sdk_lib_dir() {
        println!("cargo:rustc-link-search=native={}", lib_dir.display());
    }

    if enable_ffmpeg {
        println!("cargo:rustc-link-lib=dylib=avformat");
        println!("cargo:rustc-link-lib=dylib=avcodec");
        println!("cargo:rustc-link-lib=dylib=avutil");
        println!("cargo:rustc-link-lib=dylib=swresample");
    }

    if enable_libass {
        println!("cargo:rustc-link-lib=dylib=ass");
    }
}

fn resolve_sdk_lib_dir() -> Option<PathBuf> {
    if let Some(explicit) = env::var_os("AOIDOS_SDK_MEDIA_LIB_DIR") {
        return Some(PathBuf::from(explicit));
    }
    let sdk_root = env::var_os("AOIDOS_SDK_DIR").map(PathBuf::from)?;
    let lib_dir = sdk_root.join("lib");
    if lib_dir.is_dir() {
        Some(lib_dir)
    } else {
        Some(sdk_root)
    }
}

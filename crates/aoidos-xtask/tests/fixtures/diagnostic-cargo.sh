# 由 diagnostics.rs 写入临时目录。只响应被测调度器的外部命令。
case "$1" in
    miri)
        test -z "${MIRIFLAGS:-}"
        test "$MIRI_SYSROOT" = "$PWD/.toolchain/miri-sysroot/$RUSTUP_TOOLCHAIN"
        test "$CARGO_TARGET_DIR" = "$PWD/target/miri"
        ;;
    test)
        test "$CARGO_ENCODED_RUSTFLAGS" = -Zsanitizer=address
        test "$CARGO_ENCODED_RUSTDOCFLAGS" = -Zsanitizer=address
        test "$CARGO_TARGET_DIR" = "$PWD/target/asan"
        ;;
    metadata)
        echo '{"workspace_members":["demo"],"packages":[{"name":"demo","id":"demo","manifest_path":"/demo/Cargo.toml","targets":[{"kind":["lib"],"src_path":"/demo/src/lib.rs"}]}]}'
        ;;
    install)
        test "$5" = --root
        [ ! -f incomplete ] || exit 0
        /bin/mkdir -p "$6/bin"
        /bin/cat > "$6/bin/$7" <<'TOOL'
#!/bin/sh
set -eu
echo "${0##*/} $*" >> trace
if [ "$1" = llvm-cov ]; then
    test "$RUSTUP_TOOLCHAIN" = stable
    while [ "$1" != --output-path ]; do shift; done
    printf '{"data":[{"files":[{"filename":"/demo/src/lib.rs","summary":{"lines":%s}}]}]}' "$(/bin/cat lines)" > "$2"
fi
TOOL
        /bin/chmod +x "$6/bin/$7"
        ;;
    *) exit 42 ;;
esac

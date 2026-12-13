#!/usr/bin/env bash
# GitHub Actions 解析测试范围后复用同一套 Cargo 检查入口。
set -eo pipefail

read -r -a packages <<< "${KIT_TEST_PACKAGES:-}"
selected=()
for package in "${packages[@]}"; do
    selected+=(-p "$package")
done

case "${1:-}" in
    lint)
        cargo format --check
        if (( ${#selected[@]} == 0 )); then
            cargo lint --check
            cargo hooks check
        else
            cargo lint layering --check
            cargo clippy --locked "${selected[@]}" --all-features --all-targets -- -D warnings
            for package in "${packages[@]}"; do
                if [[ "$package" == xtask ]]; then
                    cargo hooks check
                    break
                fi
            done
        fi
        ;;
    test)
        if [[ "${KIT_FULL_QUALITY:-}" == true ]]; then
            cargo quality
            exit
        fi
        if (( ${#selected[@]} == 0 )); then
            selected=(--workspace)
        fi
        cargo test --locked "${selected[@]}"
        cargo run --locked --quiet -p xtask -- test-features "${packages[@]}"
        ;;
    *)
        printf 'Usage: %s <lint|test>\n' "$0" >&2
        exit 2
        ;;
esac

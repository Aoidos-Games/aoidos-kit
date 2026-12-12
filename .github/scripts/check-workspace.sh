#!/usr/bin/env bash
# GitHub Actions 解析测试范围后复用同一套 Cargo 检查入口。
set -eo pipefail

read -r -a packages <<< "${KIT_TEST_PACKAGES:-}"
read -r -a features <<< "${KIT_TEST_FEATURES:-}"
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
            features=(aoidos-platform aoidos-xtask)
        fi
        cargo test --locked "${selected[@]}"
        # 每个包单独启用 feature，保留其依赖的实际默认配置。
        for package in "${features[@]}"; do
            cargo test --locked -p "$package" --all-features
        done
        ;;
    *)
        printf 'Usage: %s <lint|test>\n' "$0" >&2
        exit 2
        ;;
esac

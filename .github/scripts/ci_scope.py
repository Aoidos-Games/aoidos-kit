"""由当前 PR 合并提交确定 Kit 的测试范围。"""

import argparse
import os
from pathlib import Path
import re
import subprocess


MODULES = {
    "aoidos-foundation": "foundation",
    "aoidos-media": "media",
    "aoidos-platform": "platform",
    "aoidos-xtask": "xtask",
    "xtask": "xtask",
}
FEATURE_PACKAGES = {"aoidos-platform", "aoidos-xtask"}
TEST_PLAN = re.compile(
    r"changed_files=([0-9]+)\n"
    r"full_scope=(true|false)\n"
    r"docs_only=(true|false)\n"
    r"hooks=(true|false)\n"
    r"packages=([A-Za-z0-9_,-]*)\n?"
)


def git(*args):
    return subprocess.check_output(["git", *args])


def merge_paths(expected_commit):
    commit = git("rev-parse", "--verify", "HEAD^{commit}").decode().strip()
    if not expected_commit or commit != expected_commit:
        raise ValueError("当前 HEAD 与 PR 事件的合并提交不一致")
    record = git("rev-list", "--parents", "-n", "1", commit).decode().split()
    if len(record) != 3 or record[0] != commit:
        raise ValueError("当前 PR 合并提交缺少两个可用的父提交")
    data = git("diff", "--no-ext-diff", "--name-only", "-z", "--no-renames", record[1], commit, "--")
    if data and not data.endswith(b"\0"):
        raise ValueError("Git 变更列表缺少路径结束符")
    return data.decode().split("\0")[:-1]


def classify(paths):
    roots = set()
    for path in paths:
        if path.endswith(".md") or path == "LICENSE":
            continue
        pieces = path.split("/")
        if (
            len(pieces) < 3
            or pieces[0] != "crates"
            or pieces[1] not in MODULES
            or pieces[-1] == "Cargo.toml"
        ):
            return "", []
        roots.add(pieces[1])
    modules = sorted({MODULES[crate] for crate in roots})
    return " ".join(modules), sorted(roots)


def plan_packages(output, roots):
    match = TEST_PLAN.fullmatch(output)
    if match is None:
        raise ValueError("cargo test-plan 输出格式无法识别")
    changed_files, full_scope, docs_only, _, package_list = match.groups()
    if full_scope == "true" or docs_only == "true":
        return []
    packages = package_list.split(",")
    selected = set(packages)
    if (
        int(changed_files) < len(roots)
        or len(selected) != len(packages)
        or not set(roots) <= selected <= MODULES.keys()
    ):
        raise ValueError("cargo test-plan 输出未覆盖直接改动的包，或包含未知包")
    return sorted(selected)


def emit(**values):
    lines = "".join(f"{name}={value}\n" for name, value in values.items())
    with Path(os.environ["GITHUB_OUTPUT"]).open("a", encoding="utf-8") as output:
        output.write(lines)


def plan(module, roots):
    if not roots or module.split() != sorted({MODULES[root] for root in roots}):
        return "", "", "true"

    output = subprocess.check_output(
        ["cargo", "run", "--locked", "--quiet", "-p", "xtask", "--", "test-plan", "--base", "HEAD^1"],
        text=True,
        encoding="utf-8",
    )
    packages = plan_packages(output, roots)
    features = sorted(FEATURE_PACKAGES.intersection(packages))
    # 目前可收缩的包均为 Miri 验证的库或定义 Miri 入口的 xtask。
    return " ".join(packages), " ".join(features), "true"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("phase", choices=["paths", "plan"])
    args = parser.parse_args()

    try:
        if args.phase == "paths":
            module, roots = classify(merge_paths(os.environ.get("GITHUB_SHA")))
            emit(module=module, roots=" ".join(roots))
            return

        module = os.environ.get("KIT_SCOPE_MODULE", "")
        roots = os.environ.get("KIT_SCOPE_ROOTS", "").split()
        packages, features, miri = plan(module, roots)
    except (KeyError, OSError, TypeError, ValueError, subprocess.CalledProcessError) as error:
        print(f"无法可靠缩小 CI 范围，使用全工作区：{error}")
        if args.phase == "paths":
            emit(module="", roots="")
            return
        packages, features, miri = "", "", "true"

    emit(packages=packages, features=features, miri=miri)
    summary = Path(os.environ["GITHUB_STEP_SUMMARY"])
    with summary.open("a", encoding="utf-8") as output:
        output.write(f"Kit CI 范围：**{module if packages else '全工作区'}**\n")
        if packages:
            output.write(f"\n测试包：`{packages}`\n")


if __name__ == "__main__":
    main()

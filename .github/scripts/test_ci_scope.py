import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

from ci_scope import classify, merge_paths, plan, plan_packages


class ScopeTests(unittest.TestCase):
    def test_crate_groups_merge_and_common_files_require_workspace(self):
        self.assertEqual(
            classify(["crates/aoidos-foundation/src/foundation.rs", "crates/aoidos-media/tests/字幕 name.rs"]),
            ("foundation media", ["aoidos-foundation", "aoidos-media"]),
        )
        self.assertEqual(classify(["README.md", "crates/xtask/src/main.rs"]), ("xtask", ["xtask"]))
        for path in ["Cargo.lock", "crates/aoidos-media/Cargo.toml", ".github/scripts/new.sh", "other"]:
            with self.subTest(path=path):
                self.assertEqual(classify(["crates/aoidos-media/src/ass.rs", path]), ("", []))

    def test_shared_planner_selects_packages_features_and_miri(self):
        output = (
            "changed_files=1\nfull_scope=false\ndocs_only=false\nhooks=false\n"
            "packages=aoidos-media,aoidos-platform,aoidos-xtask,xtask\n"
        )
        with patch("ci_scope.subprocess.check_output", return_value=output) as cargo:
            self.assertEqual(
                plan("platform", ["aoidos-platform"]),
                ("aoidos-media aoidos-platform aoidos-xtask xtask", "aoidos-platform aoidos-xtask", "true"),
            )
            cargo.assert_called_once_with(
                ["cargo", "run", "--locked", "--quiet", "-p", "xtask", "--", "test-plan", "--base", "HEAD^1"],
                text=True,
                encoding="utf-8",
            )
        output = "changed_files=1\nfull_scope=false\ndocs_only=false\nhooks=true\npackages=xtask\n"
        with patch("ci_scope.subprocess.check_output", return_value=output):
            self.assertEqual(plan("xtask", ["xtask"]), ("xtask", "", "true"))

    def test_unrecognized_or_incomplete_plan_never_returns_partial_scope(self):
        header = "changed_files=1\nfull_scope=false\ndocs_only=false\nhooks=false\n"
        for output in [
            "",
            header + "packages=aoidos-media\n",
            header + "packages=aoidos-platform,other\n",
            header + "packages=aoidos-platform,aoidos-platform\n",
            header + "packages=aoidos-platform\nextra=data\n",
        ]:
            with self.subTest(output=output), self.assertRaises(ValueError):
                plan_packages(output, ["aoidos-platform"])

    def test_full_scope_or_docs_result_is_not_used_to_narrow_ci(self):
        header = "changed_files=1\nfull_scope={}\ndocs_only={}\nhooks=false\n"
        for full, docs in [("true", "false"), ("false", "true")]:
            with self.subTest(full=full, docs=docs):
                output = header.format(full, docs) + "packages=aoidos-platform\n"
                self.assertEqual(plan_packages(output, ["aoidos-platform"]), [])
        with patch("ci_scope.subprocess.check_output") as cargo:
            self.assertEqual(plan("", []), ("", "", "true"))
            cargo.assert_not_called()

    def test_rename_keeps_old_path_across_shallow_pr_merge(self):
        with tempfile.TemporaryDirectory() as directory:
            source = Path(directory, "source")
            source.mkdir()

            def git(*args, cwd=source):
                return subprocess.check_output(["git", *args], cwd=cwd, stderr=subprocess.PIPE)

            git("init", "-b", "main")
            git("config", "user.name", "CI Test")
            git("config", "user.email", "ci@example.invalid")
            old_path = "crates/aoidos-media/src/字幕 space.rs"
            old_file = source / old_path
            old_file.parent.mkdir(parents=True)
            old_file.write_text("source to rename\n", encoding="utf-8")
            git("add", ".")
            git("commit", "-m", "base")
            git("switch", "-c", "pr")
            git("mv", old_path, "renamed.md")
            git("commit", "-m", "rename")
            git("switch", "main")
            git("merge", "--no-ff", "pr", "-m", "synthetic PR merge")

            checkout = Path(directory, "checkout")
            git("clone", "--depth", "2", source.as_uri(), str(checkout))
            commit = git("rev-parse", "HEAD", cwd=checkout).decode().strip()
            original = Path.cwd()
            try:
                os.chdir(checkout)
                self.assertCountEqual(merge_paths(commit), [old_path, "renamed.md"])
                self.assertEqual(classify(merge_paths(commit)), ("media", ["aoidos-media"]))
                with self.assertRaises(ValueError):
                    merge_paths("incorrect-commit")
            finally:
                os.chdir(original)

    def test_optional_features_use_a_separate_cargo_process_per_package(self):
        script = Path(__file__).with_name("check-workspace.sh")
        with tempfile.TemporaryDirectory() as directory:
            cargo = Path(directory, "cargo")
            cargo.write_text('#!/bin/sh\nprintf "%s\\n" "$*"\n', encoding="utf-8")
            cargo.chmod(0o755)
            env = os.environ | {
                "PATH": f"{directory}{os.pathsep}{os.environ['PATH']}",
                "KIT_FULL_QUALITY": "false",
                "KIT_TEST_PACKAGES": "aoidos-platform aoidos-xtask",
                "KIT_TEST_FEATURES": "aoidos-platform aoidos-xtask",
            }
            output = subprocess.check_output(["bash", str(script), "test"], env=env, text=True)
            self.assertEqual(
                output.splitlines(),
                [
                    "test --locked -p aoidos-platform -p aoidos-xtask",
                    "test --locked -p aoidos-platform --all-features",
                    "test --locked -p aoidos-xtask --all-features",
                ],
            )

    def test_incomplete_change_read_never_returns_a_partial_scope(self):
        with patch("ci_scope.git", side_effect=[b"head", b"head base pr", b"truncated"]):
            with self.assertRaises(ValueError):
                merge_paths("head")

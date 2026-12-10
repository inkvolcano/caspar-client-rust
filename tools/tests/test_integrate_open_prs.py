"""Tests for tools/ci/integrate-open-prs.py (work item 361): the merge rules,
conflict pairs, failure probes and the issue body, on throwaway git repos.

    python3 -I -m unittest discover -s tools/tests
"""

import importlib.util
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

TOOLS = Path(__file__).resolve().parent.parent
spec = importlib.util.spec_from_file_location("integrate", TOOLS / "ci" / "integrate-open-prs.py")
integrate = importlib.util.module_from_spec(spec)
sys.modules["integrate"] = integrate
spec.loader.exec_module(integrate)

ENV = {**os.environ, "GIT_AUTHOR_NAME": "t", "GIT_AUTHOR_EMAIL": "t@example.invalid",
       "GIT_COMMITTER_NAME": "t", "GIT_COMMITTER_EMAIL": "t@example.invalid"}
os.environ.update({k: ENV[k] for k in ENV if k.startswith("GIT_")})


def sh(cwd, *args):
    return subprocess.run(args, cwd=cwd, check=True, capture_output=True, text=True, env=ENV).stdout


class Repo:
    def __init__(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.path = Path(self.tmp.name)
        sh(self.path, "git", "init", "-q", "-b", "main")
        sh(self.path, "git", "config", "commit.gpgsign", "false")
        self.write({"crates/a/src/lib.rs": "fn a() {}\nfn b() {}\n",
                    "crates/b/src/lib.rs": "fn x() {}\n",
                    "DIFFERENCES.md": "# Differences\n\n- one\n",
                    "Cargo.lock": "version = 3\n"})
        self.commit("base")

    def write(self, files):
        for name, text in files.items():
            p = self.path / name
            p.parent.mkdir(parents=True, exist_ok=True)
            p.write_text(text)

    def commit(self, msg):
        sh(self.path, "git", "add", "-A")
        sh(self.path, "git", "commit", "-q", "-m", msg)
        return sh(self.path, "git", "rev-parse", "HEAD").strip()

    def branch(self, name, files, base="main"):
        sh(self.path, "git", "checkout", "-q", "-B", name, base)
        self.write(files)
        sha = self.commit(name)
        sh(self.path, "git", "checkout", "-q", "main")
        return sha

    def pr(self, number, files, base="main"):
        sha = self.branch(f"pr{number}", files, base)
        return integrate.Pr(number=number, title=f"PR {number}", ref=f"pr{number}", sha=sha)


MEMBERS = {"a": "crates/a", "b": "crates/b"}


class MergeRules(unittest.TestCase):
    def setUp(self):
        self.repo = Repo()
        self.git = integrate.Git(self.repo.path)

    def tearDown(self):
        self.repo.tmp.cleanup()

    def test_markdown_conflicts_are_a_union_and_lockfile_keeps_ours(self):
        p1 = self.repo.pr(1, {"DIFFERENCES.md": "# Differences\n\n- one\n- from 1\n", "Cargo.lock": "version = 3\n# 1\n"})
        p2 = self.repo.pr(2, {"DIFFERENCES.md": "# Differences\n\n- one\n- from 2\n", "Cargo.lock": "version = 3\n# 2\n"})
        sh(self.repo.path, "git", "checkout", "-q", "-B", "work", "main")
        self.assertEqual(integrate.merge_ref(self.git, p1.sha, "m1"), [])
        self.assertEqual(integrate.merge_ref(self.git, p2.sha, "m2"), [])
        md = (self.repo.path / "DIFFERENCES.md").read_text()
        self.assertIn("- from 1", md)
        self.assertIn("- from 2", md)
        self.assertNotIn("<<<<<<<", md)
        self.assertEqual((self.repo.path / "Cargo.lock").read_text(), "version = 3\n# 1\n")

    def test_code_conflict_aborts_and_leaves_head(self):
        p1 = self.repo.pr(1, {"crates/a/src/lib.rs": "fn a() { 1 }\nfn b() {}\n"})
        p2 = self.repo.pr(2, {"crates/a/src/lib.rs": "fn a() { 2 }\nfn b() {}\n"})
        sh(self.repo.path, "git", "checkout", "-q", "-B", "work", "main")
        integrate.merge_ref(self.git, p1.sha, "m1")
        head = sh(self.repo.path, "git", "rev-parse", "HEAD")
        self.assertEqual(integrate.merge_ref(self.git, p2.sha, "m2"), ["crates/a/src/lib.rs"])
        self.assertEqual(sh(self.repo.path, "git", "rev-parse", "HEAD"), head)
        self.assertEqual(sh(self.repo.path, "git", "status", "--porcelain"), "")

    def test_tree_conflicts_ignore_resolvable_files(self):
        p1 = self.repo.pr(1, {"DIFFERENCES.md": "x\n"})
        p2 = self.repo.pr(2, {"DIFFERENCES.md": "y\n"})
        self.assertIsNone(integrate.tree_conflicts(self.git, "main", p1.sha, p2.sha))
        p3 = self.repo.pr(3, {"crates/b/src/lib.rs": "fn x() { 3 }\n"})
        p4 = self.repo.pr(4, {"crates/b/src/lib.rs": "fn x() { 4 }\n"})
        self.assertEqual(integrate.tree_conflicts(self.git, "main", p3.sha, p4.sha), ["crates/b/src/lib.rs"])


class Integrate(unittest.TestCase):
    def setUp(self):
        self.repo = Repo()
        self.out = Path(self.repo.tmp.name) / "target" / "integration"

    def tearDown(self):
        self.repo.tmp.cleanup()

    def run_integration(self, prs, check, limit=12):
        integ = integrate.Integrator(self.repo.path, "main", [check], self.out, limit, members=dict(MEMBERS))
        # rebuild_lock calls cargo; the fixture has no Cargo.toml.
        integrate.rebuild_lock = lambda repo: False
        return integ.integrate(prs)

    def test_conflict_pairs_and_main(self):
        old = sh(self.repo.path, "git", "rev-parse", "HEAD").strip()
        p1 = self.repo.pr(1, {"crates/a/src/lib.rs": "fn a() { 1 }\nfn b() {}\n"})
        p3 = self.repo.pr(3, {"crates/a/src/lib.rs": "fn a() { 3 }\nfn b() {}\n"})
        # main moves after PR 4 branched off, in the same line.
        p4 = self.repo.pr(4, {"crates/b/src/lib.rs": "fn x() { 4 }\n"}, base=old)
        sh(self.repo.path, "git", "checkout", "-q", "main")
        self.repo.write({"crates/b/src/lib.rs": "fn x() { main }\n"})
        self.repo.commit("main moves")
        p2 = self.repo.pr(2, {"crates/a/src/two.rs": "fn two() {}\n"})
        report = self.run_integration([p1, p2, p3, p4], "true")
        self.assertEqual(report.merged, [1, 2])
        self.assertEqual(report.skipped, [3, 4])
        by_pr = {c["pr"]: c for c in report.conflicts}
        self.assertEqual(by_pr[3]["with_prs"], [1])
        self.assertFalse(by_pr[3]["with_main"])
        self.assertTrue(by_pr[4]["with_main"])
        self.assertFalse(report.clean)
        body = integrate.render(report, None, None)
        self.assertIn("| #3 (PR 3) | #1 (PR 1) | `crates/a/src/lib.rs` |", body)
        self.assertIn("main (rebase it)", body)

    def test_failure_found_in_a_pair(self):
        p1 = self.repo.pr(1, {"crates/a/flag1": ""})
        p2 = self.repo.pr(2, {"crates/b/flag2": ""})
        p3 = self.repo.pr(3, {"crates/b/other": ""})
        check = ("if [ -e crates/a/flag1 ] && [ -e crates/b/flag2 ]; then "
                 "echo 'error: could not compile `a`' >&2; exit 1; fi")
        report = self.run_integration([p1, p2, p3], check)
        self.assertEqual(report.merged, [1, 2, 3])
        (f,) = report.failures
        self.assertEqual(f["crates"], ["a"])
        self.assertTrue(f["passes_on_main"])
        self.assertEqual(f["culprits"], [[1, 2]])
        self.assertIn("Fails only with #1 (PR 1) + #2 (PR 2) together", integrate.render(report, None, None))
        # The work tree is left on the integrated commit, with every PR in it.
        self.assertTrue((self.repo.path / "crates/b/flag2").exists())

    def test_failure_of_one_pr_alone(self):
        p1 = self.repo.pr(1, {"crates/b/broken": ""})
        p2 = self.repo.pr(2, {"crates/a/fine": ""})
        report = self.run_integration([p1, p2], "test ! -e crates/b/broken || { echo 'error: could not compile `b`'; exit 1; }")
        self.assertEqual(report.failures[0]["culprits"], [[1]])

    def test_clean_run(self):
        p1 = self.repo.pr(1, {"crates/a/x": ""})
        report = self.run_integration([p1], "true")
        self.assertTrue(report.clean)
        self.assertIn("Every open pull request merges and passes together.", integrate.render(report, None, None))
        fp = integrate.fingerprint(report)
        self.assertEqual(fp, integrate.fingerprint(integrate.Report(**__import__("dataclasses").asdict(report))))


class Parsing(unittest.TestCase):
    def test_failing_crates(self):
        log = """
error[E0425]: cannot find value `x`
  --> crates/b/src/lib.rs:3:5
error: could not compile `a` (lib test) due to 1 previous error
error: test failed, to rerun pass `-p b --lib`
"""
        self.assertEqual(integrate.failing_crates(log, MEMBERS), ["a", "b"])

    def test_crate_of_longest_prefix(self):
        members = {"x": "tests/visual", "y": "tests/visual/inspector"}
        self.assertEqual(integrate.crate_of("tests/visual/inspector/src/main.rs", members), "y")
        self.assertEqual(integrate.crate_of("tests/visual/lib.rs", members), "x")
        self.assertIsNone(integrate.crate_of("docs/x.md", members))


if __name__ == "__main__":
    unittest.main()

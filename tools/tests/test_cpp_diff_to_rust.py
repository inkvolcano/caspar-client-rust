"""Tests for tools/cpp-diff-to-rust.py against this repository's own audits and oracles.

    python3 -I -m unittest discover -s tools/tests
"""

import importlib.util
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

TOOLS = Path(__file__).resolve().parent.parent
spec = importlib.util.spec_from_file_location("cpp_diff_to_rust", TOOLS / "cpp-diff-to-rust.py")
tool = importlib.util.module_from_spec(spec)
sys.modules[spec.name] = tool  # dataclasses look their module up
spec.loader.exec_module(tool)


def git(cwd, *args):
    subprocess.run(["git", "-c", "user.name=t", "-c", "user.email=t@example.invalid", *args],
                   cwd=cwd, check=True, capture_output=True)


class FakeClient:
    """A throwaway casparcg-client repository with two commits."""

    def __enter__(self):
        self.tmp = tempfile.TemporaryDirectory()
        root = Path(self.tmp.name)
        for path in ("src/Core/Commands/MovieCommand.h", "src/Widgets/Rundown/RundownMovieWidget.cpp",
                     "src/Common/DropRules.h", "src/Widgets/OldName.cpp"):
            (root / path).parent.mkdir(parents=True, exist_ok=True)
            (root / path).write_text("// v1\n")
        git(root, "init", "-q")
        git(root, "add", ".")
        git(root, "commit", "-qm", "one")
        for path in ("src/Core/Commands/MovieCommand.h", "src/Widgets/Rundown/RundownMovieWidget.cpp",
                     "src/Common/DropRules.h"):
            (root / path).write_text("// v2\n")
        (root / "src/Widgets/BrandNewPanelWidget.cpp").write_text("// new\n")
        git(root, "mv", "src/Widgets/OldName.cpp", "src/Widgets/RenamedThing.cpp")
        git(root, "add", ".")
        git(root, "commit", "-qm", "two")
        self.root = root
        return self

    def __exit__(self, *exc):
        self.tmp.cleanup()


class WhereToLook(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.client = FakeClient().__enter__()
        cls.entries = {e.path: e for e in tool.where_to_look(cls.client.root, "HEAD~1..HEAD")}
        cls.single = {e.path for e in tool.where_to_look(cls.client.root, "HEAD")}

    @classmethod
    def tearDownClass(cls):
        cls.client.__exit__(None, None, None)

    def test_every_changed_file_is_listed(self):
        self.assertEqual(set(self.entries), {
            "src/Core/Commands/MovieCommand.h", "src/Widgets/Rundown/RundownMovieWidget.cpp",
            "src/Common/DropRules.h", "src/Widgets/BrandNewPanelWidget.cpp",
            "src/Widgets/OldName.cpp", "src/Widgets/RenamedThing.cpp"})
        self.assertEqual(self.single, set(self.entries), "a bare commit means that commit alone")
        self.assertEqual(self.entries["src/Widgets/OldName.cpp"].status, "D")
        self.assertEqual(self.entries["src/Widgets/RenamedThing.cpp"].status, "A")

    def test_command_maps_to_its_crate_file_and_oracle(self):
        e = self.entries["src/Core/Commands/MovieCommand.h"]
        self.assertEqual(e.item, "8")
        self.assertIn("caspar-commands", e.crates)
        self.assertIn("crates/caspar-commands/src/commands/movie_command.rs", e.rust_files)
        self.assertIn("commands", [o["name"] for o in e.oracles], "commands/build.sh compiles Core/Commands/*.h")

    def test_rundown_widget_reaches_playout_and_rundown(self):
        e = self.entries["src/Widgets/Rundown/RundownMovieWidget.cpp"]
        self.assertEqual(e.item, "13")
        self.assertTrue({"caspar-playout", "caspar-rundown"} <= set(e.crates), e.crates)
        self.assertTrue(any(f.endswith("/movie.rs") for f in e.rust_files), e.rust_files)

    def test_common_rule_has_its_oracle(self):
        e = self.entries["src/Common/DropRules.h"]
        self.assertIn("caspar-common", e.crates)
        self.assertIn("common_rules", [o["name"] for o in e.oracles])

    def test_unknown_file_asks_for_a_rule(self):
        e = self.entries["src/Widgets/BrandNewPanelWidget.cpp"]
        self.assertEqual(e.item, "")
        self.assertIn("coverage-audit.py", e.note)

    def test_markdown_lists_unowned_first(self):
        md = tool.markdown(list(self.entries.values()))
        self.assertLess(md.index("No coverage rule"), md.index("Crates to change"))
        self.assertIn("`oracle/commands/build.sh <client>`", md)
        self.assertIn("<details><summary><code>src/Core/Commands/MovieCommand.h</code>", md)

    def test_markdown_limit(self):
        md = tool.markdown(list(self.entries.values()), limit=1)
        self.assertEqual(md.count("<details>"), 1)
        self.assertIn("5 more files", md)

    def test_drift_section_fits_its_budget(self):
        full = tool.drift_section(self.client.root, "HEAD~1", "HEAD")
        self.assertTrue(full.startswith("### Where to look"))
        self.assertIn("#### Crates to change", full)
        short = tool.drift_section(self.client.root, "HEAD~1", "HEAD", budget=len(full) - 1)
        self.assertLess(len(short), len(full))
        broken = tool.drift_section(self.client.root, "0" * 40, "HEAD")
        self.assertIn("Could not map", broken)


class Matching(unittest.TestCase):
    def oracle(self, *patterns):
        return tool.Oracle("x", "", list(patterns), [])

    def test_glob_matches_only_its_directory(self):
        o = self.oracle("Core/Commands/*.h")
        self.assertTrue(tool.oracle_matches(o, "src/Core/Commands/MovieCommand.cpp"))
        self.assertFalse(tool.oracle_matches(o, "src/Core/Commands/Sub/Thing.h"))
        self.assertFalse(tool.oracle_matches(o, "src/Core/EventManager.h"))

    def test_bare_name_and_path_suffix(self):
        self.assertTrue(tool.oracle_matches(self.oracle("AmcpDevice.h"), "src/Caspar/AmcpDevice.cpp"))
        self.assertTrue(tool.oracle_matches(self.oracle("Shell/Main.cpp"), "src/Shell/Main.cpp"))
        self.assertFalse(tool.oracle_matches(self.oracle("Shell/Main.cpp"), "src/Push/Main.cpp"))

    def test_bare_name_the_client_has_twice_is_ignored(self):
        o = self.oracle("Main.cpp")
        self.assertTrue(tool.oracle_matches(o, "src/Push/Main.cpp"))
        self.assertFalse(tool.oracle_matches(o, "src/Push/Main.cpp", frozenset({"Main.cpp"})))

    def test_pins_are_read(self):
        pins = tool.golden_pins()
        self.assertTrue(pins)
        self.assertTrue(all(len(c) >= 7 for c in pins))

    def test_every_oracle_is_read(self):
        names = {o.name for o in tool.read_oracles(tool.REPO)}
        self.assertTrue({"commands", "common_rules", "rundown_io", "amcp"} <= names, names)


if __name__ == "__main__":
    unittest.main()

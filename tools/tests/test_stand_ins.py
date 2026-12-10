"""Tests for tools/ci/stand-ins.py (item 315).

    python3 -I -m unittest discover -s tools/tests
"""

import importlib.util
import json
import sys
import tempfile
import unittest
from pathlib import Path

TOOLS = Path(__file__).resolve().parent.parent
spec = importlib.util.spec_from_file_location("stand_ins", TOOLS / "ci" / "stand-ins.py")
tool = importlib.util.module_from_spec(spec)
sys.modules[spec.name] = tool
spec.loader.exec_module(tool)


def tree(files):
    tmp = tempfile.TemporaryDirectory()
    root = Path(tmp.name)
    for path, text in files.items():
        (root / path).parent.mkdir(parents=True, exist_ok=True)
        (root / path).write_text(text, encoding="utf-8")
    return tmp, root


def entry(path, text, left=True):
    return {"path": path, "text": text, "left": left, "reason": "r", "item": "1"}


class StandIns(unittest.TestCase):
    def test_phrases_files_and_difference_ids(self):
        tmp, root = tree({
            "crates/a/src/lib.rs": "/// Stand-in for X.\n// move it at merge\n"
                                   "// shown as text until a view lands here.\nfn f() {}\n",
            "crates/a/src/qt.rs": "pub fn mid() {}\n",
            "crates/a/tests/qt.rs": "// a test file of that name is not a crate-local helper\n",
            "crates/a/DIFFERENCES.md": "- Done. <!-- difference: a/no-stand-ins-left -->\n",
        })
        with tmp:
            self.assertEqual(tool.hits(root), [
                ("crates/a/src/lib.rs", "// move it at merge"),
                ("crates/a/src/lib.rs", "// shown as text until a view lands here."),
                ("crates/a/src/lib.rs", "/// Stand-in for X."),
                ("crates/a/src/qt.rs", ""),
            ])

    def test_every_workspace_member_and_only_folders_inside_the_repository(self):
        tmp, root = tree({
            "src/checkout/xtask/src/main.rs": "// stand-in until the tool lands\n",
            "src/checkout/tests/visual/x/src/pending_core.rs": "",
            "src/checkout/crates/a/tests/qt.rs": "",
            "src/checkout/target/debug/build/x/out/qt.rs": "// stand-in\n",
        })
        with tmp:
            # The checkout sits under a folder named src: that is not the
            # crate's src/, so the test qt.rs is still not a local helper.
            self.assertEqual(tool.hits(root / "src" / "checkout"), [
                ("tests/visual/x/src/pending_core.rs", ""),
                ("xtask/src/main.rs", "// stand-in until the tool lands"),
            ])

    def test_check_fails_on_new_and_stale_and_counts_only_left(self):
        tmp, root = tree({"crates/a/src/qt.rs": "", "crates/a/src/lib.rs": "// a stand-in fake\n"})
        with tmp:
            allow = root / "allow.json"
            listed = [entry("crates/a/src/qt.rs", ""), entry("crates/a/src/lib.rs", "// a stand-in fake", False)]
            allow.write_text(json.dumps(listed))
            self.assertEqual(tool.main(["--check", "--root", str(root), "--allow", str(allow)]), 0)
            self.assertEqual(tool.left(tool.hits(root), listed), [("crates/a/src/qt.rs", "")])

            allow.write_text(json.dumps(listed[:1]))
            self.assertEqual(tool.main(["--check", "--root", str(root), "--allow", str(allow)]), 1)

            allow.write_text(json.dumps(listed + [entry("crates/b/src/qjson.rs", "")]))
            self.assertEqual(tool.main(["--check", "--root", str(root), "--allow", str(allow)]), 1)

    def test_every_entry_has_a_reason(self):
        tmp, root = tree({})
        with tmp:
            allow = root / "allow.json"
            allow.write_text(json.dumps([dict(entry("x", ""), reason=" ")]))
            with self.assertRaises(SystemExit):
                tool.load_allow(allow)

    def test_this_repository_passes(self):
        self.assertEqual(tool.main(["--check"]), 0)


if __name__ == "__main__":
    unittest.main()

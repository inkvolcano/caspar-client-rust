"""Tests for tools/ci/text-audits.py: parsing the committed docs and ranking a row's change.

    python3 -I -m unittest discover -s tools/tests
"""

import importlib.util
import sys
import unittest
from pathlib import Path

TOOLS = Path(__file__).resolve().parent.parent
REPO = TOOLS.parent
spec = importlib.util.spec_from_file_location("text_audits", TOOLS / "ci" / "text-audits.py")
tool = importlib.util.module_from_spec(spec)
sys.modules[spec.name] = tool
spec.loader.exec_module(tool)

STRINGS = """
<details><summary><code>src/Push/PushWindow.cpp</code>: 2/2 same wording (caspar-push)</summary>

| Line | Where | Text | Status | Found in |
|---:|---|---|---|---|
| 75 | QPushButton | Add machine... | exact | `caspar-push/src/main.rs:434` |
| 80 | setText | a \\| b | format | `caspar-push/src/main.rs:9` |
"""

LOG = """
## src/Osc

| Where | Level | Text | Status | Port |
|---|---|---|---|---|
| OscControlListener.cpp:39 | qDebug | `Listening on port %d` | ported | crates/caspar-osc/src/listener.rs:276 |
| OscControlListener.cpp:51 | qDebug | `%s` | too short to find |  |
"""


class TextAudits(unittest.TestCase):
    def test_string_rows(self):
        rows = tool.string_rows(STRINGS)
        self.assertEqual(rows[("src/Push/PushWindow.cpp", "75", "Add machine...")], "exact")
        self.assertEqual(rows[("src/Push/PushWindow.cpp", "80", "a \\| b")], "format")

    def test_log_rows(self):
        rows = tool.log_rows(LOG)
        self.assertEqual(rows[("src/Osc/OscControlListener.cpp:39", "`Listening on port %d`")], "ported")
        self.assertEqual(len(rows), 2)

    def test_a_drop_in_rank_regresses_and_a_rise_does_not(self):
        rank = lambda s: tool.STRING_RANK.get(s)
        old = {"a": "exact", "b": "missing", "c": "not shown", "d": "case"}
        new = {"a": "missing", "b": "exact", "c": "format", "e": "exact"}
        regressed, improved, added, gone = tool.compare("strings", old, new, rank)
        self.assertEqual(regressed, [("a", "exact", "missing")])
        self.assertEqual(improved, [("b", "missing", "exact")])
        self.assertEqual(added, [("e", "exact")])
        self.assertEqual(gone, ["d"])

    def test_log_levels_rank(self):
        self.assertGreater(tool.log_rank("ported"), tool.log_rank("level error"))
        self.assertGreater(tool.log_rank("level error"), tool.log_rank("text only"))
        self.assertGreater(tool.log_rank("text only"), tool.log_rank("missing"))
        self.assertIsNone(tool.log_rank("too short to find"))

    def test_the_committed_docs_parse(self):
        strings = tool.string_rows((REPO / "docs" / "strings.md").read_text(encoding="utf-8"))
        log = tool.log_rows((REPO / "docs" / "log-messages.md").read_text(encoding="utf-8"))
        self.assertGreater(len(strings), 1500)
        self.assertGreater(len(log), 150)
        self.assertTrue(all(tool.STRING_RANK.get(s) is not None for s in strings.values()), set(strings.values()))


if __name__ == "__main__":
    unittest.main()

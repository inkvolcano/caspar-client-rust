"""Tests for tools/acceptance/logdiff.py (work item 414): parsing the client
log, masking run-to-run values, putting lines in steps and comparing.

    python3 -I -m unittest discover -s tools/tests
"""

import json
import os
import sys
import tempfile
import unittest
from datetime import datetime
from pathlib import Path

TOOLS = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(TOOLS / "acceptance"))
import logdiff  # noqa: E402


def write_phase(out, phase, lines, marks):
    """A home with one Client_<date>.log and the phase's server log."""
    logs = Path(out) / ("home-" + phase) / ".CasparCG" / "Client" / "Logs"
    logs.mkdir(parents=True)
    (logs / "Client_2026-12-10.log").write_text("\n".join(lines) + "\n", encoding="utf-8")
    with open(Path(out) / ("%s-amcp.jsonl" % phase), "w", encoding="utf-8") as f:
        for entry in marks:
            f.write(json.dumps(entry) + "\n")


def wall(text):
    return datetime.strptime(text, "%Y-%m-%d %H:%M:%S.%f").timestamp()


MARKS = [
    {"wall": wall("2026-12-10 10:00:00.000"), "phase": "x", "event": "launch"},
    {"wall": wall("2026-12-10 10:00:00.000"), "step": "open"},
    {"wall": wall("2026-12-10 10:00:05.000"), "step": "play"},
    {"wall": wall("2026-12-10 10:00:09.000"), "step": "<end>"},
]


class Parse(unittest.TestCase):
    def test_prefix_and_continuation(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = os.path.join(tmp, "Client_2026-12-10.log")
            with open(path, "w", encoding="utf-8") as f:
                f.write("[2026-12-10 10:00:01.002] [7f00ab] [D] Received message from 127.0.0.1:5250: 200 CLS OK\n"
                        '"AMB" MOVIE\n'
                        "[2026-12-10 10:00:01.003] [7f00ab] [W] next\n")
            entries = logdiff.parse_log([path])
        self.assertEqual([e[1] for e in entries], ["D", "W"])
        self.assertEqual(entries[0][2], 'Received message from 127.0.0.1:5250: 200 CLS OK\n"AMB" MOVIE')

    def test_masks(self):
        self.assertEqual(logdiff.mask("Opened /tmp/x/target/acceptance/home-rust/Rundowns/a.xml"),
                         "Opened <home>/Rundowns/a.xml")
        self.assertEqual(logdiff.mask("GPI box on /dev/pts/12"), "GPI box on /dev/pts/<n>")
        self.assertEqual(logdiff.mask("Received OSC message over WebSocket from 127.0.0.1:53122: /x"),
                         "Received OSC message over WebSocket from 127.0.0.1:<port>: /x")
        self.assertEqual(logdiff.mask("Capturing took 17 ms"), "Capturing took <n> ms")
        # The AMCP port is not run-to-run: it stays.
        self.assertEqual(logdiff.mask("Sent message to 127.0.0.1:5250: CLS"), "Sent message to 127.0.0.1:5250: CLS")

        self.assertEqual(logdiff.mask("Starting CasparCG Client 2.3.1.073ece65c4"),
                         "Starting CasparCG Client 2.3.1.<build>")

    def test_toolkit_lines_are_set_apart(self):
        rules = logdiff.read_rules()
        for text in ("qt.qpa.xcb: QXcbConnection: XCB error", "QFont::setPointSize: Point size <= 0 (-1)",
                     "PulseAudioService: pa_context_connect() failed",
                     'Warning: "Failed to connect: Connection refused"'):
            self.assertEqual(logdiff.classify(("W", text), rules, "cpp"), "toolkit", text)
        self.assertEqual(logdiff.classify(("W", "error setting XSETTINGS; Xft options won't reload automatically"),
                                          rules, "rust"), "toolkit")
        # Qt's lines are not the Rust client's toolkit, and the other way round.
        self.assertEqual(logdiff.classify(("W", "PulseAudioService: x"), rules, "rust"), "client")
        self.assertEqual(logdiff.classify(("D", "Sent message to 127.0.0.1:5250: CLS"), rules, "cpp"), "client")

    def test_rules_file_allows_by_side(self):
        rules = logdiff.read_rules()
        line = ("C", "Failed to execute sql query: INSERT INTO OpenRecent (Value) VALUES(:Value), Error: "
                     "UNIQUE constraint failed: OpenRecent.Value Unable to fetch row")
        self.assertEqual(logdiff.classify(line, rules, "cpp")[0], "cpp-only")
        self.assertEqual(logdiff.classify(line, rules, "rust"), "client")
        slow = ("D", logdiff.mask("Building the Inspector's sections took 251 ms"))
        self.assertEqual(logdiff.classify(slow, rules, "cpp")[0], "optional")
        self.assertEqual(logdiff.classify(slow, rules, "rust")[0], "optional")


class KnownIssue2(unittest.TestCase):
    def test_the_reply_after_a_one_line_failure_is_compared_as_such(self):
        t = datetime(2026, 12, 10)
        line = lambda text: (t, "D", "Received message from 127.0.0.1:5250: " + text)
        cpp = logdiff.after_failures([line("404 PLAY FAILED\\r\\n"), line("404 PLAY FAILED\\r\\n"),
                                      line("200 CLS OK\\r\\n")])
        rust = logdiff.after_failures([line("404 PLAY FAILED\\r\\n"), line("202 PLAY OK\\r\\n"),
                                       line("200 CLS OK\\r\\n")])
        self.assertEqual(cpp, rust)
        self.assertIn(logdiff.AFTER_FAILURE, cpp[1][2])
        self.assertEqual(cpp[2][2], "Received message from 127.0.0.1:5250: 200 CLS OK\\r\\n")


class Rules(unittest.TestCase):
    def test_a_rule_can_be_limited_to_steps(self):
        rule = logdiff.Rule("^x$", {"reload"})
        rule.step = "open"
        self.assertIsNone(rule.search("x"))
        rule.step = "reload"
        self.assertIsNotNone(rule.search("x"))


class Compare(unittest.TestCase):
    def run_pair(self, cpp, rust):
        with tempfile.TemporaryDirectory() as tmp:
            write_phase(tmp, "cpp", cpp, MARKS)
            write_phase(tmp, "rust", rust, MARKS)
            report = os.path.join(tmp, "report.md")
            ok = logdiff.run(tmp, ["cpp", "rust"], report)
            with open(report, encoding="utf-8") as f:
                return ok, f.read()

    def test_same_lines_other_threads_and_times_pass(self):
        ok, text = self.run_pair(
            ["[2026-12-10 09:59:00.000] [1] [D] from an earlier phase",
             "[2026-12-10 10:00:01.000] [1] [D] Sent message to 127.0.0.1:5250: CLS",
             "[2026-12-10 10:00:01.500] [2] [W] qt.qpa.xcb: something Qt says",
             "[2026-12-10 10:00:01.600] [1] [D] Building the Inspector's sections took 120 ms",
             "[2026-12-10 10:00:06.000] [1] [D] Sent message to 127.0.0.1:5250: PLAY 1-10"],
            ["[2026-12-10 10:00:02.000] [9] [D] Sent message to 127.0.0.1:5250: CLS",
             "[2026-12-10 10:00:07.250] [9] [D] Sent message to 127.0.0.1:5250: PLAY 1-10"])
        self.assertTrue(ok, text)
        self.assertIn("qt.qpa.xcb", text)
        self.assertNotIn("earlier phase", text)

    def test_a_line_in_the_wrong_step_fails(self):
        ok, text = self.run_pair(
            ["[2026-12-10 10:00:06.000] [1] [I] Played"],
            ["[2026-12-10 10:00:01.000] [1] [I] Played"])
        self.assertFalse(ok)
        self.assertIn("-[I] Played", text)
        self.assertIn("+[I] Played", text)

    def test_level_counts(self):
        ok, text = self.run_pair(
            ["[2026-12-10 10:00:01.000] [1] [W] Could not open"],
            ["[2026-12-10 10:00:01.000] [1] [C] Could not open"])
        self.assertFalse(ok)
        self.assertIn("-[W] Could not open", text)

    def test_a_moved_line_may_change_place_in_its_step(self):
        warn = "[2026-12-10 10:00:01.%03d] [1] [W] No DeviceModel found for name: Venue"
        opened = "[2026-12-10 10:00:01.%03d] [1] [D] RundownTreeWidget::openRundown 9 msec (4 items)"
        ok, text = self.run_pair([warn % 1, opened % 2], [opened % 1, warn % 2])
        self.assertTrue(ok, text)
        self.assertIn("| moved |", text)
        # But not leave its step, or be written twice.
        ok, _ = self.run_pair([warn % 1, opened % 2], [warn % 2, opened % 3, opened % 4])
        self.assertFalse(ok)

    def test_order_only_is_named(self):
        ok, text = self.run_pair(
            ["[2026-12-10 10:00:01.000] [1] [D] a", "[2026-12-10 10:00:01.100] [1] [D] b"],
            ["[2026-12-10 10:00:01.000] [1] [D] b", "[2026-12-10 10:00:01.100] [1] [D] a"])
        self.assertFalse(ok)
        self.assertIn("order only", text)


if __name__ == "__main__":
    unittest.main()

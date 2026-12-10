"""Tests for tools/latency/run.py (work item 190): the budget check, the
workload and the fake server's first-byte timing. No X server needed.

    python3 -I -m unittest discover -s tools/tests
"""

import importlib.util
import json
import re
import socket
import sys
import threading
import time
import unittest
from pathlib import Path

TOOLS = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(TOOLS / "acceptance"))
spec = importlib.util.spec_from_file_location("latency_run", TOOLS / "latency" / "run.py")
run = importlib.util.module_from_spec(spec)
spec.loader.exec_module(run)


def stats(p50, p95):
    return {"n": 100, "p50": p50, "p95": p95, "max": p95, "mean": p50}


def client(key, osc, missed=(0, 0)):
    return {"key": stats(*key), "osc": stats(*osc), "missed": {"key": missed[0], "osc": missed[1]}}


class Budget(unittest.TestCase):
    def setUp(self):
        with open(TOOLS / "latency" / "budget.json", encoding="utf-8") as f:
            self.budget = json.load(f)

    def test_the_recorded_rust_run_is_within_the_budget(self):
        measured = self.budget["measured"]
        results = {k: {"key": measured[k]["key"] | {"n": 100}, "osc": measured[k]["osc"] | {"n": 100},
                       "missed": {"key": 0, "osc": 0}} for k in ("cpp", "rust")}
        self.assertEqual(run.check(results, self.budget), [])

    def test_the_budget_is_not_above_the_cpp_tail(self):
        cpp = self.budget["measured"]["cpp"]
        for which in ("key", "osc"):
            self.assertLessEqual(self.budget["budget_ms"][which]["p95"], cpp[which]["p95"])

    def test_over_budget_fails(self):
        failures = run.check({"rust": client((10, 70), (10, 20))}, self.budget)
        self.assertEqual(len(failures), 1)
        self.assertIn("key p95", failures[0])

    def test_a_pr_run_is_held_to_the_medians_only(self):
        self.assertEqual(run.check({"rust": client((10, 70), (10, 20))}, self.budget, ("p50",)), [])
        self.assertEqual(len(run.check({"rust": client((40, 50), (10, 20))}, self.budget, ("p50",))), 1)

    def test_slower_than_cpp_in_the_same_run_fails(self):
        results = {"cpp": client((5, 15), (1, 300)), "rust": client((20, 30), (10, 20))}
        failures = run.check(results, self.budget)
        self.assertEqual(len(failures), 1)
        self.assertIn("slower than C++", failures[0])

    def test_missed_presses_and_no_rust_fail(self):
        self.assertTrue(run.check({"rust": client((10, 20), (10, 20), missed=(1, 0))}, self.budget))
        self.assertTrue(run.check({"cpp": client((10, 20), (10, 20))}, self.budget))


class Workload(unittest.TestCase):
    def test_rundown_has_2000_items_and_one_trigger_on_the_last(self):
        xml = run.rundown_xml()
        self.assertEqual(xml.count("<item>"), run.ITEMS)
        self.assertEqual(xml.count("<remotetriggerid>%s</remotetriggerid>" % run.OSC_ID), 1)
        self.assertTrue(xml.rstrip().endswith("<remotetriggerid>last</remotetriggerid><storyid></storyid>"
                                              "<triggerbank>0</triggerbank><transition>CUT</transition>"
                                              "<transitionDuration>0</transitionDuration><tween>Linear</tween>"
                                              "<direction>RIGHT</direction><seek>0</seek><length>0</length>"
                                              "<loop>false</loop><freezeonload>false</freezeonload>"
                                              "<triggeronnext>false</triggeronnext><autoplay>false</autoplay>"
                                              "<autoloop>false</autoloop><autoloopdelay>5</autoloopdelay>"
                                              "<color>Transparent</color><timecode></timecode></item></items>"))

    def test_percentile(self):
        self.assertEqual(run.percentile(list(range(101)), 95), 95)
        self.assertEqual(run.summarise([])["n"], 0)


class FakeServer(unittest.TestCase):
    def test_first_byte_time_of_a_line_split_over_two_writes(self):
        server = run.Server.__new__(run.Server)
        # Bind to any free port instead of 5250.
        run.socketserver.ThreadingTCPServer.__init__(server, ("127.0.0.1", 0), run.Handler)
        server.cls = b"200 CLS OK\r\n\r\n"
        server.lock = threading.Lock()
        server.cond = threading.Condition(server.lock)
        server.lines = []
        server.refreshes = 0
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            sock = socket.create_connection(server.server_address)
            sock.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
            start = time.monotonic_ns()
            sock.sendall(b'PLAY 1-10 "A')
            time.sleep(0.2)
            sock.sendall(b'MB"\r\nCLS\r\n')
            hit = server.wait_for(start, re.compile(r'^PLAY 1-10 "AMB"'), 2.0)
            self.assertIsNotNone(hit)
            # The line is timed from its first byte, not its end.
            self.assertLess((hit[0] - start) / 1e6, 150)
            self.assertIsNotNone(server.wait_for(start, re.compile(r"^CLS"), 2.0))
            sock.settimeout(2.0)
            self.assertTrue(sock.recv(1024).startswith(b"202 PLAY OK"))
            sock.close()
        finally:
            server.shutdown()
            server.server_close()


if __name__ == "__main__":
    unittest.main()

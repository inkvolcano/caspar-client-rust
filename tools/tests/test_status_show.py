"""Tests for tools/acceptance/surfaces.py's report (work item 412): how a
sampled status line becomes "what was shown and for how long", the excused
C++ FROZEN alarm, and the fake server's refusals. No X server or AT-SPI bus
needed.

    python3 -I -m unittest discover -s tools/tests
"""

import sys
import unittest
from pathlib import Path

TOOLS = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(TOOLS / "acceptance"))

import fake_caspar  # noqa: E402
import surfaces  # noqa: E402


class Shown(unittest.TestCase):
    def test_each_value_is_shown_until_the_next(self):
        changes = [(0.0, None), (1.0, "Saving rundown..."), (1.0, ""), (4.0, None)]
        self.assertEqual(
            surfaces.shown(changes, 6.0),
            [(None, 1.0), ("Saving rundown...", 0.0), ("", 3.0), (None, None)],
        )

    def test_a_previous_steps_value_caught_as_it_changed_is_dropped(self):
        changes = [(0.0, "Play: Go on Venue CH2-L10"), (0.02, None), (2.0, "x")]
        self.assertEqual(surfaces.shown(changes, 5.0), [(None, 1.98), ("x", None)])

    def test_lengths_agree_within_the_tolerance(self):
        a = [(None, 1.0), ("Channel 1 is locked on Venue", 3.0), (None, None)]
        b = [(None, 1.4), ("Channel 1 is locked on Venue", 3.5), (None, None)]
        self.assertTrue(surfaces.same_shown(a, b))
        c = [(None, 1.0), ("Channel 1 is locked on Venue", 4.0), (None, None)]
        self.assertFalse(surfaces.same_shown(a, c))
        self.assertFalse(surfaces.same_shown(a, [(None, None)]))


class Excused(unittest.TestCase):
    def test_the_cpp_frozen_alarm_reads_as_a_cleared_line(self):
        cpp = [("FROZEN: Open bumper on Venue channel 1 has not moved for three seconds", 2.5),
               ("Channel 1 is locked on Venue", 3.0), (None, None)]
        rust = [(None, 2.0), ("Channel 1 is locked on Venue", 3.0), (None, None)]
        self.assertTrue(surfaces.same_shown(surfaces.without_excused(cpp), surfaces.without_excused(rust)))

    def test_a_cleared_line_either_side_of_it_is_joined_and_loses_its_length(self):
        cpp = [("", 3.0), (None, 0.2), ("FROZEN: Go on Venue channel 2 has not moved for three seconds", None)]
        self.assertEqual(surfaces.without_excused(cpp), [("", 3.0), (None, None)])

    def test_frozen_lines_are_compared_unless_the_cpp_build_is_unpatched(self):
        cpp = [("FROZEN: Open bumper on Venue channel 1 has not moved for three seconds", 2.5), (None, None)]
        rust = [(None, None)]
        self.assertEqual(surfaces.compare_status(cpp, rust), (False, []))
        self.assertEqual(surfaces.compare_status(cpp, rust, unpatched_cpp=True), (True, ["C++ known issue 72"]))

    def test_a_rust_frozen_line_is_never_excused(self):
        # A false Rust alarm on a clip still playing must fail the step.
        cpp = [("Playing Go", 3.0), (None, None)]
        rust = [("FROZEN: Go on Venue channel 2 has not moved for three seconds", 8.0), (None, None)]
        self.assertFalse(surfaces.compare_status(cpp, rust)[0])
        self.assertFalse(surfaces.compare_status(cpp, rust, unpatched_cpp=True)[0])
        # Nor is a C++ alarm the Rust client misses when the C++ build is patched.
        self.assertFalse(surfaces.compare_status(rust, cpp)[0])

    def test_other_messages_are_not_excused(self):
        self.assertFalse(surfaces.excused("Channel 1 is locked on Venue"))
        self.assertFalse(surfaces.excused(None))


class Titles(unittest.TestCase):
    def test_build_number_and_home_are_replaced(self):
        self.assertEqual(
            surfaces.normalise_title("CasparCG Client v2.3.1 build 322 - /tmp/x/home-rust/Rundowns/a.xml",
                                     "/tmp/x/home-rust"),
            "CasparCG Client v2.3.1 build N - ~/Rundowns/a.xml",
        )

    # difference: ui/title-says-rust
    def test_the_rust_mark_is_dropped_before_comparing(self):
        rust = surfaces.normalise_title(
            "CasparCG Client v2.3.1 build 323 - RUST - SAFE START - /h/Rundowns/a.xml", "/h")
        cpp = surfaces.normalise_title(
            "CasparCG Client v2.3.1 build 321 - SAFE START - /h/Rundowns/a.xml", "/h")
        self.assertEqual(rust, cpp)
        self.assertEqual(rust, "CasparCG Client v2.3.1 build N - SAFE START - ~/Rundowns/a.xml")


class Tabs(unittest.TestCase):
    def test_the_rust_rundown_tab_reads_as_its_title(self):
        self.assertEqual(surfaces.rundown_tab_title("last-night, remote triggering on"), "last-night")
        self.assertEqual(surfaces.rundown_tab_title("New Rundown"), "New Rundown")


class Faults(unittest.TestCase):
    def test_a_refused_command_gets_the_servers_failure_line(self):
        server = fake_caspar.Server.__new__(fake_caspar.Server)
        server.faults = {"PLAY": 404}
        self.assertEqual(server.refusal('PLAY 1-10 "AMB"'), "404 PLAY FAILED\r\n")
        self.assertIsNone(server.refusal("STOP 1-10"))
        server.faults["CLS"] = 501
        self.assertEqual(server.refusal("cls"), "501 CLS ERROR\r\n")


if __name__ == "__main__":
    unittest.main()

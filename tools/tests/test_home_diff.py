"""Tests for tools/acceptance/home_diff.py (work item 415).

    python3 -I -m unittest discover -s tools/tests
"""

import importlib.util
import os
import sqlite3
import sys
import tempfile
import unittest
from pathlib import Path

TOOLS = Path(__file__).resolve().parent.parent
spec = importlib.util.spec_from_file_location("home_diff", TOOLS / "acceptance" / "home_diff.py")
home_diff = importlib.util.module_from_spec(spec)
sys.modules[spec.name] = home_diff
spec.loader.exec_module(home_diff)


def make_home(root, name, *, label="Lower third", log_time="2026-12-10 14:15:16.123", mode=0o644,
              extra=None):
    home = Path(root) / name
    client = home / ".CasparCG" / "Client"
    (client / "Logs").mkdir(parents=True)
    db = sqlite3.connect(client / "Database.s3db")
    db.execute("CREATE TABLE OpenRecent (Id INTEGER PRIMARY KEY, Value TEXT, Timestamp TEXT)")
    db.execute("INSERT INTO OpenRecent (Value, Timestamp) VALUES (?, ?)",
               (str(home / "Rundowns" / "show.xml"), log_time))
    db.commit()
    db.close()
    (home / "Rundowns").mkdir()
    show = home / "Rundowns" / "show.xml"
    show.write_text("<items><label>%s</label></items>\n" % label, encoding="utf-8")
    os.chmod(show, mode)
    (client / "Logs" / ("Client_%s.log" % log_time[:10])).write_text(
        "[%s] [7f00] [D] Open rundown %s\n" % (log_time, show), encoding="utf-8")
    for rel in extra or []:
        path = home / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(b"x")
    return home


class HomeDiff(unittest.TestCase):
    def diff(self, a, b, allowed=()):
        return home_diff.compare(home_diff.snapshot(a), home_diff.snapshot(b), allowed=list(allowed))

    def test_same_show_on_other_days_and_homes_is_the_same(self):
        with tempfile.TemporaryDirectory() as root:
            a = make_home(root, "cpp")
            b = make_home(root, "rust", log_time="2026-12-11 09:00:01,999")
            self.assertEqual(self.diff(a, b), [])

    def test_a_changed_rundown_fails(self):
        with tempfile.TemporaryDirectory() as root:
            found = self.diff(make_home(root, "cpp"), make_home(root, "rust", label="Lower 3rd"))
            self.assertEqual([(f["path"], f["aspect"]) for f in found], [("Rundowns/show.xml", "content")])

    def test_permissions_and_extra_files_fail(self):
        with tempfile.TemporaryDirectory() as root:
            found = self.diff(make_home(root, "cpp"),
                              make_home(root, "rust", mode=0o600, extra=[".CasparCG/Client/stray.tmp"]))
            got = {(f["path"], f["aspect"]) for f in found}
            self.assertIn(("Rundowns/show.xml", "mode"), got)
            self.assertIn((".CasparCG/Client/stray.tmp", "only-rust"), got)

    def test_a_database_row_fails_and_names_the_table(self):
        with tempfile.TemporaryDirectory() as root:
            a, b = make_home(root, "cpp"), make_home(root, "rust")
            db = sqlite3.connect(b / ".CasparCG" / "Client" / "Database.s3db")
            db.execute("INSERT INTO OpenRecent (Value) VALUES ('other.xml')")
            db.commit()
            db.close()
            found = self.diff(a, b)
            self.assertEqual([(f["path"], f["aspect"]) for f in found],
                             [(".CasparCG/Client/Database.s3db", "table OpenRecent")])

    def test_listed_differences_are_excused(self):
        with tempfile.TemporaryDirectory() as root:
            found = self.diff(make_home(root, "cpp"), make_home(root, "rust", extra=[".cache/mesa/index"]),
                              allowed=[(".cache*", "only-rust", "client/x")])
            self.assertTrue(found)
            self.assertTrue(all(f["excused"] == "client/x" for f in found))

    def test_the_allow_list_parses(self):
        for pattern, aspect, ident in home_diff.load_allowed():
            self.assertTrue(pattern and aspect and ident)


if __name__ == "__main__":
    unittest.main()

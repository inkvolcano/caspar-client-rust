#!/usr/bin/python3.12
"""Drag and drop as native Wayland clients (work item 419). Started by
tools/wayland/run.sh inside its headless sway session.

    dnd.py RUST_BINARY OUT_DIR [CPP_BINARY]

Two client windows side by side (sway tiles them), a virtual mouse
(pointer.py) and a GTK window standing in for a file manager. Each check
drags something and then saves the target rundown (Ctrl+S) and reads the file
back, so the same check reads both clients:

- rows from one Rust window to another (two processes);
- rows dragged out of the window and back in (the compositor carries the
  drag, and the window takes it as its own);
- a Library entry from one window to the other's rundown;
- a picture from the file manager onto a row (reference image);
- with the C++ client: rows C++ -> Rust and Rust -> C++, a picture onto a
  C++ row, and the same row drags between two C++ windows as the reference.

Results go to OUT_DIR/dnd.json ({"check", "ok", "seen"}; "ok" is null where
the check only records what the Qt client does) and a table to OUT_DIR/dnd.md.
"""
import json
import os
import re
import shutil
import sqlite3
import subprocess
import sys
import tempfile
import time
import xml.etree.ElementTree as ET

import pyatspi

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from pointer import VirtualPointer  # noqa: E402

RUST, OUT = sys.argv[1], sys.argv[2]
CPP = sys.argv[3] if len(sys.argv) > 3 and sys.argv[3] else None
SWAY = ["swaymsg", "-s", os.environ["SWAYSOCK"]]
HERE = os.path.dirname(os.path.abspath(__file__))
results = []

SHOW = """<?xml version="1.0" encoding="UTF-8"?>
<items><allowremotetriggering>false</allowremotetriggering>\
<item><type>MOVIE</type><devicename>Main</devicename><label>Opener</label><name>OPENER</name>\
<channel>1</channel><videolayer>10</videolayer></item>\
<item><type>MOVIE</type><devicename>Main</devicename><label>Middle</label><name>MIDDLE</name>\
<channel>1</channel><videolayer>10</videolayer></item>\
<item><type>MOVIE</type><devicename>Main</devicename><label>Closer</label><name>CLOSER</name>\
<channel>1</channel><videolayer>10</videolayer></item></items>
"""


def record(check, ok, seen):
    results.append({"check": check, "ok": ok, "seen": seen})
    mark = {True: "ok  ", False: "FAIL", None: "seen"}[ok]
    print(f"dnd  {mark} {check}: {seen}", flush=True)


def sway_windows():
    tree = json.loads(subprocess.run(SWAY + ["-t", "get_tree"], capture_output=True, text=True).stdout)
    found = []

    def walk(node):
        if node.get("pid"):
            found.append(node)
        for child in node.get("nodes", []) + node.get("floating_nodes", []):
            walk(child)

    walk(tree)
    return found


def output_size():
    outputs = json.loads(subprocess.run(SWAY + ["-t", "get_outputs"], capture_output=True, text=True).stdout)
    rect = outputs[0]["rect"]
    return rect["width"], rect["height"]


class Client:
    """One client window: its own HOME, database and rundown file."""

    def __init__(self, kind, binary, name):
        self.kind, self.binary, self.name = kind, binary, name
        self.work = tempfile.mkdtemp(prefix=f"caspar-dnd-{name}-")
        self.home = os.path.join(self.work, "home")
        os.makedirs(self.home)
        self.db = os.path.join(self.work, "Database.s3db")
        self.show = os.path.join(self.work, f"{name}.xml")
        self.proc = None
        self.pid = None
        self.first_start()

    def env(self):
        env = dict(os.environ, HOME=self.home, QT_QPA_PLATFORM="wayland", LANG="C.UTF-8",
                   LC_ALL="C.UTF-8", QT_LINUX_ACCESSIBILITY_ALWAYS_ON="1", LIBGL_ALWAYS_SOFTWARE="1",
                   RUST_LOG="caspar_dnd=debug")
        env.pop("DISPLAY", None)
        return env

    def launch(self, args, log):
        for marker in ("starting.marker", "running.marker"):
            path = os.path.join(self.home, ".CasparCG", "Client", marker)
            if os.path.exists(path):
                os.remove(path)
        before = {w["id"] for w in sway_windows()}
        self.proc = subprocess.Popen([self.binary, "--sqlitepath", self.db, *args], env=self.env(),
                                     stdout=open(log, "w"), stderr=subprocess.STDOUT)
        deadline = time.time() + 60
        while time.time() < deadline:
            new = [w for w in sway_windows() if w["id"] not in before and w.get("pid") == self.proc.pid]
            if new:
                return new[0]
            time.sleep(0.5)
        raise SystemExit(f"{self.name}: no window within 60 s")

    def first_start(self):
        """Lets the client create its database, then turns off What's New."""
        self.launch([], os.devnull)
        time.sleep(3)
        self.stop()
        con = sqlite3.connect(self.db)
        for name, value in {"HideWhatsNew": "true", "StartFullscreen": "false"}.items():
            if not con.execute("UPDATE Configuration SET Value=? WHERE Name=?", (value, name)).rowcount:
                con.execute("INSERT INTO Configuration (Name, Value) VALUES(?, ?)", (name, value))
        con.commit()
        con.close()

    def start(self):
        with open(self.show, "w") as f:
            f.write(SHOW)
        self.launch(["--rundown", self.show], os.path.join(OUT, f"dnd-{self.name}.log"))

    def stop(self):
        if self.proc is None:
            return
        self.proc.terminate()
        try:
            self.proc.wait(20)
        except subprocess.TimeoutExpired:
            self.proc.kill()
            self.proc.wait()
        self.proc = None
        time.sleep(1)

    def rect(self):
        for w in sway_windows():
            if self.proc and w.get("pid") == self.proc.pid:
                r = w["rect"]
                return r["x"], r["y"], r["width"], r["height"]
        raise RuntimeError(f"{self.name}: window gone")

    def frame(self):
        """The client's window in the accessibility tree."""
        deadline = time.time() + 30
        while time.time() < deadline:
            desk = pyatspi.Registry.getDesktop(0)
            for i in range(desk.childCount):
                app = desk.getChildAtIndex(i)
                try:
                    if app.get_process_id() != self.proc.pid:
                        continue
                    for j in range(app.childCount):
                        frame = app.getChildAtIndex(j)
                        if frame.getRoleName() == "frame":
                            return frame
                except Exception:
                    continue
            time.sleep(1)
        raise RuntimeError(f"{self.name}: no accessible window")

    def find(self, predicate):
        return _find(self.frame(), predicate, 0)

    def to_screen(self, point):
        x, y, _, _ = self.rect()
        return x + point.x, y + point.y

    def _rundown_tree(self):
        """Rust names the tree "Rundown"; Qt's QTreeWidget has one column,
        "Item"."""
        def is_rundown(a):
            if a.getRoleName() != "tree":
                return False
            # A rundown tab that is not showing has a tree of no size.
            if a.queryComponent().getExtents(pyatspi.WINDOW_COORDS).width <= 0:
                return False
            if a.name == "Rundown":
                return True
            return a.childCount > 0 and a.getChildAtIndex(0).getRoleName() == "table column header" \
                and a.getChildAtIndex(0).name == "Item"
        tree = self.find(is_rundown)
        if tree is None:
            raise RuntimeError(f"{self.name}: no rundown tree")
        return tree

    def rundown(self):
        """The rundown tree's extents in window coordinates."""
        return self._rundown_tree().queryComponent().getExtents(pyatspi.WINDOW_COORDS)

    def row(self, index):
        """The middle of top-level row `index` on screen: Rust's tree items,
        Qt's table cells (one per row, the rows are item widgets)."""
        if self.kind == "rust":
            items = []
            _collect(self.frame(), lambda a: a.getRoleName() == "tree item", items)
        else:
            tree = self._rundown_tree()
            items = [tree.getChildAtIndex(i) for i in range(tree.childCount)
                     if tree.getChildAtIndex(i).getRoleName() == "table cell"]
        ext = items[index].queryComponent().getExtents(pyatspi.WINDOW_COORDS)
        return self.to_screen(_Point(ext.x + ext.width // 2, ext.y + ext.height // 2))

    def below_rows(self):
        """An empty spot in the rundown under the rows (a drop there appends)."""
        tree = self.rundown()
        return self.to_screen(_Point(tree.x + tree.width // 2, tree.y + tree.height - 60))

    def library_entry(self, label):
        """A Tools entry of the Library. Qt names the tree's cells; Rust's
        Tools tree has no rows in the accessibility tree, so there they are
        counted down from the top (17 px rows under the "Library" heading)."""
        if self.kind == "cpp":
            def is_library(a):
                return a.getRoleName() == "tree" and a.childCount > 0 \
                    and a.getChildAtIndex(0).name == "Name" \
                    and a.queryComponent().getExtents(pyatspi.WINDOW_COORDS).width > 0
            tools = self.find(is_library)
            cell = tools and _find(tools, lambda a: a.getRoleName() == "table cell" and a.name == label, 0)
            if not cell:
                return None
            ext = cell.queryComponent().getExtents(pyatspi.WINDOW_COORDS)
            return self.to_screen(_Point(ext.x + 40, ext.y + ext.height // 2))
        tools = self.find(lambda a: a.getRoleName() == "tree" and a.name == "Tools")
        if tools is None:
            return None
        ext = tools.queryComponent().getExtents(pyatspi.WINDOW_COORDS)
        order = ["Library", "Audio", "Image", "Image Scroller", "Template", "Video"]
        return self.to_screen(_Point(ext.x + 60, ext.y + 8 + 17 * order.index(label)))

    def saved_rows(self, pointer):
        """Saves the rundown (click under its rows, Ctrl+S) and reads the top-level
        rows back: (label, has a reference image)."""
        pointer.move(*self.below_rows())
        time.sleep(0.3)
        pointer.click()
        time.sleep(0.5)
        subprocess.run(["wtype", "-s", "300", "-M", "ctrl", "-k", "s", "-m", "ctrl"], check=True, timeout=20)
        time.sleep(2)
        root = ET.parse(self.show).getroot()
        rows = []
        for item in root.findall("item"):
            rows.append((item.findtext("label") or "", bool((item.findtext("referenceimage") or "").strip())))
        return rows


class _Point:
    def __init__(self, x, y):
        self.x, self.y = x, y


def _find(acc, predicate, depth):
    if acc is None or depth > 60:
        return None
    try:
        if predicate(acc):
            return acc
        for i in range(acc.childCount):
            hit = _find(acc.getChildAtIndex(i), predicate, depth + 1)
            if hit is not None:
                return hit
    except Exception:
        pass
    return None


def _collect(acc, predicate, out, depth=0):
    if acc is None or depth > 60:
        return
    try:
        if predicate(acc):
            out.append(acc)
        for i in range(acc.childCount):
            _collect(acc.getChildAtIndex(i), predicate, out, depth + 1)
    except Exception:
        pass


def labels(rows):
    return [label + (" (picture)" if picture else "") for label, picture in rows]


def drag(pointer, start, *via):
    pointer.move(*start)
    time.sleep(0.3)
    pointer.press()
    time.sleep(0.3)
    pointer.glide(start[0] + 12, start[1] + 6, steps=6, pause=0.05)
    for point in via:
        pointer.glide(*point, steps=30, pause=0.03)
        time.sleep(0.5)
    last = via[-1]
    pointer.glide(last[0] + 1, last[1] + 1, steps=2, pause=0.1)
    time.sleep(0.5)
    pointer.release()
    time.sleep(2)


def file_manager(paths):
    """The stand-in file manager, floating at the bottom right."""
    proc = subprocess.Popen([sys.executable, os.path.join(HERE, "filesource.py"),
                             *("file://" + p for p in paths)],
                            env=dict(os.environ, GDK_BACKEND="wayland"),
                            stdout=open(os.path.join(OUT, "dnd-filesource.log"), "w"), stderr=subprocess.STDOUT)
    deadline = time.time() + 30
    while time.time() < deadline:
        if any(w.get("pid") == proc.pid for w in sway_windows()):
            break
        time.sleep(0.3)
    width, height = output_size()
    subprocess.run(SWAY + [f"[pid={proc.pid}]", "move", "position", str(width - 260), str(height - 90)],
                   capture_output=True)
    time.sleep(1)
    for w in sway_windows():
        if w.get("pid") == proc.pid:
            r = w["rect"]
            return proc, (r["x"] + r["width"] // 2, r["y"] + r["height"] // 2)
    return proc, (width - 130, height - 45)


def pair(left, right, pointer, picture):
    """Every drag between two windows. A check is judged where a Rust window
    is the one that has to get it right (the target of a drop, the source
    of a drag that must keep its rows); the rest records what the Qt client
    does (ok None)."""
    names = f"{left.kind} -> {right.kind}"
    left.start()
    right.start()
    time.sleep(6)

    def judged(rust, cond):
        return cond if rust else None

    into_rust, from_rust = right.kind == "rust", left.kind == "rust"
    try:
        # Rows from one window to the other.
        before = len(right.saved_rows(pointer))
        drag(pointer, left.row(2), right.below_rows())
        got = right.saved_rows(pointer)
        record(f"rows {names}: Closer dropped under the rows lands there",
               judged(into_rust, len(got) == before + 1 and got[-1][0] == "Closer"), ", ".join(labels(got)))
        kept = left.saved_rows(pointer)
        record(f"rows {names}: the source keeps its rows (a drop into another program copies)",
               judged(from_rust, len(kept) == 3), ", ".join(labels(kept)))

        # Rows out of the window and back (the compositor carries the drag).
        before = len(right.saved_rows(pointer))
        drag(pointer, left.row(0), right.below_rows(), left.below_rows())
        got = left.saved_rows(pointer)
        record(f"rows out of the {left.kind} window and back: Opener moves to the end",
               judged(from_rust, labels(got) == ["Middle", "Closer", "Opener"]), ", ".join(labels(got)))
        passed = right.saved_rows(pointer)
        record(f"... and the {right.kind} window the drag passed over takes nothing",
               judged(into_rust, len(passed) == before), ", ".join(labels(passed)))

        # A Library entry to the other window's rundown.
        entry = left.library_entry("Video")
        before = len(right.saved_rows(pointer))
        if entry is not None:
            drag(pointer, entry, right.below_rows())
            got = right.saved_rows(pointer)
            record(f"Library entry {names} (Tools > Video) adds a row",
                   judged(into_rust, len(got) == before + 1), ", ".join(labels(got)))
        else:
            record(f"Library entry {names} (Tools > Video) adds a row", judged(into_rust, False),
                   "no Tools tree found")

        # A picture from the file manager onto the right window's first row.
        if picture:
            files, at = file_manager([picture])
            try:
                drag(pointer, at, right.row(0))
                got = right.saved_rows(pointer)
                record(f"picture from the file manager onto a {right.kind} row sets its reference image",
                       judged(into_rust, got[0][1]), ", ".join(labels(got)))
            finally:
                files.terminate()
                files.wait(10)
        subprocess.run(["grim", os.path.join(OUT, f"dnd-{names.replace(' -> ', '-')}.png")], check=False)
    finally:
        left.stop()
        right.stop()


def write_report():
    with open(os.path.join(OUT, "dnd.json"), "w") as f:
        json.dump(results, f, indent=1, ensure_ascii=False)
    mark = {True: "ok", False: "**fails**", None: "seen (not judged)"}
    with open(os.path.join(OUT, "dnd.md"), "w") as f:
        f.write("| Drag and drop check | Result | Rows after it |\n|---|---|---|\n")
        for r in results:
            f.write(f"| {r['check']} | {mark[r['ok']]} | {r['seen'].replace('|', '/')} |\n")


def main():
    os.makedirs(OUT, exist_ok=True)
    picture = os.path.join(tempfile.mkdtemp(prefix="caspar-dnd-files-"), "logo.png")
    shutil.copy(os.path.join(HERE, "..", "..", "crates", "caspar-ui", "assets", "CasparCG.png"), picture)
    width, height = output_size()
    # The file manager floats from the start: a third tiled window would
    # squeeze the clients' columns.
    subprocess.run(SWAY + ['for_window [title="^files$"] floating enable, resize set 240 80'],
                   capture_output=True)
    clients = []
    try:
        with VirtualPointer(width, height) as pointer:
            a, b = Client("rust", RUST, "rust-a"), Client("rust", RUST, "rust-b")
            clients += [a, b]
            pair(a, b, pointer, picture)
            if CPP:
                c, d = Client("cpp", CPP, "cpp-a"), Client("cpp", CPP, "cpp-b")
                clients += [c, d]
                pair(c, a, pointer, None)
                pair(a, c, pointer, picture)
                pair(c, d, pointer, picture)
    finally:
        for c in clients:
            c.stop()
            shutil.rmtree(c.work, ignore_errors=True)
        write_report()
    if any(r["ok"] is False for r in results):
        sys.exit(1)


if __name__ == "__main__":
    main()

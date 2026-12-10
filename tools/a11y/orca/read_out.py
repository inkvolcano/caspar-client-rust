#!/usr/bin/python3.12
"""What Orca says for one CasparCG client, scene by scene (work item 357).

    read_out.py KIND BINARY OUT_DIR        KIND is rust or cpp

Run by tools/a11y/orca/run.sh, which provides the X display (Xvfb with
openbox), a session bus and the AT-SPI bus. This starts Orca itself, with
its debug log, starts the client on the smoke rundown
(crates/caspar-e2e/tests/fixtures/smoke.xml), plays the scenes below with
real keys (xdotool), and keeps every SPEECH OUTPUT line Orca logged during
each scene, without the key echo. Writes OUT_DIR/KIND.json:
[{"scene", "keys", "spoken": [...]}].

Where a scene starts on a particular control it is focused over AT-SPI
(grabFocus), as a click would, and Orca reads the focus change.
"""
import json
import os
import re
import shutil
import signal
import sqlite3
import subprocess
import sys
import tempfile
import time

import pyatspi

KIND, BINARY, OUT = sys.argv[1], sys.argv[2], sys.argv[3]
ROOT = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", ".."))
FIXTURES = os.path.join(ROOT, "crates", "caspar-e2e", "tests", "fixtures")
PAUSE = float(os.environ.get("ORCA_PAUSE", "2.5"))


def x(*args):
    subprocess.run(["xdotool", *args], check=False)


def key(*names):
    for name in names:
        x("key", "--clearmodifiers", name)
        time.sleep(PAUSE)


def window_id(timeout=60):
    deadline = time.time() + timeout
    while time.time() < deadline:
        r = subprocess.run(["xdotool", "search", "--onlyvisible", "--name", "CasparCG Client v"],
                           capture_output=True, text=True)
        if r.stdout.split():
            return r.stdout.split()[-1]
        time.sleep(0.5)
    raise SystemExit(f"{KIND}: no client window")


def client_app():
    desk = pyatspi.Registry.getDesktop(0)
    for i in range(desk.childCount):
        app = desk.getChildAtIndex(i)
        if app is not None and app.name in ("caspar-client", "CasparCG Client", "casparcg-client"):
            return app
    return None


def find(predicate, root=None):
    root = root or client_app()
    stack = [root] if root is not None else []
    while stack:
        acc = stack.pop(0)
        try:
            if predicate(acc):
                return acc
            stack.extend(acc.getChildAtIndex(i) for i in range(acc.childCount))
        except Exception:  # gone while we walked
            pass
    return None


def area(acc):
    e = acc.queryComponent().getExtents(pyatspi.WINDOW_COORDS)
    return e.width * e.height


def focus(acc):
    if acc is not None:
        acc.queryComponent().grabFocus()
    time.sleep(PAUSE)


def screen_centre(acc):
    e = acc.queryComponent().getExtents(pyatspi.DESKTOP_COORDS)
    return e.x + e.width // 2, e.y + e.height // 2


def click(acc):
    if acc is None:
        return
    cx, cy = screen_centre(acc)
    x("mousemove", str(cx), str(cy), "click", "1")
    time.sleep(PAUSE)


def visible(acc):
    try:
        e = acc.queryComponent().getExtents(pyatspi.DESKTOP_COORDS)
        return e.width > 0 and e.height > 0
    except Exception:
        return False


def rundown_tree():
    # Rust names it; Qt's rundown QTreeWidget is the widest tree.
    named = find(lambda a: a.name == "Rundown" and a.getRoleName() in ("tree", "tree table"))
    if named is not None:
        return named
    trees = []
    find(lambda a: a.getRoleName() in ("tree", "tree table") and visible(a) and trees.append(a))
    return max(trees, key=lambda a: a.queryComponent().getExtents(pyatspi.DESKTOP_COORDS).width,
               default=None)


def menu_title(name):
    return find(lambda a: a.name == name and a.getRoleName() in ("menu", "push button", "menu item")
                and visible(a) and a.parent is not None and a.parent.getRoleName() == "menu bar")


def focus_rundown():
    tree = rundown_tree()
    if KIND == "rust":
        focus(tree)
    elif tree is not None:
        # Qt ignores grabFocus on the tree: click its first row instead.
        e = tree.queryComponent().getExtents(pyatspi.DESKTOP_COORDS)
        x("mousemove", str(e.x + 150), str(e.y + 12), "click", "1")
        time.sleep(PAUSE)


def inspector_label():
    return find(lambda a: a.getRoleName() in ("entry", "text") and a.name in ("Label", "Label:")
                and visible(a))


def orca_key(times):
    """Orca's modifier (Insert) with KP_Enter pressed `times` times."""
    x("keydown", "Insert")
    for i in range(times):
        x("key", "KP_Enter")
        if i + 1 < times:
            time.sleep(0.15)
    x("keyup", "Insert")
    time.sleep(PAUSE * 2)


SCENES = [
    # (name, keys, action)
    ("Window title (Where Am I)", "Orca+KP_Enter", lambda: orca_key(1)),
    ("File menu", "click File, Down, Down, Down, Escape",
     lambda: (click(menu_title("File")), key("Down", "Down", "Down", "Escape", "Escape"))),
    ("Rundown rows", "(focus the rundown; Qt: click its first row) Home, Down, Down, Down",
     lambda: (focus_rundown(), key("Home", "Down", "Down", "Down"))),
    ("Inspector fields", "(focus Label) Tab x8",
     lambda: (focus(inspector_label()), key(*["Tab"] * 8))),
    ("Settings dialog", "Escape, Ctrl+, then Tab x8, Escape",
     lambda: key("Escape", "ctrl+comma", *["Tab"] * 8, "Escape")),
    ("Status bar", "Orca+KP_Enter twice (read status bar)", lambda: orca_key(2)),
]


def spoken_since(path, offset):
    with open(path, encoding="utf-8", errors="replace") as f:
        f.seek(offset)
        text = f.read()
    lines = []
    for m in re.finditer(r"SPEECH OUTPUT: '(.*)' (\{.*\})", text):
        said, voice = m.group(1), m.group(2)
        # Key echo ('tab', 'escape') comes without a voice family.
        if "'family'" not in voice:
            continue
        lines.append(said)
    return lines


def main():
    os.makedirs(OUT, exist_ok=True)
    work = tempfile.mkdtemp(prefix=f"caspar-orca-{KIND}-")
    home = os.path.join(work, "home")
    os.makedirs(home)
    db = os.path.join(work, "Database.s3db")
    rundown = os.path.join(work, "smoke.xml")
    shutil.copy(os.path.join(FIXTURES, "smoke.xml"), rundown)
    env = dict(os.environ, HOME=home, QT_QPA_PLATFORM="xcb", LANG="C.UTF-8", LC_ALL="C.UTF-8",
               QT_LINUX_ACCESSIBILITY_ALWAYS_ON="1", QT_SCALE_FACTOR="1", WINIT_X11_SCALE_FACTOR="1",
               LIBGL_ALWAYS_SOFTWARE="1")
    # The database first, then no What's New over the window.
    first = subprocess.Popen([BINARY, "--sqlitepath", db], env=env, stdout=subprocess.DEVNULL,
                             stderr=subprocess.DEVNULL)
    window_id()
    time.sleep(3)
    first.terminate()
    first.wait(30)
    con = sqlite3.connect(db)
    for name, value in {"HideWhatsNew": "true", "StartFullscreen": "false"}.items():
        if not con.execute("UPDATE Configuration SET Value=? WHERE Name=?", (value, name)).rowcount:
            con.execute("INSERT INTO Configuration (Name, Value) VALUES(?, ?)", (name, value))
    con.commit()
    con.close()
    for marker in ("starting.marker", "running.marker"):
        path = os.path.join(home, ".CasparCG", "Client", marker)
        if os.path.exists(path):
            os.remove(path)

    log = os.path.join(OUT, f"{KIND}-orca.debug")
    orca_home = os.environ["ORCA_HOME"]
    orca = subprocess.Popen(["/usr/bin/python3.12", "/usr/bin/orca", "-u", os.path.join(orca_home, "prefs"),
                             "--debug-file", log], env=dict(os.environ, HOME=orca_home),
                            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)
    time.sleep(6)
    client = subprocess.Popen([BINARY, "--sqlitepath", db, "--rundown", rundown], env=env,
                              stdout=open(os.path.join(OUT, f"{KIND}-client.log"), "w"),
                              stderr=subprocess.STDOUT)
    results = []
    try:
        win = window_id()
        x("windowsize", win, "1460", "1300")
        time.sleep(8)
        x("windowactivate", "--sync", win)
        time.sleep(PAUSE * 2)
        for name, keys, action in SCENES:
            offset = os.path.getsize(log)
            action()
            time.sleep(PAUSE)
            spoken = spoken_since(log, offset)
            results.append({"scene": name, "keys": keys, "spoken": spoken})
            print(f"{KIND} {name}: {spoken}", flush=True)
    finally:
        with open(os.path.join(OUT, f"{KIND}.json"), "w") as f:
            json.dump(results, f, indent=1, ensure_ascii=False)
        client.terminate()
        try:
            client.wait(20)
        except subprocess.TimeoutExpired:
            client.kill()
        os.killpg(orca.pid, signal.SIGTERM)
        try:
            orca.wait(10)
        except subprocess.TimeoutExpired:
            os.killpg(orca.pid, signal.SIGKILL)
        shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    main()

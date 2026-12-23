#!/usr/bin/python3.12
"""Runs one CasparCG client as a native Wayland client and checks the window,
typing, key repeat, the clipboard both ways, an input method and fractional
scaling (work item 356). Started by tools/wayland/run.sh, which provides a
headless sway (no XWayland), a session bus with the AT-SPI bus and, when it is
installed, fcitx5 with Pinyin.

    check.py KIND BINARY OUT_DIR        KIND is rust or cpp

The client is driven by keys (wtype, a virtual keyboard) and read back over
AT-SPI (the accessibility tree both clients publish), so the same steps run
against the Rust window and the Qt one. Results go to OUT_DIR/KIND.json, one
entry per check: {"check", "ok", "seen"}; "ok" is null where the check only
records what happens (the Qt client is the reference, not a test subject).

System python: pyatspi is built for /usr/bin/python3, which may not be the
first python3 on PATH.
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

import pyatspi

KIND, BINARY, OUT = sys.argv[1], sys.argv[2], sys.argv[3]
APP_ID = "casparcg-client"
SWAY = ["swaymsg", "-s", os.environ["SWAYSOCK"]]
SEARCH = "Find in all rundowns"
FILTER = "Filter the Library"
results = []


def record(check, ok, seen):
    results.append({"check": check, "ok": ok, "seen": seen})
    mark = {True: "ok  ", False: "FAIL", None: "seen"}[ok]
    print(f"{KIND:4} {mark} {check}: {seen}", flush=True)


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


def wait_window(timeout=60):
    deadline = time.time() + timeout
    while time.time() < deadline:
        for w in sway_windows():
            if (w.get("name") or "").startswith("CasparCG Client v"):
                return w
        time.sleep(0.5)
    raise SystemExit(f"{KIND}: no client window within {timeout} s")


def find(predicate, timeout=30):
    """The first accessible anywhere in the client that matches."""
    deadline = time.time() + timeout
    while time.time() < deadline:
        desk = pyatspi.Registry.getDesktop(0)
        for i in range(desk.childCount):
            hit = _find(desk.getChildAtIndex(i), predicate, 0)
            if hit is not None:
                return hit
        time.sleep(1)
    return None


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
    except Exception:  # a widget that went away while we walked
        pass
    return None


def field(name):
    """A text field by its name (Rust) or its tooltip (Qt sets no accessible
    names; the tooltip is the description)."""
    return find(lambda a: a.getRoleName() in ("entry", "text")
                and (a.name == name or (a.description or "").startswith(name)))


def text_of(acc):
    return acc.queryText().getText(0, -1)


def wait_text(acc, done, timeout=15):
    """The field's text once `done` holds for it, or what it is in the end."""
    deadline = time.time() + timeout
    while True:
        text = text_of(acc)
        if done(text) or time.time() > deadline:
            return text
        time.sleep(0.1)


def keys(*args):
    # A new virtual keyboard sends its keymap first; a key right after it is
    # lost by every client (Qt too), so each run waits 300 ms first.
    subprocess.run(["wtype", "-s", "300", *args], check=True, timeout=20)
    time.sleep(0.7)


def clear():
    keys("-M", "ctrl", "-k", "a", "-m", "ctrl", "-k", "BackSpace")


def prepare_home():
    work = tempfile.mkdtemp(prefix=f"caspar-wayland-{KIND}-")
    home = os.path.join(work, "home")
    os.makedirs(home)
    db = os.path.join(work, "Database.s3db")
    return work, home, db


def start(home, db, log, extra_env=None):
    for marker in ("starting.marker", "running.marker"):
        path = os.path.join(home, ".CasparCG", "Client", marker)
        if os.path.exists(path):
            os.remove(path)
    env = dict(os.environ, HOME=home, QT_QPA_PLATFORM="wayland", LANG="C.UTF-8", LC_ALL="C.UTF-8",
               QT_LINUX_ACCESSIBILITY_ALWAYS_ON="1", WAYLAND_DEBUG="1", LIBGL_ALWAYS_SOFTWARE="1")
    env.pop("DISPLAY", None)
    env.pop("QT_IM_MODULE", None)
    env.update(extra_env or {})
    return subprocess.Popen([BINARY, "--sqlitepath", db], env=env, stdout=open(log, "w"),
                            stderr=subprocess.STDOUT)


def stop(proc):
    proc.terminate()
    try:
        proc.wait(20)
    except subprocess.TimeoutExpired:
        proc.kill()
        proc.wait()
    time.sleep(1)


def first_start(home, db):
    """Lets the client create its database, then turns off What's New."""
    proc = start(home, db, os.devnull)
    wait_window()
    time.sleep(3)
    stop(proc)
    con = sqlite3.connect(db)
    for name, value in {"HideWhatsNew": "true", "StartFullscreen": "false"}.items():
        if not con.execute("UPDATE Configuration SET Value=? WHERE Name=?", (value, name)).rowcount:
            con.execute("INSERT INTO Configuration (Name, Value) VALUES(?, ?)", (name, value))
    con.commit()
    con.close()


def check_window(window):
    record("native Wayland window (xdg_shell, not XWayland)", window.get("shell") == "xdg_shell",
           f"shell {window.get('shell')}, {window['rect']['width']}x{window['rect']['height']}")
    record(f"app_id matches the desktop file ({APP_ID}.desktop)", window.get("app_id") == APP_ID,
           repr(window.get("app_id")))


def check_keys():
    search = field(SEARCH)
    if search is None:
        record("typing", False, f"no field named {SEARCH!r}")
        return
    search.queryComponent().grabFocus()
    time.sleep(1)
    keys("abc")
    typed = text_of(search)
    record("typing in a text field", typed == "abc", repr(typed))

    clear()
    keys("-P", "k", "-s", "1500", "-p", "k")
    held = text_of(search)
    # sway: repeat_delay 300 ms, 25 per second: about 30 in 1.5 s.
    record("key repeat (k held 1.5 s, delay 300 ms, 25/s)", held.count("k") >= 10,
           f"{held.count('k')} characters")

    clear()
    subprocess.run(["wl-copy", "from-another-program"], check=True)
    time.sleep(0.5)
    keys("-M", "ctrl", "-k", "v", "-m", "ctrl")
    pasted = text_of(search)
    record("paste from another program (wl-copy, Ctrl+V)", pasted == "from-another-program", repr(pasted))

    clear()
    keys("copied-out")
    keys("-M", "ctrl", "-k", "a", "-k", "c", "-m", "ctrl")
    out = subprocess.run(["wl-paste", "-n"], capture_output=True, text=True, timeout=10,
                         stdin=subprocess.DEVNULL).stdout
    record("copy to another program (Ctrl+A, Ctrl+C, wl-paste)", out == "copied-out", repr(out))
    clear()


def wait_wire(log, pattern, timeout=30):
    """Whether a request shows up in the client's WAYLAND_DEBUG trace in time."""
    deadline = time.time() + timeout
    while time.time() < deadline:
        if re.search(pattern, open(log, errors="replace").read()):
            return True
        time.sleep(0.25)
    return False


def check_ime(home, db, label, extra_env):
    if not shutil.which("fcitx5"):
        record(f"input method ({label})", None, "fcitx5 not installed: skipped")
        return
    im_home = tempfile.mkdtemp(prefix="caspar-fcitx-")
    conf = os.path.join(im_home, ".config", "fcitx5")
    os.makedirs(conf)
    with open(os.path.join(conf, "profile"), "w") as f:
        f.write("[Groups/0]\nName=Default\nDefault Layout=us\nDefaultIM=pinyin\n\n"
                "[Groups/0/Items/0]\nName=keyboard-us\nLayout=\n\n"
                "[Groups/0/Items/1]\nName=pinyin\nLayout=\n\n[GroupOrder]\n0=Default\n")
    with open(os.path.join(conf, "config"), "w") as f:
        f.write("[Behavior]\nActiveByDefault=True\n")
    # GitHub's runners set XDG_CONFIG_HOME, which goes before HOME: fcitx5 then
    # read the runner's own (empty) settings and typed plain letters.
    im = subprocess.Popen(["fcitx5", "--disable=notificationitem"],
                          env=dict(os.environ, HOME=im_home, XDG_CONFIG_HOME=os.path.join(im_home, ".config")),
                          stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    time.sleep(3)
    log = os.path.join(OUT, f"{KIND}-ime-{label}.log")
    proc = start(home, db, log, extra_env)
    try:
        wait_window()
        target = field(FILTER)
        target.queryComponent().grabFocus()
        time.sleep(1)
        if KIND == "rust":
            # Type only once the focused field has turned text-input on: a
            # slow runner can still be drawing its first frames a second after
            # the focus, and keys before the enable reach the field as plain
            # letters.
            if not wait_wire(log, r"-> zwp_text_input_v3@\d+\.enable\(\)"):
                record(f"input method, Pinyin 'nihao' + Space ({label})", False,
                       "no zwp_text_input_v3.enable() from the client within 30 s of focusing "
                       "the field: text-input never turned on")
                return
            time.sleep(0.5)
        keys("nihao")
        if KIND == "rust":
            # The first word loads the dictionary, which can take a slow
            # runner longer than the wait in keys().
            wait_text(target, lambda text: text.replace(" ", "") == "nihao")
        subprocess.run(["grim", os.path.join(OUT, f"{KIND}-ime-{label}.png")], check=False)
        keys("-k", "space")
        got = wait_text(target, lambda text: text == "你好") if KIND == "rust" else text_of(target)
        ok = got == "你好" if KIND == "rust" else None
        record(f"input method, Pinyin 'nihao' + Space ({label})", ok, repr(got))
    finally:
        stop(proc)
        im.terminate()
        im.wait(10)
        shutil.rmtree(im_home, ignore_errors=True)


def check_scale(home, db):
    subprocess.run(SWAY + ["output", "*", "scale", "1.5"], capture_output=True)
    log = os.path.join(OUT, f"{KIND}-scale.log")
    proc = start(home, db, log)
    try:
        wait_window()
        time.sleep(6)
        subprocess.run(["grim", os.path.join(OUT, f"{KIND}-scale-1.5.png")], check=False)
    finally:
        stop(proc)
        subprocess.run(SWAY + ["output", "*", "scale", "1"], capture_output=True)
    wire = open(log, errors="replace").read()
    preferred = re.findall(r"wp_fractional_scale_v1@\d+\.preferred_scale\((\d+)\)", wire)
    dest = re.findall(r"wp_viewport@\d+\.set_destination\((\d+), (\d+)\)", wire)
    buffers = [(int(w), int(h)) for w, h in
               re.findall(r"create_buffer\(new id wl_buffer@\d+, \d+, (\d+), (\d+),", wire)]
    scales = re.findall(r"wl_surface@\d+\.set_buffer_scale\((\d+)\)", wire)
    # The window fills the 1600x1000 output: 1066x666 logical at 1.5.
    widest = max(buffers, default=(0, 0))
    if preferred and dest:
        seen = (f"fractional-scale {int(preferred[-1]) / 120:g}, buffer {widest[0]}x{widest[1]} "
                f"shown at {dest[-1][0]}x{dest[-1][1]}")
        ok = abs(widest[0] - 1.5 * int(dest[-1][0])) <= 2
    else:
        seen = (f"no fractional-scale; buffer {widest[0]}x{widest[1]}, "
                f"buffer scale {scales[-1] if scales else 1} (the compositor scales it down)")
        ok = False
    record("fractional scaling 1.5 drawn at 1.5 (not drawn at 2 and scaled down)",
           ok if KIND == "rust" else None, seen)


def main():
    os.makedirs(OUT, exist_ok=True)
    work, home, db = prepare_home()
    try:
        first_start(home, db)
        proc = start(home, db, os.path.join(OUT, f"{KIND}.log"))
        try:
            check_window(wait_window())
            time.sleep(4)
            check_keys()
            subprocess.run(["grim", os.path.join(OUT, f"{KIND}-window.png")], check=False)
        finally:
            stop(proc)
        check_scale(home, db)
        check_ime(home, db, "Wayland text-input", {})
        if KIND == "cpp":
            check_ime(home, db, "QT_IM_MODULE=fcitx", {"QT_IM_MODULE": "fcitx"})
    finally:
        with open(os.path.join(OUT, f"{KIND}.json"), "w") as f:
            json.dump(results, f, indent=1, ensure_ascii=False)
        shutil.rmtree(work, ignore_errors=True)
    if any(r["ok"] is False for r in results):
        sys.exit(1 if KIND == "rust" else 0)


if __name__ == "__main__":
    main()

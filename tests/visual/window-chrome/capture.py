#!/usr/bin/env python3
"""Screenshot the main window chrome of a CasparCG client, scene by scene.

    capture.py CLIENT_BINARY OUT_DIR [SCENE ...]

CLIENT_BINARY is the C++ client (Shell/casparcg-client of a CMake build) or
the Rust one (target/*/caspar-client). Both take --sqlitepath and --rundown
and write the same database, so both get the same data: the scripted server
of oracle/smoke (one channel, two clips, one template) and the smoke rundown
(crates/caspar-e2e/tests/fixtures/smoke.xml).

The caller provides DISPLAY (an Xvfb screen of at least 1600x1000, see
run.sh). Each scene in scenes.txt is one start of the client with the
scene's theme and configuration rows, the window at the original form's
1460x950, then optionally one menu opened by a click on its title. The
picture is the client's window (import -window), plus the open menu when
there is one (the whole screen is grabbed, cropped to the window).

Scenes that name no menu are taken from the same start as the menus of their
theme, so a theme costs one start per scene line.

Other harnesses reuse this script with their own scene list: SCENES=<file>
(default scenes.txt next to this script). Besides menu=, a scene line can say
  size=WxH     the window size in logical pixels (default 1460x950)
  scale=F      QT_SCALE_FACTOR / WINIT_X11_SCALE_FACTOR (default 1); the
               window and the picture are size x F device pixels, so the
               screen must be big enough (run.sh of tests/visual/layouts
               starts a 3840x2400 one)
  keys=K,K     xdotool key names pressed in the window after it settled
  click=X,Y    a left click at logical window coordinates (after keys=)
The picture is cropped to the window's real geometry, so a client that keeps
a minimum size larger than size= shows it.
"""
import json
import os
import shutil
import signal
import socket
import sqlite3
import subprocess
import sys
import tempfile
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", "..", ".."))
SMOKE = os.path.join(ROOT, "oracle", "smoke")
FIXTURES = os.path.join(ROOT, "crates", "caspar-e2e", "tests", "fixtures")
WINDOW = os.environ.get("WINDOW_TITLE", "CasparCG Client v")
WIDTH, HEIGHT = 1460, 950


def free_port(kind=socket.SOCK_STREAM):
    s = socket.socket(socket.AF_INET, kind)
    s.bind(("127.0.0.1", 0))
    port = s.getsockname()[1]
    s.close()
    return port


def window_id(timeout=60):
    deadline = time.time() + timeout
    while time.time() < deadline:
        r = subprocess.run(["xdotool", "search", "--onlyvisible", "--name", WINDOW],
                           capture_output=True, text=True)
        ids = r.stdout.split()
        if ids:
            return ids[-1]
        time.sleep(0.5)
    raise SystemExit("no client window named %r" % WINDOW)


def window_geometry(win):
    r = subprocess.run(["xdotool", "getwindowgeometry", "--shell", win], capture_output=True, text=True)
    vals = dict(line.split("=", 1) for line in r.stdout.split() if "=" in line)
    return (int(vals.get("X", 0)), int(vals.get("Y", 0)),
            int(vals.get("WIDTH", WIDTH)), int(vals.get("HEIGHT", HEIGHT)))



def read_scenes():
    """scenes.txt: `name theme [menu=<x>,<title>] [Key=Value ...]`."""
    scenes = []
    path = os.environ.get("SCENES") or os.path.join(HERE, "scenes.txt")
    with open(path, encoding="utf-8") as f:
        for raw in f:
            line = raw.split("#", 1)[0].strip()
            if not line:
                continue
            words = line.split()
            scene = {"name": words[0], "theme": words[1], "menu": None, "rows": {},
                     "size": (WIDTH, HEIGHT), "scale": 1.0, "keys": [], "click": None}
            for word in words[2:]:
                key, _, value = word.partition("=")
                if key == "menu":
                    scene["menu"] = value
                elif key == "size":
                    w, _, h = value.partition("x")
                    scene["size"] = (int(w), int(h))
                elif key == "scale":
                    scene["scale"] = float(value)
                elif key == "keys":
                    scene["keys"] = value.split(",")
                elif key == "click":
                    x, _, y = value.partition(",")
                    scene["click"] = (int(x), int(y))
                else:
                    scene["rows"][key] = value
            scenes.append(scene)
    return scenes


def menu_positions():
    """menus.json: per client kind, the x of each menu title's centre and the
    y of the bar, measured on the window at the default font."""
    with open(os.path.join(HERE, "menus.json"), encoding="utf-8") as f:
        return json.load(f)


def set_rows(db_path, rows, amcp_port):
    db = sqlite3.connect(db_path)
    db.execute("DELETE FROM Device")
    db.execute("INSERT INTO Device (Name, Address, Port, Username, Password, Description, Version, Shadow, "
               "Channels, ChannelFormats, PreviewChannel, LockedChannel, TemplatePath, MediaPath, ServerPath) "
               "VALUES('Server', '127.0.0.1', ?, '', '', '', '', 'No', 1, '1080i5000', 0, 0, '', '', '')",
               (amcp_port,))
    for name, value in rows.items():
        if not db.execute("UPDATE Configuration SET Value=? WHERE Name=?", (value, name)).rowcount:
            db.execute("INSERT INTO Configuration (Name, Value) VALUES(?, ?)", (name, value))
    db.commit()
    db.close()


def main():
    binary, out_dir = sys.argv[1], sys.argv[2]
    only = set(sys.argv[3:])
    kind = "rust" if os.path.basename(binary) == "caspar-client" else "cpp"
    positions = menu_positions()[kind]
    os.makedirs(out_dir, exist_ok=True)
    work = tempfile.mkdtemp(prefix="caspar-visual-")
    home = os.path.join(work, "home")
    os.makedirs(home)
    db_path = os.path.join(work, "Database.s3db")
    rundown = os.path.join(work, "smoke.xml")
    shutil.copy(os.path.join(FIXTURES, "smoke.xml"), rundown)
    amcp_port = free_port()
    env = dict(os.environ, HOME=home, QT_QPA_PLATFORM="xcb", LANG="C.UTF-8", LC_ALL="C.UTF-8",
               TZ="UTC", QT_SCALE_FACTOR="1", QT_AUTO_SCREEN_SCALE_FACTOR="0", WINIT_X11_SCALE_FACTOR="1")
    server = subprocess.Popen([sys.executable, os.path.join(SMOKE, "fake_server.py"), str(amcp_port),
                               os.path.join(work, "server.log")], stdout=subprocess.PIPE, text=True)
    server.stdout.readline()

    try:
        first = subprocess.Popen([binary, "--sqlitepath", db_path], env=env,
                                 stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        window_id()
        time.sleep(3)
        first.send_signal(signal.SIGTERM)
        first.wait(30)
        # Every scene starts from the database as the first start left it, so
        # the rows one scene sets do not leak into the next.
        pristine = db_path + ".pristine"
        shutil.copy(db_path, pristine)
        base = {"HideWhatsNew": "true", "StartFullscreen": "false"}
        for scene in read_scenes():
            if only and scene["name"] not in only:
                continue
            # A start that was killed leaves markers behind, and the next start
            # would show a safe-start box or a status message about it.
            for marker in ("starting.marker", "running.marker"):
                path = os.path.join(home, ".CasparCG", "Client", marker)
                if os.path.exists(path):
                    os.remove(path)
            shutil.copy(pristine, db_path)
            set_rows(db_path, dict(base, Theme=scene["theme"], **scene["rows"]), amcp_port)
            f = scene["scale"]
            scene_env = dict(env, QT_SCALE_FACTOR=str(f), WINIT_X11_SCALE_FACTOR=str(f))
            # Panel geometry for tests/visual/layouts/geometry.py: the C++
            # client with tools/layout-probe preloaded (PROBE_LIB), which
            # prints PROBE lines into the scene's log a little before the
            # picture; the Rust client writes its dock's leaves to a file,
            # copied at the same moment.
            live_probe = os.path.join(work, "layout.probe")
            if os.path.exists(live_probe):
                os.remove(live_probe)
            if kind == "rust":
                scene_env["CASPAR_LAYOUT_PROBE"] = live_probe
            elif os.environ.get("PROBE_LIB"):
                scene_env["LD_PRELOAD"] = os.environ["PROBE_LIB"]
                scene_env["PROBE_MS"] = str(int(float(os.environ.get("SETTLE", "8")) * 1000) + 1000)
            client = subprocess.Popen([binary, "--sqlitepath", db_path, "--rundown", rundown], env=scene_env,
                                      stdout=open(os.path.join(out_dir, scene["name"] + ".log"), "w"),
                                      stderr=subprocess.STDOUT)
            try:
                win = window_id()
                subprocess.run(["xdotool", "windowmove", win, "0", "0"], check=False)
                w, h = scene["size"]
                subprocess.run(["xdotool", "windowsize", win, str(round(w * f)), str(round(h * f))], check=False)
                time.sleep(float(os.environ.get("SETTLE", "8")))
                x0, y0, ww, wh = window_geometry(win)
                if os.path.exists(live_probe):
                    shutil.copy(live_probe, os.path.join(out_dir, scene["name"] + ".probe"))
                # Park the pointer on the empty part of the rundown, inside the
                # window: a pointer that leaves the window can leave a hover
                # behind in egui, and the rundown's empty area shows none.
                subprocess.run(["xdotool", "mousemove", str(x0 + round(min(740, w // 2) * f)),
                                str(y0 + round(min(700, h - 100) * f))], check=False)
                time.sleep(0.5)
                for key in scene["keys"]:
                    # XTEST keys (--window would send synthetic events, which
                    # Qt and winit ignore) to the focused client window.
                    subprocess.run(["xdotool", "windowfocus", "--sync", win], check=False)
                    subprocess.run(["xdotool", "key", key], check=False)
                    time.sleep(1.0)
                if scene["click"]:
                    cx, cy = scene["click"]
                    subprocess.run(["xdotool", "mousemove", str(x0 + round(cx * f)), str(y0 + round(cy * f)),
                                    "click", "1"], check=False)
                    time.sleep(1.0)
                    subprocess.run(["xdotool", "mousemove", str(x0 + round(min(740, w // 2) * f)),
                                    str(y0 + round(min(700, h - 100) * f))], check=False)
                    time.sleep(1.0)
                if scene["keys"] or scene["click"]:
                    x0, y0, ww, wh = window_geometry(win)
                if scene["menu"]:
                    x, y = positions["titles"][scene["menu"]], positions["bar_y"]
                    subprocess.run(["xdotool", "mousemove", str(x0 + round(x * f)), str(y0 + round(y * f)),
                                    "click", "1"], check=False)
                    time.sleep(1.5)
                out = os.path.join(out_dir, scene["name"] + ".png")
                subprocess.run(["import", "-window", "root", "-crop",
                                "%dx%d+%d+%d" % (ww, wh, x0, y0), "+repage", out], check=True)
            finally:
                client.send_signal(signal.SIGTERM)
                try:
                    client.wait(15)
                except subprocess.TimeoutExpired:
                    client.kill()
                    client.wait()
            print(scene["name"], flush=True)
    finally:
        server.kill()
        shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    main()

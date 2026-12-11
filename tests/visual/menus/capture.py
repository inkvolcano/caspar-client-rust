#!/usr/bin/env python3
"""Screenshot every menu, submenu and context menu of a CasparCG client.

    capture.py CLIENT_BINARY OUT_DIR [SCENE ...]

Item 382. Builds on tests/visual/window-chrome/capture.py (same data: the
smoke server and rundown, the same window size and Xvfb screen) but a scene
here is a list of steps, so it can open a submenu or a right-click menu:

    name theme step step ... [ConfigName=Value ...]

Steps (run in order, 0.8 s apart):
    menu=<Title>        click a menu bar title (menus.json of window-chrome)
    hover=<point>       move the pointer there (opens a submenu, lights an entry)
    click=<point>       left click
    rclick=<point>      right click (opens a context menu)
    key=<keys>          xdotool key, e.g. key=ctrl+a

A <point> is a name from points.json, which gives the C++ and the Rust
client's own coordinates for it (their panels do not sit on the same pixels
in every scene), or a literal `x,y` used for both. Coordinates are window
relative. The picture is the screen from the window's corner on, so
an open menu shows even where it
leaves the window (the screen is grabbed from the window's corner).
"""
import json
import os
import shutil
import signal
import subprocess
import sys
import tempfile
import time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "window-chrome"))
import capture as chrome  # noqa: E402


SCREEN = (1600, 1000)


def read_scenes():
    scenes = []
    with open(os.path.join(HERE, "scenes.txt"), encoding="utf-8") as f:
        for raw in f:
            line = raw.split("#", 1)[0].strip()
            if not line:
                continue
            words = line.split()
            scene = {"name": words[0], "theme": words[1], "steps": [], "rows": {}}
            for word in words[2:]:
                key, _, value = word.partition("=")
                if key in ("menu", "hover", "click", "rclick", "key"):
                    scene["steps"].append((key, value))
                else:
                    scene["rows"][key] = value
            scenes.append(scene)
    return scenes


def point(points, kind, name):
    if "," in name and name.replace(",", "").replace("-", "").isdigit():
        x, y = name.split(",")
        return int(x), int(y)
    p = points[name]
    if isinstance(p, dict):
        p = p[kind]
    return int(p[0]), int(p[1])


def run_steps(steps, kind, x0, y0, bar, points):
    for step, value in steps:
        if step == "menu":
            x, y = bar["titles"][value], bar["bar_y"]
            subprocess.run(["xdotool", "mousemove", str(x0 + x), str(y0 + y), "click", "1"], check=False)
        elif step == "key":
            subprocess.run(["xdotool", "key", value], check=False)
        else:
            x, y = point(points, kind, value)
            args = ["xdotool", "mousemove", str(x0 + x), str(y0 + y)]
            if step == "click":
                args += ["click", "1"]
            elif step == "rclick":
                args += ["click", "3"]
            subprocess.run(args, check=False)
        time.sleep(float(os.environ.get("STEP", "0.8")))
    time.sleep(0.7)


def main():
    binary, out_dir = sys.argv[1], sys.argv[2]
    only = set(sys.argv[3:])
    kind = "rust" if os.path.basename(binary) == "caspar-client" else "cpp"
    bar = chrome.menu_positions()[kind]
    with open(os.path.join(HERE, "points.json"), encoding="utf-8") as f:
        points = json.load(f)
    os.makedirs(out_dir, exist_ok=True)
    work = tempfile.mkdtemp(prefix="caspar-menus-")
    home = os.path.join(work, "home")
    os.makedirs(home)
    db_path = os.path.join(work, "Database.s3db")
    rundown = os.path.join(work, "smoke.xml")
    shutil.copy(os.path.join(chrome.FIXTURES, "smoke.xml"), rundown)
    amcp_port = chrome.free_port()
    env = dict(os.environ, HOME=home, QT_QPA_PLATFORM="xcb", LANG="C.UTF-8", LC_ALL="C.UTF-8",
               TZ="UTC", QT_SCALE_FACTOR="1", QT_AUTO_SCREEN_SCALE_FACTOR="0", WINIT_X11_SCALE_FACTOR="1")
    server = subprocess.Popen([sys.executable, os.path.join(chrome.SMOKE, "fake_server.py"), str(amcp_port),
                               os.path.join(work, "server.log")], stdout=subprocess.PIPE, text=True)
    server.stdout.readline()
    try:
        first = subprocess.Popen([binary, "--sqlitepath", db_path], env=env,
                                 stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        chrome.window_id()
        time.sleep(3)
        first.send_signal(signal.SIGTERM)
        first.wait(30)
        base = {"HideWhatsNew": "true", "StartFullscreen": "false"}
        for scene in read_scenes():
            if only and scene["name"] not in only:
                continue
            for marker in ("starting.marker", "running.marker"):
                path = os.path.join(home, ".CasparCG", "Client", marker)
                if os.path.exists(path):
                    os.remove(path)
            chrome.set_rows(db_path, dict(base, Theme=scene["theme"], **scene["rows"]), amcp_port)
            client = subprocess.Popen([binary, "--sqlitepath", db_path, "--rundown", rundown], env=env,
                                      stdout=open(os.path.join(out_dir, scene["name"] + ".log"), "w"),
                                      stderr=subprocess.STDOUT)
            try:
                win = chrome.window_id()
                subprocess.run(["xdotool", "windowmove", win, "0", "0"], check=False)
                subprocess.run(["xdotool", "windowsize", win, str(chrome.WIDTH), str(chrome.HEIGHT)], check=False)
                time.sleep(float(os.environ.get("SETTLE", "8")))
                x0, y0 = chrome.window_origin(win)
                subprocess.run(["xdotool", "mousemove", str(x0 + 740), str(y0 + 700)], check=False)
                time.sleep(0.5)
                run_steps(scene["steps"], kind, x0, y0, bar, points)
                out = os.path.join(out_dir, scene["name"] + ".png")
                # The whole screen from the window's corner: a menu that opens
                # past the window's right edge (the ≡ menus of the right
                # column do in the C++ client) is in the picture too.
                subprocess.run(["import", "-window", "root", "-crop",
                                "%dx%d+%d+%d" % (SCREEN[0] - x0, SCREEN[1] - y0, x0, y0), "+repage", out],
                               check=True)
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

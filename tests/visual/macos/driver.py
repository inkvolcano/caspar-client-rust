#!/usr/bin/env python3
"""macOS side-by-side driver (work item 389): screenshots one CasparCG
client, C++ or Rust, in every scene of scenes.txt under each theme.

    driver.py --exe CLIENT --kind cpp|rust --out DIR [--scale 1|2]
              [--themes Flat Curve Light] [--only SCENE ...] [--settle 8]

CLIENT is the executable inside the app bundle (Contents/MacOS/...), so the
process is the app: its menu bar, Dock icon and Info.plist are the bundle's.

First the main display is put at the scale (Driver.swift): a display mode
drawn at that many pixels per point that holds the window, else a virtual
display at that scale made the main display, else ("toolkit") the display
stays as it is and both clients are told QT_SCALE_FACTOR (the C++ client is
Qt; the Rust client reads it as Qt does). DIR/display.json says which.

Then, per theme, the client starts on a fresh copy of the fixture database
(seed.py points it at oracle/smoke/fake_server.py and sets the theme) with
the smoke rundown open, its window is placed at the top left with the
original form's 1460x950 points, and each scene runs: menus and entries
are pressed by name with the Accessibility API, keys sent with CGEvent,
and the whole main display grabbed with screencapture. What the scene
opened is closed again before the next one.

Needs Accessibility and Screen Recording for the process running it (the
GitHub macOS runners grant both to the runner's shell); DIR/trusted.json
says what was granted; the run stops when the first picture of the window
is still the bare desktop. It also stops, after writing what it has, when a
client exits during a scene. Each scene in DIR/scenes.json carries how much
of the screen it changed from the plain window (about 0 when nothing opened)
and notes: a name not found, an entry found but disabled, keys not sent.

Needs Pillow.
"""
import argparse
import json
import os
import shutil
import socket
import subprocess
import sys
import tempfile
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
WIDTH, HEIGHT = 1460, 950
# What the display needs to hold, in points: the window, the menu bar above
# it and a little room.
NEED_W, NEED_H = 1500, 1000
VIRTUAL_W, VIRTUAL_H = 1600, 1050
TITLE = "CasparCG Client v"


def log(*a):
    print(*a, flush=True)


class Driver:
    """Driver.swift, compiled once."""

    def __init__(self, work):
        self.bin = work / "driver"
        subprocess.run(["swiftc", "-O", "-o", str(self.bin), str(HERE / "Driver.swift")], check=True)

    def __call__(self, *args, check=False):
        r = subprocess.run([str(self.bin), *map(str, args)], capture_output=True, text=True, timeout=60)
        line = (r.stdout.strip().splitlines() or ["{}"])[-1]
        try:
            answer = json.loads(line)
        except ValueError:
            answer = {"error": r.stdout + r.stderr}
        if check and (r.returncode or "error" in answer):
            raise RuntimeError(f"driver {' '.join(map(str, args))}: {answer} {r.stderr}")
        return answer

    def start(self, *args):
        return subprocess.Popen([str(self.bin), *map(str, args)], stdout=subprocess.PIPE, text=True)


def set_display(drv, scale, out):
    """Puts the main display at `scale`. Returns (mode, virtual process)."""
    before = drv("screen")
    log("display before:", {k: v for k, v in before.items() if k != "modes"})
    record = {"before": before, "scale": scale}
    mode, virtual = None, None
    cur = before.get("mode", {})
    if round(before.get("scale", 1)) == scale and cur.get("width", 0) >= NEED_W and cur.get("height", 0) >= NEED_H:
        mode = "display"
    else:
        r = drv("set-scale", scale, NEED_W, NEED_H)
        record["set-scale"] = r
        log("set-scale:", r.get("result"), r.get("wanted"))
        if r.get("result") == "display":
            mode = "display"
    if mode is None:
        virtual = drv.start("virtual", VIRTUAL_W, VIRTUAL_H, scale)
        line = virtual.stdout.readline()
        try:
            r = json.loads(line)
        except ValueError:
            r = {"error": line}
        record["virtual"] = r
        log("virtual display:", r.get("result") or r.get("error"))
        if r.get("result") == "virtual":
            mode = "virtual"
        else:
            virtual.terminate()
            virtual = None
            mode = "toolkit"
    record["mode"] = mode
    record["after"] = drv("screen")
    log("display now:", {k: v for k, v in record["after"].items() if k != "modes"}, "mode", mode)
    (out / "display.json").write_text(json.dumps(record, indent=1))
    return mode, virtual


def free_port():
    s = socket.socket()
    s.bind(("127.0.0.1", 0))
    p = s.getsockname()[1]
    s.close()
    return p


def read_scenes(only):
    scenes = []
    for raw in (HERE / "scenes.txt").read_text().splitlines():
        line = raw.split("#", 1)[0].strip()
        if not line:
            continue
        name, _, rest = line.partition(" ")
        scene = {"name": name}
        # key=value pairs; a value runs to the next key=.
        key = None
        for word in rest.split(" "):
            k, eq, v = word.partition("=")
            if eq and k in ("menu", "item", "keys", "hover", "inactive", "again"):
                key = k
                scene[key] = v
            elif key:
                scene[key] += " " + word
        if not only or name in only:
            scenes.append(scene)
    return scenes


class Client:
    def __init__(self, args, drv, home, env_extra):
        self.args, self.drv, self.home, self.env_extra = args, drv, home, env_extra
        self.proc = None

    def start(self, extra):
        env = dict(os.environ)
        env["HOME"] = str(self.home)
        env["TZ"] = "UTC"
        env.pop("QT_SCALE_FACTOR", None)
        env.update(self.env_extra)
        self.out = open(self.home / f"client-{time.time():.0f}.out", "wb")
        self.proc = subprocess.Popen([self.args.exe, *extra], env=env, stdout=self.out,
                                     stderr=subprocess.STDOUT, cwd=str(self.home))
        return self

    def window(self, timeout=90):
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            if self.proc.poll() is not None:
                raise RuntimeError(f"the client exited with {self.proc.returncode} before its window showed")
            w = self.drv("window", self.proc.pid, TITLE)
            if w.get("found"):
                return w["window"]
            time.sleep(0.5)
        raise RuntimeError(f"no window titled '{TITLE}...' (windows: {self.drv('windows', self.proc.pid)})")

    def stop(self):
        if self.proc and self.proc.poll() is None:
            self.proc.kill()
            self.proc.wait(30)
        self.out.close()


def shot(path):
    subprocess.run(["screencapture", "-x", "-m", "-t", "png", str(path)], check=True, timeout=30)


def press(drv, pid, names, note):
    r = drv("press", pid, names)
    if not r.get("found"):
        note.append(f"'{names}' not found by name")
    elif r.get("element", {}).get("enabled") is False:
        note.append(f"'{names}' found but disabled")
    elif r.get("how") == "nothing":
        note.append(f"'{names}' found but could not be pressed")
    return r


# A pixel counts as changed when a channel moves by more than this, as in
# compare.py.
THRESHOLD = 24


def changed(a, b, box=None):
    """The share (0-1) of pixels that differ between two pictures of the
    screen, within `box` (x, y, w, h in pixels) when given."""
    from PIL import Image, ImageChops
    ia, ib = Image.open(a).convert("RGB"), Image.open(b).convert("RGB")
    if ia.size != ib.size:
        return 1.0
    if box:
        x, y, w, h = (int(v) for v in box)
        ia, ib = ia.crop((x, y, x + w, y + h)), ib.crop((x, y, x + w, y + h))
    d = ImageChops.difference(ia, ib).convert("L").point(lambda v: 255 if v > THRESHOLD else 0)
    return d.histogram()[255] / float(max(ia.size[0] * ia.size[1], 1))


def tidy(drv, pid):
    """Closes what a scene left open: Escape twice, then any window beside
    the main one by its close button, then leaves full screen."""
    drv("keys", "Escape")
    time.sleep(0.4)
    drv("keys", "Escape")
    time.sleep(0.6)
    for w in drv("windows", pid).get("windows", []):
        if not w.get("title", "").startswith(TITLE) and w.get("subrole") != "AXUnknown":
            title = w.get("title", "")
            b = drv("button", pid, title, "close") if title else {}
            f = b.get("element", {}).get("frame")
            if f:
                drv("click", f["x"] + f["w"] / 2, f["y"] + f["h"] / 2)
                time.sleep(0.6)


def run_scene(drv, client, scene, factor, win):
    pid = client.proc.pid
    note = []
    if scene.get("inactive"):
        subprocess.run(["open", "-a", "Finder"], check=False)
        time.sleep(1.5)
    if scene.get("hover"):
        b = drv("button", pid, TITLE, scene["hover"])
        f = b.get("element", {}).get("frame")
        if f:
            drv("move", f["x"] + f["w"] / 2, f["y"] + f["h"] / 2)
        else:
            note.append(f"no {scene['hover']} button")
        time.sleep(1)
    if scene.get("menu"):
        press(drv, pid, scene["menu"], note)
        time.sleep(1.2)
    if scene.get("item"):
        press(drv, pid, scene["item"], note)
        time.sleep(3 if scene.get("again") else 2)
    if scene.get("keys"):
        r = drv("keys", scene["keys"])
        if "error" in r:
            note.append(f"keys {scene['keys']}: {r['error']}")
        time.sleep(2)
    path = client.args.out / f"{client.theme}-{scene['name']}.png"
    shot(path)
    plain = client.args.out / f"{client.theme}-window.png"
    # How much of the screen the scene changed from the plain window: about
    # 0 for a menu or dialog that did not open.
    share = changed(plain, path) if scene["name"] != "window" and plain.exists() else None
    if scene.get("again"):
        if scene.get("menu"):
            press(drv, pid, scene["menu"], note)
            time.sleep(1.2)
        if scene.get("item"):
            press(drv, pid, scene["item"], note)
        time.sleep(3)
    # Back to the plain window: frontmost, pointer parked on the rundown.
    if scene["name"] != "window":
        tidy(drv, pid)
    drv("activate", pid)
    park(drv, win, factor)
    time.sleep(0.5)
    return note, share


def check_window_in_picture(desktop, picture, win):
    """Stops the run when the window's area of the first picture is still the
    desktop: screencapture without Screen Recording leaves other apps out,
    and every comparison would then read 0 %."""
    from PIL import Image
    with Image.open(picture) as im:
        # Pixels per point: the picture is the main display at its scale.
        px = im.size[0] / float(SCREEN_POINTS.get("w") or im.size[0])
    f = win["frame"]
    box = (f["x"] * px, f["y"] * px, f["w"] * px, f["h"] * px)
    share = changed(desktop, picture, box)
    log(f"window area differs from the desktop in {100 * share:.1f} % of pixels")
    if share < 0.2:
        raise RuntimeError("the window is not in the picture (Screen Recording not granted?); "
                           f"only {100 * share:.1f} % of its area differs from the bare desktop")


# The main display's width in points, once the display is set.
SCREEN_POINTS = {}


def park(drv, win, factor):
    f = win["frame"]
    drv("move", f["x"] + 740 * factor, f["y"] + 700 * factor)


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--exe", required=True)
    p.add_argument("--kind", required=True, choices=["cpp", "rust"])
    p.add_argument("--out", required=True, type=Path)
    p.add_argument("--scale", type=int, default=1, choices=[1, 2])
    p.add_argument("--themes", nargs="+", default=["Flat", "Curve", "Light"])
    p.add_argument("--only", nargs="*", default=[])
    p.add_argument("--settle", type=float, default=8)
    args = p.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    work = Path(tempfile.mkdtemp(prefix="caspar-sbs-"))
    home = work / "home"
    home.mkdir()
    db = work / "Database.s3db"
    rundown = work / "smoke.xml"
    shutil.copy(ROOT / "crates/caspar-e2e/tests/fixtures/smoke.xml", rundown)

    drv = Driver(work)
    trusted = drv("trusted")
    log("permissions:", trusted)
    (args.out / "trusted.json").write_text(json.dumps(trusted))
    if not trusted.get("accessibility"):
        sys.exit("no Accessibility permission: menus and windows cannot be found")
    if not trusted.get("screenRecording"):
        # The preflight answers for this helper; screencapture may still be
        # allowed. The first window picture decides (check_window_in_picture).
        log("warning: Screen Recording not granted to the driver; checking the first picture")
    mode, virtual = set_display(drv, args.scale, args.out)
    SCREEN_POINTS["w"] = drv("screen").get("bounds", {}).get("w")
    env = {}
    factor = 1.0
    if mode == "toolkit" and args.scale != 1:
        # The window is drawn at the scale in points too, so it is as big
        # as the scale times the form; macOS keeps it on the screen.
        env["QT_SCALE_FACTOR"] = str(args.scale)
        factor = float(args.scale)

    port = free_port()
    server = subprocess.Popen([sys.executable, str(ROOT / "oracle/smoke/fake_server.py"), str(port),
                               str(work / "server.log")])
    time.sleep(1)
    summary = []
    failures = []
    # The desktop alone, to tell a picture of the window from one where
    # screencapture left other apps' windows out (no Screen Recording).
    desktop = args.out / "desktop.png"
    shot(desktop)
    try:
        # A first start makes the database (both clients create the schema).
        first = Client(args, drv, home, env).start(["--sqlitepath", str(db)])
        try:
            first.window()
            time.sleep(3)
        finally:
            first.stop()
        for theme in args.themes:
            for marker in ("starting.marker", "running.marker"):
                (home / ".CasparCG/Client" / marker).unlink(missing_ok=True)
            subprocess.run([sys.executable, str(HERE / "seed.py"), str(db), str(port), f"Theme={theme}",
                            "HideWhatsNew=true", "StartFullscreen=false"], check=True)
            client = Client(args, drv, home, env).start(["--sqlitepath", str(db), "--rundown", str(rundown)])
            client.theme = theme
            try:
                client.window()
                pid = client.proc.pid
                drv("activate", pid)
                for _ in range(2):
                    win = drv("place", pid, TITLE, 0, 0, WIDTH * factor, HEIGHT * factor, check=True)["window"]
                    time.sleep(args.settle if _ == 0 else 1)
                park(drv, win, factor)
                for scene in read_scenes(args.only):
                    note, share = run_scene(drv, client, scene, factor, win)
                    entry = {"scene": f"{theme}-{scene['name']}", "note": "; ".join(note),
                             "changed": None if share is None else round(100 * share, 1)}
                    if scene["name"] == "window":
                        check_window_in_picture(desktop, args.out / f"{theme}-window.png", win)
                    code = client.proc.poll()
                    if code is not None:
                        # The scene's keys would go to whatever app is in front
                        # now, and its pictures would be the desktop.
                        entry["note"] = (entry["note"] + "; " if entry["note"] else "") + \
                            f"the client exited with {code} during this scene"
                        failures.append(f"{entry['scene']}: the client exited with {code}")
                    summary.append(entry)
                    log(entry["scene"], f"changed {entry['changed']} %", entry["note"])
                    if code is not None:
                        break
            finally:
                client.stop()
    finally:
        server.kill()
        if virtual:
            virtual.terminate()
        (args.out / "scenes.json").write_text(json.dumps(
            {"kind": args.kind, "scale": args.scale, "display": mode, "scenes": summary,
             "failures": failures}, indent=1))
        for f in list((home / ".CasparCG/Client/Logs").glob("*.log")) + list(home.glob("client-*.out")):
            shutil.copy(f, args.out / f"log-{f.name}")
        shutil.rmtree(work, ignore_errors=True)
    if failures:
        sys.exit("failed:\n" + "\n".join(failures))


if __name__ == "__main__":
    main()

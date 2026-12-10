#!/usr/bin/env python3
"""The visual sweep: any scene, in both clients, every theme, 100 % and 250 %.

    sweep.py [options] [SCENE ...]

    --cpp BINARY      the C++ client (Shell/casparcg-client of a CMake build;
                      default oracle/smoke/build/Shell/casparcg-client)
    --rust BINARY     the Rust client (default target/debug/caspar-client)
    --themes LIST     comma list of Flat,Curve,Light (default all three;
                      Flat is what the C++ Settings call the default theme)
    --scales LIST     comma list of scale factors (default 1,2.5)
    --out DIR         default target/visual/sweep
    --only cpp|rust   capture one client only; the other's pictures already
                      in DIR are compared again (keep the slow C++ captures,
                      re-shoot Rust after a fix)
    --compare-only    capture nothing, compare what is in DIR
    --jobs N          runs (one client, theme and scale) at once, each on
                      its own Xvfb (default 1; 3 fits 4 cores)
    --first-display N the first Xvfb display number (default 90)
    --display :N      use this X display instead of starting Xvfb (one job)

SCENE is a scene file name from scenes/ without .scene, or a glob of them
(`dialog-*`); none means every scene. Write a scene file per thing to look at
(the grammar is in scenes/README.md). Each scene is one start of each
client per theme and scale, on the same data: a fresh database with one
server on the scripted fake server of oracle/smoke, the smoke rundown open,
What's New hidden, the clock fixed by libfaketime when it is installed, the
window at the C++ form's 1460x950 (times the scale), placed at 0,0.

Scale is QT_SCALE_FACTOR for Qt and WINIT_X11_SCALE_FACTOR for the Rust
window (both toolkits' own device-pixel-ratio paths, as Windows display
scaling drives them). Window sizes and click points in scenes are logical
pixels; they are multiplied by the scale.

Out: DIR/<client>/<theme>@<scale>/<shot>.png, DIR/compare/<theme>@<scale>/<shot>.png
(C++ | Rust | difference), DIR/summary.md (one table row per picture) and
DIR/summary.json.
"""
import argparse
import concurrent.futures
import fnmatch
import json
import os
import queue
import shutil
import signal
import socket
import sqlite3
import subprocess
import sys
import tempfile
import threading
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", "..", ".."))
sys.path.insert(0, HERE)
import compare  # noqa: E402

SMOKE = os.path.join(ROOT, "oracle", "smoke")
FIXTURES = os.path.join(ROOT, "crates", "caspar-e2e", "tests", "fixtures")
WINDOW = os.environ.get("WINDOW_TITLE", "CasparCG Client v")
LIBFAKETIME = "/usr/lib/x86_64-linux-gnu/faketime/libfaketime.so.1"
FAKETIME = "@2026-12-10 20:00:00"
THEMES = ["Flat", "Curve", "Light"]
SCALES = [1.0, 2.5]
DEFAULT_SIZE = (1460, 950)
# The largest window at the largest scale, plus room for dialogs that open
# beside it.
SCREEN = (3800, 2500)


# ---------------------------------------------------------------- scenes


class Scene:
    """One scenes/<name>.scene file; see scenes/README.md."""

    def __init__(self, path):
        self.name = os.path.basename(path)[:-len(".scene")]
        self.rows = {}
        self.rundown = os.path.join(FIXTURES, "smoke.xml")
        self.size = DEFAULT_SIZE
        self.themes = None
        self.scales = None
        self.settle = None
        self.steps = []
        with open(path, encoding="utf-8") as f:
            for number, raw in enumerate(f, 1):
                line = raw.split("#", 1)[0].strip()
                if not line:
                    continue
                word, _, rest = line.partition(" ")
                rest = rest.strip()
                where = "%s:%d" % (path, number)
                if word == "rows":
                    for pair in rest.split():
                        key, sep, value = pair.partition("=")
                        if not sep:
                            raise SystemExit("%s: rows wants Name=Value" % where)
                        self.rows[key] = value
                elif word == "rundown":
                    self.rundown = None if rest == "none" else os.path.join(ROOT, rest)
                elif word == "size":
                    w, _, h = rest.partition("x")
                    self.size = (int(w), int(h))
                elif word == "themes":
                    self.themes = rest.replace(",", " ").split()
                elif word == "scales":
                    self.scales = [float(s) for s in rest.replace(",", " ").split()]
                elif word == "settle":
                    self.settle = float(rest)
                elif word in ("key", "type", "click", "rclick", "dclick", "move", "wait", "shot", "focus",
                              "drag"):
                    self.steps.append((word, rest, where))
                else:
                    raise SystemExit("%s: unknown step %r" % (where, word))
        if not any(step[0] == "shot" for step in self.steps):
            self.steps.append(("shot", "window", path))

    def shots(self):
        names = []
        for word, rest, _ in self.steps:
            if word == "shot":
                kind, _, suffix = rest.partition(" ")
                names.append(self.name + ("-" + suffix.strip() if suffix.strip() else ""))
        return names


def find_scenes(patterns):
    folder = os.path.join(HERE, "scenes")
    names = sorted(f[:-len(".scene")] for f in os.listdir(folder) if f.endswith(".scene"))
    if patterns:
        picked = [n for n in names if any(fnmatch.fnmatch(n, p) for p in patterns)]
        missing = [p for p in patterns if not any(fnmatch.fnmatch(n, p) for n in names)]
        if missing:
            raise SystemExit("no scene matches %s (see %s)" % (", ".join(missing), folder))
        names = picked
    return [Scene(os.path.join(folder, n + ".scene")) for n in names]


def load_targets():
    with open(os.path.join(HERE, "targets.json"), encoding="utf-8") as f:
        return json.load(f)


# ---------------------------------------------------------------- X helpers


def free_port(kind=socket.SOCK_STREAM):
    s = socket.socket(socket.AF_INET, kind)
    s.bind(("127.0.0.1", 0))
    port = s.getsockname()[1]
    s.close()
    return port


def xenv(display):
    return dict(os.environ, DISPLAY=display)


def xdo(display, *args):
    return subprocess.run(["xdotool"] + [str(a) for a in args], capture_output=True, text=True,
                          env=xenv(display))


def main_window(display, timeout=90):
    deadline = time.time() + timeout
    while time.time() < deadline:
        ids = xdo(display, "search", "--onlyvisible", "--name", WINDOW).stdout.split()
        if ids:
            return ids[-1]
        time.sleep(0.5)
    raise RuntimeError("no client window named %r" % WINDOW)


def geometry(display, win):
    out = xdo(display, "getwindowgeometry", "--shell", win).stdout
    vals = dict(line.split("=", 1) for line in out.split() if "=" in line)
    return (int(vals.get("X", 0)), int(vals.get("Y", 0)), int(vals.get("WIDTH", 0)),
            int(vals.get("HEIGHT", 0)))


def grab(display, rect, out):
    x, y, w, h = rect
    subprocess.run(["import", "-window", "root", "-crop", "%dx%d+%d+%d" % (w, h, x, y), "+repage", out],
                   check=True, env=xenv(display))


# ---------------------------------------------------------------- one run


class Run:
    """One client at one theme and scale: a fresh home and database, then a
    start per scene."""

    def __init__(self, display, kind, binary, theme, scale, out_dir, targets, log):
        self.display = display
        self.kind, self.binary, self.theme, self.scale = kind, binary, theme, scale
        self.out_dir, self.targets, self.log = out_dir, targets[kind], log
        self.work = tempfile.mkdtemp(prefix="caspar-sweep-")
        self.home = os.path.join(self.work, "home")
        os.makedirs(self.home)
        self.db = os.path.join(self.work, "Database.s3db")
        self.amcp_port = free_port()
        self.server = subprocess.Popen([sys.executable, os.path.join(SMOKE, "fake_server.py"),
                                        str(self.amcp_port), os.path.join(self.work, "server.log")],
                                       stdout=subprocess.PIPE, text=True)
        self.server.stdout.readline()
        self.env = dict(os.environ, DISPLAY=display, HOME=self.home, QT_QPA_PLATFORM="xcb", LANG="C.UTF-8", LC_ALL="C.UTF-8",
                        TZ="UTC", QT_AUTO_SCREEN_SCALE_FACTOR="0", QT_SCALE_FACTOR=fmt(scale),
                        QT_ENABLE_HIGHDPI_SCALING="1",
                        # The Rust client reads QT_SCALE_FACTOR as Qt does
                        # (d7f67236): winit's own factor on top would scale
                        # it twice.
                        WINIT_X11_SCALE_FACTOR="1")
        self.env.pop("QT_SCREEN_SCALE_FACTORS", None)
        self.first_start()

    def first_start(self):
        """The first start writes the database the way each client writes it."""
        client = subprocess.Popen([self.binary, "--sqlitepath", self.db], env=self.env,
                                  stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        try:
            main_window(self.display)
            time.sleep(3)
        finally:
            stop(client)
        # Every scene starts from this database, so nothing a scene sets or
        # a client saves at quit (layout, Simple Mode, window state) carries
        # over to the next scene.
        shutil.copy(self.db, self.db + ".first")

    def set_rows(self, rows):
        db = sqlite3.connect(self.db)
        db.execute("DELETE FROM Device")
        db.execute("INSERT INTO Device (Name, Address, Port, Username, Password, Description, Version, Shadow, "
                   "Channels, ChannelFormats, PreviewChannel, LockedChannel, TemplatePath, MediaPath, ServerPath) "
                   "VALUES('Server', '127.0.0.1', ?, '', '', '', '', 'No', 1, '1080i5000', 0, 0, '', '', '')",
                   (self.amcp_port,))
        for name, value in rows.items():
            if not db.execute("UPDATE Configuration SET Value=? WHERE Name=?", (value, name)).rowcount:
                db.execute("INSERT INTO Configuration (Name, Value) VALUES(?, ?)", (name, value))
        db.commit()
        db.close()

    def px(self, value):
        return int(round(value * self.scale))

    def point(self, text):
        """`x,y` in logical pixels from the window's top left, or a name
        from targets.json; returns screen pixels."""
        text = text.strip()
        if text in self.targets:
            x, y = self.targets[text]
        elif "," in text:
            x, y = (float(v) for v in text.split(","))
        else:
            raise RuntimeError("no target %r for the %s client in targets.json" % (text, self.kind))
        return self.origin[0] + self.px(x), self.origin[1] + self.px(y)

    def shoot(self, scene):
        for marker in ("starting.marker", "running.marker"):
            path = os.path.join(self.home, ".CasparCG", "Client", marker)
            if os.path.exists(path):
                os.remove(path)
        rows = {"HideWhatsNew": "true", "StartFullscreen": "false",
                "OscMonitorPort": str(free_port(socket.SOCK_DGRAM)),
                "OscControlPort": str(free_port(socket.SOCK_DGRAM)),
                "OscWebSocketPort": str(free_port())}
        rows.update(scene.rows)
        rows["Theme"] = self.theme
        shutil.copy(self.db + ".first", self.db)
        self.set_rows(rows)
        areas = os.path.join(self.work, "areas.txt")
        if os.path.exists(areas):
            os.remove(areas)
        env = dict(self.env, CASPAR_VISUAL_AREAS=areas)
        if os.path.exists(LIBFAKETIME) and not os.environ.get("NO_FAKETIME"):
            env.update(LD_PRELOAD=LIBFAKETIME, FAKETIME=FAKETIME, FAKETIME_DONT_RESET="1",
                       FAKETIME_DONT_FAKE_MONOTONIC="1")
        args = [self.binary, "--sqlitepath", self.db]
        if scene.rundown:
            rundown = os.path.join(self.work, os.path.basename(scene.rundown))
            shutil.copy(scene.rundown, rundown)
            args += ["--rundown", rundown]
        log = open(os.path.join(self.out_dir, scene.name + ".log"), "w")
        client = subprocess.Popen(args, env=env, stdout=log, stderr=subprocess.STDOUT)
        shots = []
        try:
            win = main_window(self.display)
            xdo(self.display, "windowmove", win, 0, 0)
            xdo(self.display, "windowsize", win, self.px(scene.size[0]), self.px(scene.size[1]))
            settle = scene.settle if scene.settle is not None else float(os.environ.get("SETTLE", "8"))
            time.sleep(settle)
            x0, y0, _, _ = geometry(self.display, win)
            self.origin = (x0, y0)
            self.window = (x0, y0, self.px(scene.size[0]), self.px(scene.size[1]))
            xdo(self.display, "windowfocus", "--sync", win)
            # Park the pointer on the empty part of the rundown: egui keeps a
            # hover of a pointer that left the window.
            xdo(self.display, "mousemove", *self.point("park"))
            time.sleep(0.5)
            for word, rest, where in scene.steps:
                try:
                    shot = self.step(scene, word, rest, client, win, areas)
                except Exception as e:  # noqa: BLE001  one bad step must not stop the sweep
                    self.log("%s %s@%s: %s: %s" % (self.kind, self.theme, fmt(self.scale), where, e))
                    continue
                if shot:
                    shots.append(shot)
        except RuntimeError as e:
            self.log("%s %s@%s %s: %s" % (self.kind, self.theme, fmt(self.scale), scene.name, e))
        finally:
            stop(client)
            log.close()
        return shots

    def step(self, scene, word, rest, client, win, areas):
        if word == "key":
            for key in rest.split():
                xdo(self.display, "key", "--clearmodifiers", key)
                time.sleep(0.15)
        elif word == "type":
            xdo(self.display, "type", "--delay", 30, rest)
        elif word in ("click", "rclick", "dclick"):
            x, y = self.point(rest)
            button = "3" if word == "rclick" else "1"
            repeat = ["--repeat", "2", "--delay", "80"] if word == "dclick" else []
            xdo(self.display, "mousemove", x, y)
            time.sleep(0.2)
            xdo(self.display, "click", *repeat, button)
        elif word == "drag":
            start, _, end = rest.partition(" ")
            (x1, y1), (x2, y2) = self.point(start), self.point(end)
            xdo(self.display, "mousemove", x1, y1)
            xdo(self.display, "mousedown", 1)
            for i in range(1, 11):
                xdo(self.display, "mousemove", x1 + (x2 - x1) * i // 10, y1 + (y2 - y1) * i // 10)
                time.sleep(0.05)
            time.sleep(0.3)
            if not rest.endswith(" hold"):
                xdo(self.display, "mouseup", 1)
        elif word == "move":
            xdo(self.display, "mousemove", *self.point(rest))
        elif word == "focus":
            xdo(self.display, "windowfocus", "--sync", win)
        elif word == "wait":
            time.sleep(float(rest))
        elif word == "shot":
            time.sleep(float(os.environ.get("SHOT_WAIT", "1.2")))
            kind, _, suffix = rest.partition(" ")
            name = scene.name + ("-" + suffix.strip() if suffix.strip() else "")
            rect, note = self.shot_rect(kind or "window", client, win, areas)
            out = os.path.join(self.out_dir, name + ".png")
            grab(self.display, rect, out)
            with open(os.path.join(self.out_dir, name + ".json"), "w") as f:
                json.dump({"rect": rect, "window": self.window, "note": note}, f)
            return name
        return None

    def shot_rect(self, kind, client, win, areas):
        if kind == "window":
            return self.window, ""
        if kind == "screen":
            return (0, 0) + SCREEN, ""
        if kind.startswith("region="):
            x, y, w, h = (float(v) for v in kind[len("region="):].split(","))
            return (self.origin[0] + self.px(x), self.origin[1] + self.px(y), self.px(w), self.px(h)), ""
        if kind == "dialog":
            rect = self.dialog_rect(client, win, areas)
            if rect:
                return rect, ""
            return self.window, "no dialog found: the whole window"
        raise RuntimeError("unknown shot %r (window, dialog, screen, region=x,y,w,h)" % kind)

    def dialog_rect(self, client, win, areas):
        """The C++ dialog is a window of its own; the Rust one is an egui
        area inside the main window, which CASPAR_VISUAL_AREAS lists."""
        if self.kind == "cpp":
            best = None
            for other in xdo(self.display, "search", "--onlyvisible", "--pid", client.pid).stdout.split():
                if other == win:
                    continue
                x, y, w, h = geometry(self.display, other)
                if w > 60 and h > 40 and (best is None or w * h > best[2] * best[3]):
                    best = (x, y, w, h)
            return best
        if not os.path.exists(areas):
            return None
        _, _, ww, wh = self.window
        best = None
        with open(areas, encoding="utf-8") as f:
            for line in f:
                words = line.split()
                if len(words) < 5 or words[0] not in ("Middle", "Foreground"):
                    continue
                x, y, w, h = (int(v) for v in words[1:5])
                if w * h > 0.9 * ww * wh or w < 60 or h < 40:
                    continue
                if best is None or w * h > best[2] * best[3]:
                    best = (x, y, w, h)
        if best is None:
            return None
        # Content pixels only: clip to the window.
        x, y, w, h = best
        x, y = max(x, 0), max(y, 0)
        w, h = min(w, ww - x), min(h, wh - y)
        return (self.origin[0] + x, self.origin[1] + y, w, h)

    def close(self):
        self.server.kill()
        shutil.rmtree(self.work, ignore_errors=True)


def stop(client):
    if client.poll() is not None:
        return
    client.send_signal(signal.SIGTERM)
    try:
        client.wait(15)
    except subprocess.TimeoutExpired:
        client.kill()
        client.wait()


def fmt(scale):
    return ("%g" % scale)


# ---------------------------------------------------------------- main


def start_xvfb(number):
    display = ":%d" % number
    xvfb = subprocess.Popen(["Xvfb", display, "-screen", "0", "%dx%dx24" % SCREEN, "-noreset", "-nolisten", "tcp"],
                            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    time.sleep(1.5)
    if xvfb.poll() is not None:
        raise SystemExit("Xvfb %s did not start (display in use? try --first-display)" % display)
    return display, xvfb


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--cpp", default=os.path.join(ROOT, "oracle", "smoke", "build", "Shell", "casparcg-client"))
    parser.add_argument("--rust", default=os.path.join(ROOT, "target", "debug", "caspar-client"))
    parser.add_argument("--themes", default=",".join(THEMES))
    parser.add_argument("--scales", default=",".join(fmt(s) for s in SCALES))
    parser.add_argument("--out", default=os.path.join(ROOT, "target", "visual", "sweep"))
    parser.add_argument("--only", choices=["cpp", "rust"])
    parser.add_argument("--compare-only", action="store_true")
    parser.add_argument("--display")
    parser.add_argument("--jobs", type=int, default=1)
    parser.add_argument("--first-display", type=int, default=90)
    parser.add_argument("scenes", nargs="*")
    args = parser.parse_args()

    scenes = find_scenes(args.scenes)
    themes = [t for t in args.themes.split(",") if t]
    scales = [float(s) for s in args.scales.split(",") if s]
    out = os.path.abspath(args.out)
    os.makedirs(out, exist_ok=True)
    problems = []
    lock = threading.Lock()

    def log(text):
        with lock:
            problems.append(text)
            print(text, file=sys.stderr, flush=True)

    if not args.compare_only:
        kinds = [k for k in ("cpp", "rust") if not args.only or args.only == k]
        binaries = {"cpp": os.path.abspath(args.cpp), "rust": os.path.abspath(args.rust)}
        for kind in kinds:
            if not os.access(binaries[kind], os.X_OK):
                raise SystemExit("no %s client at %s (see run.sh)" % (kind, binaries[kind]))
        targets = load_targets()
        runs = []
        for theme in themes:
            for scale in scales:
                todo = [s for s in scenes if (not s.themes or theme in s.themes)
                        and (not s.scales or scale in s.scales)]
                runs += [(kind, theme, scale, todo) for kind in kinds if todo]
        jobs = 1 if args.display else max(1, min(args.jobs, len(runs)))
        displays = queue.Queue()
        servers = []
        try:
            if args.display:
                displays.put(args.display)
            else:
                for i in range(jobs):
                    display, xvfb = start_xvfb(args.first_display + i)
                    servers.append(xvfb)
                    displays.put(display)

            def one(job):
                kind, theme, scale, todo = job
                display = displays.get()
                try:
                    run_dir = os.path.join(out, kind, "%s@%s" % (theme, fmt(scale)))
                    os.makedirs(run_dir, exist_ok=True)
                    run = Run(display, kind, binaries[kind], theme, scale, run_dir, targets, log)
                    try:
                        for scene in todo:
                            shots = run.shoot(scene)
                            with lock:
                                print("%s %s@%s %s: %s" % (kind, theme, fmt(scale), scene.name,
                                                           " ".join(shots) or "no picture"), flush=True)
                    finally:
                        run.close()
                except Exception as e:  # noqa: BLE001  report, go on with the other runs
                    log("%s %s@%s: %s" % (kind, theme, fmt(scale), e))
                finally:
                    displays.put(display)

            with concurrent.futures.ThreadPoolExecutor(jobs) as pool:
                list(pool.map(one, runs))
        finally:
            for xvfb in servers:
                xvfb.kill()

    wanted = {name for s in scenes for name in s.shots()}
    rows = compare.compare_tree(out, wanted)
    compare.write_summary(out, rows, problems)
    print("summary: %s" % os.path.join(out, "summary.md"))


if __name__ == "__main__":
    main()

#!/usr/bin/env python3
"""Pictures of one client on a running GNOME or KDE desktop (item 390).

    tests/visual/desktops/drive.py gnome|kde cpp|rust <binary> <out-dir> [--theme Flat] [--scenes a,b]

Run it as the same user as desktop.sh, after that has started. Every scene
starts the client afresh on a fresh home and database (the smoke rundown open
against oracle/smoke/fake_server.py), does its steps through xdotool on the
desktop's outer X display (on GNOME the nested compositor forwards them to
its Wayland clients) and grabs the whole screen, so the window manager's
title bar, the dock or panel and any system dialog are in the picture.

Menus are found by reading the screen (tesseract), so the same scene works
on both desktops and clients whatever the window position. Besides the
pictures, scenes.json records per scene what the desktop says about the
client: the Wayland app_id or X11 WM_CLASS, whether it runs on Wayland or
X11 (Xwayland), its title-bar decoration, the file dialog's owner process,
and what the clipboard offers after a copy.
"""

import argparse
import json
import os
import re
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

# name: steps. Steps: ("click", word[, region]) clicks the first place the
# screen reads `word` (region: "top" = the upper third), ("key", keys),
# ("wait", seconds), ("clip",) records the clipboard, ("shot",).
SCENES = {
    "window": [("shot",)],
    "menu-File": [("click", "File", "top"), ("wait", 1), ("shot",)],
    "dialog-About": [("click", "Help", "top"), ("wait", 1), ("click", "About"), ("wait", 2), ("shot",)],
    "dialog-Settings": [("key", "ctrl+comma"), ("wait", 3), ("shot",)],
    "file-Open": [("key", "ctrl+o"), ("wait", 5), ("shot",)],
    "file-SaveAs": [("key", "ctrl+shift+s"), ("wait", 5), ("shot",)],
    # A QMessageBox: its icon is the platform theme's (Yaru's on GNOME).
    "message-Information": [("click", "File", "top"), ("wait", 1), ("click", "As-Run"), ("wait", 2), ("shot",)],
    "clipboard": [("click", "Opener", "rows"), ("wait", 1), ("key", "ctrl+c"), ("wait", 1), ("clip",), ("shot",)],
}


def free_port(kind=socket.SOCK_STREAM):
    s = socket.socket(socket.AF_INET, kind)
    s.bind(("127.0.0.1", 0))
    port = s.getsockname()[1]
    s.close()
    return port


def desktop_env(desktop):
    runtime = os.environ.get("RUNTIME", "/tmp/caspar-desktop-%s-%d" % (desktop, os.getuid()))
    out = subprocess.run(["bash", "-c", "source '%s/env'; source '%s/env.bus'; env -0" % (runtime, runtime)],
                         capture_output=True, check=True).stdout
    env = dict(item.split("=", 1) for item in out.decode().split("\0") if "=" in item)
    if desktop == "gnome":
        env.pop("DISPLAY", None)
        # Mutter's Xwayland for X11 clients, with the cookie it writes, as
        # the Ubuntu session exports them (the Rust client's clipboard goes
        # through it, see linux-desktops.md).
        env["DISPLAY"] = ":0"
        auth = [f for f in os.listdir(runtime) if f.startswith(".mutter-Xwaylandauth")]
        if auth:
            env["XAUTHORITY"] = os.path.join(runtime, auth[0])
    return env


class Desktop:
    def __init__(self, desktop):
        self.name = desktop
        self.env = desktop_env(desktop)
        self.outer = dict(os.environ, DISPLAY=self.env["OUTER_DISPLAY"])

    def xdo(self, *args):
        return subprocess.run(["xdotool"] + [str(a) for a in args], capture_output=True, text=True, env=self.outer)

    def grab(self, out):
        subprocess.run(["import", "-window", "root", out], check=True, env=self.outer)


def ocr_words(png, crop=None, want=None):
    """[(word, cx, cy)] read from the picture (or the crop x, y, w, h of it),
    upscaled 3x for small text; light-on-dark text is read negated when the
    plain picture does not have `want`."""
    work = tempfile.mkdtemp(prefix="ocr-")
    ox, oy = (crop[0], crop[1]) if crop else (0, 0)
    try:
        big = os.path.join(work, "big.png")
        args = ["convert", png]
        if crop:
            args += ["-crop", "%dx%d+%d+%d" % tuple(crop), "+repage"]
        subprocess.run(args + ["-colorspace", "Gray", "-resize", "300%", big], check=True)
        words = []
        for negate in (False, True):
            src = big
            if negate:
                src = os.path.join(work, "neg.png")
                subprocess.run(["convert", big, "-negate", src], check=True)
            tsv = subprocess.run(["tesseract", src, "-", "--psm", "11", "tsv"], capture_output=True, text=True,
                                 env=dict(os.environ, OMP_THREAD_LIMIT="1")).stdout
            for line in tsv.splitlines()[1:]:
                cols = line.split("\t")
                if len(cols) < 12 or not cols[11].strip():
                    continue
                left, top, width, height = (int(c) for c in cols[6:10])
                words.append((cols[11].strip(), ox + (left + width / 2) / 3, oy + (top + height / 2) / 3))
            if want and any(want.lower() in w.lower() for w, _, _ in words):
                break
        return words
    finally:
        shutil.rmtree(work, ignore_errors=True)


# The desktop's own furniture (GNOME's top bar and Ubuntu dock, Plasma's
# panel) changes on its own (clock, running-app marks): left out of the
# changed-area boxes. x, y, right margin, bottom margin.
WORK_AREA = {"gnome": (66, 32, 0, 0), "kde": (0, 0, 0, 44)}


def changed_rect(before, after, desktop="gnome"):
    """Bounding box of what differs between two screen pictures, inside the
    desktop's work area."""
    x0, y0, right, bottom = WORK_AREA[desktop]
    size = subprocess.run(["identify", "-format", "%w %h", before], capture_output=True, text=True).stdout.split()
    crop = "%dx%d+%d+%d" % (int(size[0]) - x0 - right, int(size[1]) - y0 - bottom, x0, y0)
    out = subprocess.run(["compare", "-metric", "AE", "-fuzz", "2%", before + "[" + crop + "]",
                          after + "[" + crop + "]", "-compose", "src",
                          "-highlight-color", "white", "-lowlight-color", "black", "png:-"],
                         capture_output=True).stdout
    trim = subprocess.run(["convert", "png:-", "-trim", "-format", "%@", "info:"], input=out,
                          capture_output=True).stdout.decode()
    m = re.match(r"(\d+)x(\d+)\+(\d+)\+(\d+)", trim)
    if not m:
        return None
    w, h, x, y = (int(v) for v in m.groups())
    return [x + x0, y + y0, w, h]


class Run:
    def __init__(self, desk, kind, binary, out_dir, theme):
        self.desk, self.kind, self.binary, self.out_dir, self.theme = desk, kind, binary, out_dir, theme
        self.work = tempfile.mkdtemp(prefix="caspar-desktops-")
        self.home = os.path.join(self.work, "home")
        os.makedirs(self.home)
        self.db = os.path.join(self.work, "Database.s3db")
        self.amcp_port = free_port()
        self.server = subprocess.Popen([sys.executable, os.path.join(SMOKE, "fake_server.py"),
                                        str(self.amcp_port), os.path.join(self.work, "server.log")],
                                       stdout=subprocess.PIPE, text=True)
        self.server.stdout.readline()
        self.env = dict(desk.env, HOME=self.home, LANG="en_US.UTF-8", TZ="UTC")
        if os.environ.get("CLIENT_ENV"):
            for pair in os.environ["CLIENT_ENV"].split():
                k, v = pair.split("=", 1)
                self.env[k] = v
        # The desktop with no client window, for finding the window's box.
        self.empty = os.path.join(self.work, "empty.png")
        desk.grab(self.empty)
        self.screen = [int(v) for v in subprocess.run(["identify", "-format", "%w %h", self.empty],
                                                      capture_output=True, text=True).stdout.split()]
        self.first_start()

    def first_start(self):
        client = subprocess.Popen([self.binary, "--sqlitepath", self.db], env=self.env,
                                  stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        time.sleep(12)
        stop(client)
        time.sleep(2)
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

    def identity(self, wayland_log):
        """What the desktop knows the window by."""
        info = {}
        if os.path.exists(wayland_log):
            text = open(wayland_log, errors="replace").read()
            m = re.search(r"xdg_toplevel@\d+\.set_app_id\(\"([^\"]*)\"\)", text)
            info["wayland"] = True
            info["app_id"] = m.group(1) if m else None
            info["xdg_decoration"] = "zxdg_toplevel_decoration_v1" in text
            info["wayland_title"] = (re.findall(r"xdg_toplevel@\d+\.set_title\(\"([^\"]*)\"\)", text) or [None])[0]
        display = self.env.get("DISPLAY")
        ids = subprocess.run(["xdotool", "search", "--onlyvisible", "--name", "CasparCG"], capture_output=True,
                             text=True, env=dict(os.environ, DISPLAY=display)).stdout.split()
        if ids:
            prop = subprocess.run(["xprop", "-id", ids[-1], "WM_CLASS", "_NET_WM_ICON_NAME", "_MOTIF_WM_HINTS",
                                   "_GTK_FRAME_EXTENTS", "_KDE_NET_WM_DESKTOP_FILE", "_GTK_APPLICATION_ID"],
                                  capture_output=True, text=True, env=dict(os.environ, DISPLAY=display)).stdout
            info["x11"] = prop.strip().splitlines()
            if self.desk.name == "gnome":
                info["wayland"] = False
        return info

    def window_rect(self, now):
        """The window with its frame: from the window manager on X11, else
        what changed on the screen since it opened."""
        display = self.env.get("DISPLAY")
        if self.desk.name == "kde":
            env = dict(os.environ, DISPLAY=display)
            ids = subprocess.run(["xdotool", "search", "--onlyvisible", "--name", "CasparCG"], capture_output=True,
                                 text=True, env=env).stdout.split()
            if ids:
                info = subprocess.run(["xwininfo", "-id", ids[-1]], capture_output=True, text=True, env=env).stdout
                vals = dict(re.findall(r"(Absolute upper-left [XY]|Width|Height):\s+(-?\d+)", info))
                frame = subprocess.run(["xprop", "-id", ids[-1], "_NET_FRAME_EXTENTS"], capture_output=True,
                                       text=True, env=env).stdout
                left, right, top, bottom = ([int(v) for v in re.findall(r"\d+", frame.split("=")[-1])] + [0] * 4)[:4]
                x, y = int(vals["Absolute upper-left X"]), int(vals["Absolute upper-left Y"])
                return [x - left, y - top, int(vals["Width"]) + left + right, int(vals["Height"]) + top + bottom]
        return changed_rect(self.empty, now, self.desk.name)

    def click(self, word, region=None, shot=None):
        shot = shot or os.path.join(self.work, "now.png")
        self.desk.grab(shot)
        hits = []
        # Menu titles are in the upper part of the screen wherever the
        # window is; the rest is read on the whole screen.
        crop = [0, 0, self.screen[0], 450] if region == "top" else None
        for text, x, y in ocr_words(shot, crop, word):
            if text.strip(".:").lower() == word.lower() or (region == "rows" and word.lower() in text.lower()):
                hits.append((y, x))
        if not hits:
            raise RuntimeError("could not read %r on the screen" % word)
        # The topmost: the menu title, the menu entry, the rundown row (the
        # Inspector's Label field below it says the same).
        y, x = sorted(hits)[0]
        self.desk.xdo("mousemove", int(x), int(y), "click", "1")
        return x, y

    def scene(self, name, steps):
        for marker in ("starting.marker", "running.marker"):
            path = os.path.join(self.home, ".CasparCG", "Client", marker)
            if os.path.exists(path):
                os.remove(path)
        rows = {"HideWhatsNew": "true", "StartFullscreen": "false",
                "OscMonitorPort": str(free_port(socket.SOCK_DGRAM)),
                "OscControlPort": str(free_port(socket.SOCK_DGRAM)),
                "OscWebSocketPort": str(free_port()), "Theme": self.theme}
        shutil.copy(self.db + ".first", self.db)
        self.set_rows(rows)
        rundown = os.path.join(self.work, "smoke.xml")
        shutil.copy(os.path.join(FIXTURES, "smoke.xml"), rundown)
        wayland_log = os.path.join(self.out_dir, name + ".wayland.log")
        env = dict(self.env)
        if self.desk.name == "gnome":
            env["WAYLAND_DEBUG"] = "client"
        log = open(os.path.join(self.out_dir, name + ".log"), "w")
        werr = open(wayland_log, "w") if self.desk.name == "gnome" else log
        client = subprocess.Popen([self.binary, "--sqlitepath", self.db, "--rundown", rundown], env=env,
                                  stdout=log, stderr=werr)
        info = {"scene": name}
        try:
            time.sleep(float(os.environ.get("SETTLE", "12")))
            # Keyboard focus to the window without clicking anything in it.
            now = os.path.join(self.work, "now.png")
            self.desk.grab(now)
            self.rect = self.window_rect(now)
            info["window_rect"] = self.rect
            for step in steps:
                if step[0] == "click":
                    info.setdefault("clicked", []).append([step[1], self.click(step[1], *step[2:])])
                elif step[0] == "key":
                    self.desk.xdo("key", "--clearmodifiers", step[1])
                elif step[0] == "wait":
                    time.sleep(step[1])
                elif step[0] == "clip":
                    info["clipboard"] = self.clipboard()
                elif step[0] == "shot":
                    out = os.path.join(self.out_dir, name + ".png")
                    self.desk.grab(out)
                    info["dialog_rect"] = changed_rect(now, out, self.desk.name)
            info.update(self.identity(wayland_log))
        except Exception as error:  # noqa: BLE001 - recorded, the run goes on
            info["error"] = str(error)
            self.desk.grab(os.path.join(self.out_dir, name + ".error.png"))
        finally:
            self.desk.xdo("key", "Escape")
            stop(client)
            log.close()
            if werr is not log:
                werr.close()
            time.sleep(1)
        return info

    def clipboard(self):
        env = dict(self.env)
        out = {}
        if self.desk.name == "gnome":
            types = subprocess.run(["wl-paste", "--list-types"], capture_output=True, text=True, env=env, timeout=10)
            out["types"] = types.stdout.split()
            text = subprocess.run(["wl-paste", "--no-newline"], capture_output=True, text=True, env=env, timeout=10)
        else:
            types = subprocess.run(["xclip", "-o", "-selection", "clipboard", "-t", "TARGETS"], capture_output=True,
                                   text=True, env=env, timeout=10)
            out["types"] = types.stdout.split()
            text = subprocess.run(["xclip", "-o", "-selection", "clipboard"], capture_output=True, text=True,
                                  env=env, timeout=10)
        out["text_start"] = text.stdout[:200]
        out["text_length"] = len(text.stdout)
        return out

    def close(self):
        self.server.terminate()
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


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("desktop", choices=["gnome", "kde"])
    parser.add_argument("kind", choices=["cpp", "rust"])
    parser.add_argument("binary")
    parser.add_argument("out")
    parser.add_argument("--theme", default="Flat")
    parser.add_argument("--scenes", default=",".join(SCENES))
    args = parser.parse_args()
    os.makedirs(args.out, exist_ok=True)
    desk = Desktop(args.desktop)
    run = Run(desk, args.kind, os.path.abspath(args.binary), args.out, args.theme)
    run.rect = None
    results = []
    try:
        for name in args.scenes.split(","):
            print("%s %s %s" % (args.desktop, args.kind, name), flush=True)
            results.append(run.scene(name, SCENES[name]))
            if "error" in results[-1]:
                print("  " + results[-1]["error"], flush=True)
    finally:
        run.close()
    with open(os.path.join(args.out, "scenes.json"), "w") as f:
        json.dump(results, f, indent=1)


if __name__ == "__main__":
    main()

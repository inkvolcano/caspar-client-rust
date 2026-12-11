#!/usr/bin/env python3
"""Screenshot a CasparCG client in its empty, error and first-start states.

    capture.py CLIENT_BINARY OUT_DIR [SCENE ...]

CLIENT_BINARY is the C++ client (Shell/casparcg-client of a CMake build) or
the Rust one (target/*/caspar-client). DISPLAY must be an Xvfb screen of at
least 1600x1000 (see run.sh). Each scene is one start of the client in a
fresh home folder; the picture is the window (or the message box the start
shows) and OUT_DIR/<scene>.log is everything the client printed, so a
client that never opens a window still leaves its reason behind.

Scenes (item 392):

  first-start        no database at all: the client makes one; no servers
  first-start-whats-new  the same start 12 s later (What's New opens at 10 s)
  no-servers         a database with no Device rows
  disconnected       two servers, both on ports nobody listens on
  empty-library      one connected server with no clips and no templates
  safe-start-question  the last start never finished (starting.marker)
  safe-start         that question answered with Enter (Safe Start)
  did-not-close      the last session never closed (running.marker)
  corrupt-database   Database.s3db is not a database
  read-only-database Database.s3db (and its folder) cannot be written
  rundown-unreadable --rundown names a file that is not a rundown
"""
import os
import shutil
import signal
import socket
import sqlite3
import stat
import subprocess
import sys
import tempfile
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", "..", ".."))
SMOKE = os.path.join(ROOT, "oracle", "smoke")
WINDOW = "CasparCG Client v"
BOX = "^CasparCG Client$"
WIDTH, HEIGHT = 1460, 950

SCENES = ["first-start", "first-start-whats-new", "no-servers", "disconnected", "empty-library",
          "safe-start-question", "safe-start", "did-not-close", "corrupt-database",
          "read-only-database", "rundown-unreadable"]


def free_port():
    s = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    s.bind(("127.0.0.1", 0))
    port = s.getsockname()[1]
    s.close()
    return port


def find_window(name, timeout):
    deadline = time.time() + timeout
    while time.time() < deadline:
        r = subprocess.run(["xdotool", "search", "--onlyvisible", "--name", name],
                           capture_output=True, text=True)
        ids = r.stdout.split()
        if ids:
            return ids[-1]
        time.sleep(0.3)
    return None


def geometry(win):
    r = subprocess.run(["xdotool", "getwindowgeometry", "--shell", win], capture_output=True, text=True)
    vals = dict(line.split("=", 1) for line in r.stdout.split() if "=" in line)
    return int(vals.get("X", 0)), int(vals.get("Y", 0)), int(vals.get("WIDTH", 0)), int(vals.get("HEIGHT", 0))


def grab(win, out, size=None):
    x, y, w, h = geometry(win)
    if size:
        w, h = size
    subprocess.run(["import", "-window", "root", "-crop", "%dx%d+%d+%d" % (w, h, x, y), "+repage", out],
                   check=True)


def add_server(db, name, port):
    db.execute("INSERT INTO Device (Name, Address, Port, Username, Password, Description, Version, Shadow, "
               "Channels, ChannelFormats, PreviewChannel, LockedChannel, TemplatePath, MediaPath, ServerPath) "
               "VALUES(?, '127.0.0.1', ?, '', '', '', '', 'No', 1, '1080i5000', 0, 0, '', '', '')",
               (name, port))


def set_rows(db_path, rows, servers):
    db = sqlite3.connect(db_path)
    db.execute("DELETE FROM Device")
    for name, port in servers:
        add_server(db, name, port)
    for name, value in rows.items():
        if not db.execute("UPDATE Configuration SET Value=? WHERE Name=?", (value, name)).rowcount:
            db.execute("INSERT INTO Configuration (Name, Value) VALUES(?, ?)", (name, value))
    db.commit()
    db.close()


def write_marker(home, name):
    folder = os.path.join(home, ".CasparCG", "Client")
    os.makedirs(folder, exist_ok=True)
    # A process id no process has: the client that wrote it is gone.
    with open(os.path.join(folder, name), "w") as f:
        f.write("pid=999999\nwhen=2026-12-10T09:00:00\nbuild=322\n")


class Run:
    def __init__(self, binary, out_dir):
        self.binary = binary
        self.out_dir = out_dir
        self.work = tempfile.mkdtemp(prefix="caspar-states-")
        self.template = os.path.join(self.work, "template.s3db")
        self.server_port = free_port()
        self.empty_port = free_port()
        self.servers = [
            subprocess.Popen([sys.executable, os.path.join(SMOKE, "fake_server.py"), str(self.server_port),
                              os.path.join(self.work, "server.log")], stdout=subprocess.PIPE, text=True),
            subprocess.Popen([sys.executable, os.path.join(SMOKE, "fake_server.py"), str(self.empty_port),
                              os.path.join(self.work, "empty.log")], stdout=subprocess.PIPE, text=True,
                             env=dict(os.environ, FAKE_SERVER_EMPTY="1")),
        ]
        for server in self.servers:
            server.stdout.readline()

    def env(self, home):
        return dict(os.environ, HOME=home, QT_QPA_PLATFORM="xcb", LANG="C.UTF-8", LC_ALL="C.UTF-8",
                    TZ="UTC", QT_SCALE_FACTOR=os.environ.get("STATES_SCALE", "1"),
                    QT_AUTO_SCREEN_SCALE_FACTOR="0",
                    WINIT_X11_SCALE_FACTOR="1")

    def home(self, scene):
        home = os.path.join(self.work, scene)
        os.makedirs(home)
        return home

    def database(self, home):
        """A database made by this client's own first start, copied in."""
        if not os.path.exists(self.template):
            first = self.home("template-start")
            client = subprocess.Popen([self.binary], env=self.env(first),
                                      stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            if not find_window(WINDOW, 60):
                raise SystemExit("the first start opened no window")
            time.sleep(3)
            client.send_signal(signal.SIGTERM)
            client.wait(30)
            shutil.copy(os.path.join(first, ".CasparCG", "Client", "Database.s3db"), self.template)
        folder = os.path.join(home, ".CasparCG", "Client")
        os.makedirs(folder, exist_ok=True)
        path = os.path.join(folder, "Database.s3db")
        shutil.copy(self.template, path)
        return path

    def start(self, scene, home, args=()):
        log = open(os.path.join(self.out_dir, scene + ".log"), "w")
        return subprocess.Popen([self.binary, *args], env=self.env(home), stdout=log, stderr=subprocess.STDOUT)

    def stop(self, client):
        if client.poll() is None:
            client.send_signal(signal.SIGTERM)
            try:
                client.wait(15)
            except subprocess.TimeoutExpired:
                client.kill()
                client.wait()

    def window_shot(self, scene, client, settle=8.0, name=None):
        win = find_window(WINDOW, 60)
        if not win:
            with open(os.path.join(self.out_dir, scene + ".nowindow"), "w") as f:
                f.write("exit code %s\n" % client.poll())
            return None
        subprocess.run(["xdotool", "windowmove", win, "0", "0"], check=False)
        subprocess.run(["xdotool", "windowsize", win, str(WIDTH), str(HEIGHT)], check=False)
        time.sleep(settle)
        x, y, _, _ = geometry(win)
        subprocess.run(["xdotool", "mousemove", str(x + 740), str(y + 700)], check=False)
        time.sleep(0.5)
        out = os.path.join(self.out_dir, (name or scene) + ".png")
        subprocess.run(["import", "-window", "root", "-crop", "%dx%d+%d+%d" % (WIDTH, HEIGHT, x, y),
                        "+repage", out], check=True)
        return win

    def box_shot(self, scene, name):
        """The message box over (or before) the window: the whole screen,
        cropped to the box."""
        box = find_window(name, 30)
        if not box:
            with open(os.path.join(self.out_dir, scene + ".nobox"), "w") as f:
                f.write("no window named %r\n" % name)
            return None
        time.sleep(1.5)
        grab(box, os.path.join(self.out_dir, scene + ".png"))
        return box

    def scene(self, scene):
        home = self.home(scene)
        hide = {"HideWhatsNew": "true", "StartFullscreen": "false"}
        if scene in ("first-start", "first-start-whats-new"):
            client = self.start(scene, home)
            try:
                if scene == "first-start":
                    self.window_shot(scene, client)
                else:
                    self.window_shot(scene, client, settle=12.0)
                    if find_window("What's New", 5):
                        self.box_shot(scene + "-dialog", "What's New")
            finally:
                self.stop(client)
            return
        db = self.database(home)
        if scene == "no-servers":
            set_rows(db, hide, [])
        elif scene == "disconnected":
            set_rows(db, hide, [("Server A", free_port()), ("Server B", free_port())])
        elif scene == "empty-library":
            set_rows(db, hide, [("Server", self.empty_port)])
        else:
            set_rows(db, hide, [("Server", self.server_port)])
        args = []
        if scene in ("safe-start-question", "safe-start"):
            write_marker(home, "starting.marker")
        elif scene == "did-not-close":
            write_marker(home, "running.marker")
        elif scene == "corrupt-database":
            with open(db, "wb") as f:
                f.write(b"this is not a database\n" * 200)
        elif scene == "read-only-database":
            os.chmod(db, stat.S_IRUSR | stat.S_IRGRP | stat.S_IROTH)
            os.chmod(os.path.dirname(db), stat.S_IRUSR | stat.S_IXUSR)
        elif scene == "rundown-unreadable":
            bad = os.path.join(home, "broken.xml")
            with open(bad, "w") as f:
                f.write("<items><item><type>MOVIE</type><devicename>Server\n")
            args = ["--rundown", bad]
        client = self.start(scene, home, args)
        try:
            if scene == "safe-start-question":
                self.box_shot(scene, BOX)
            elif scene == "safe-start":
                box = self.box_shot(scene + "-box", BOX)
                if box:
                    subprocess.run(["xdotool", "windowfocus", box, "key", "--window", box, "Return"], check=False)
                self.window_shot(scene, client, settle=2.5)
            elif scene == "did-not-close":
                self.window_shot(scene, client, settle=2.5)
            elif scene == "rundown-unreadable":
                self.box_shot(scene + "-box", "Could not open rundown")
                self.window_shot(scene, client, settle=1.0)
            else:
                self.window_shot(scene, client)
        finally:
            self.stop(client)
            if scene == "read-only-database":
                os.chmod(os.path.dirname(db), stat.S_IRWXU)
        print(scene, flush=True)

    def close(self):
        for server in self.servers:
            server.kill()
        shutil.rmtree(self.work, ignore_errors=True)


def main():
    binary, out_dir = sys.argv[1], sys.argv[2]
    only = sys.argv[3:] or SCENES
    os.makedirs(out_dir, exist_ok=True)
    run = Run(binary, out_dir)
    try:
        for scene in only:
            run.scene(scene)
    finally:
        run.close()


if __name__ == "__main__":
    main()

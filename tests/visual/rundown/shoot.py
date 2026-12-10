#!/usr/bin/env python3
"""Screenshot the rundown panel of a CasparCG client, for the visual parity
check in docs/visual/rundown.md.

    shoot.py CLIENT_BINARY OUT_DIR

CLIENT_BINARY is the C++ client (Shell/casparcg-client of a CMake build) or
the Rust one (target/*/caspar-client). The caller provides DISPLAY (an Xvfb
screen of at least 1600x1000, see shoot.sh).

The set-up is oracle/smoke/capture.py's, shared by import: a first start
writes the database, then the settings go in (one server, "Server", on the
scripted fake_server.py; What's New hidden), and the client starts again with
fixture.xml open, its clock set by libfaketime to 20:00:00 on 2026-12-10 so
the timing bar's "Ends" and over/under read the same in both. The window is
WINDOW_WIDTH (default 1600) by 1000; shoot.sh widens the Rust window so its
rundown panel comes out as wide as the C++ one's.

Each scene in SCENES is a list of key presses (into the rundown, which opens
with its first row selected) and a name; after the keys and a pause the whole
window is written to OUT_DIR/<scene>.png. compare.py crops the rundown panel
out of both clients' shots.
"""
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
ROOT = os.path.abspath(os.path.join(HERE, "..", "..", ".."))
sys.path.insert(0, os.path.join(ROOT, "oracle", "smoke"))
import capture  # noqa: E402  (free_port, window_id)

WINDOW = os.environ.get("WINDOW_TITLE", "CasparCG Client v")
FAKETIME = "@2026-12-10 20:00:00"
LIBFAKETIME = "/usr/lib/x86_64-linux-gnu/faketime/libfaketime.so.1"

# Scene name, keys pressed before the shot (on top of the earlier scenes').
SCENES = [
    # Just opened: the open group at the top with its rows, first row current.
    ("opened", []),
    # The group's clip and the Opener played (active colour, the channel's
    # palette), the Card loaded; the current row moves with them.
    ("active", ["Down", "F2", "Down", "Down", "Down", "F2", "Down", "F3"]),
    # The middle of the rundown: the effect and mixer rows.
    ("middle", ["Down"] * 22),
    # The bottom: control rows, gateways, the offline server row, the closed
    # group, and the timing bar from the last row.
    ("bottom", ["Down"] * 40),
]


def scenes():
    """SCENES, or VISUAL_SCENES from the environment (`name:Key,Key;name:...`)
    to shoot other steps while looking into a difference."""
    text = os.environ.get("VISUAL_SCENES")
    if not text:
        return SCENES
    out = []
    for part in text.split(";"):
        name, _, keys = part.partition(":")
        out.append((name, [k for k in keys.split(",") if k]))
    return out


def setup(binary, work, env, amcp_port):
    db_path = os.path.join(work, "Database.s3db")
    first = subprocess.Popen([binary, "--sqlitepath", db_path], env=env,
                             stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    capture.window_id(WINDOW)
    time.sleep(3)
    first.send_signal(signal.SIGTERM)
    first.wait(30)
    marker = os.path.join(env["HOME"], ".CasparCG", "Client", "starting.marker")
    if os.path.exists(marker):
        os.remove(marker)
    db = sqlite3.connect(db_path)
    db.execute("DELETE FROM Device")
    db.execute("INSERT INTO Device (Name, Address, Port, Username, Password, Description, Version, Shadow, "
               "Channels, ChannelFormats, PreviewChannel, LockedChannel, TemplatePath, MediaPath, ServerPath) "
               "VALUES('Server', '127.0.0.1', ?, '', '', '', '', 'No', 1, '1080i5000', 0, 0, '', '', '')",
               (amcp_port,))
    for name, value in [("HideWhatsNew", "true"),
                        ("OscMonitorPort", str(capture.free_port(socket.SOCK_DGRAM))),
                        ("OscControlPort", str(capture.free_port(socket.SOCK_DGRAM))),
                        ("OscWebSocketPort", str(capture.free_port()))]:
        if not db.execute("UPDATE Configuration SET Value=? WHERE Name=?", (value, name)).rowcount:
            db.execute("INSERT INTO Configuration (Name, Value) VALUES(?, ?)", (name, value))
    db.commit()
    db.close()
    return db_path


def main():
    binary, out = os.path.abspath(sys.argv[1]), os.path.abspath(sys.argv[2])
    os.makedirs(out, exist_ok=True)
    work = tempfile.mkdtemp(prefix="caspar-visual-")
    home = os.path.join(work, "home")
    os.makedirs(home)
    rundown = os.path.join(work, "fixture.xml")
    shutil.copy(os.path.join(HERE, "fixture.xml"), rundown)

    amcp_port = capture.free_port()
    env = dict(os.environ, HOME=home, QT_QPA_PLATFORM="xcb", LANG="C.UTF-8", TZ="UTC")
    server = subprocess.Popen([sys.executable, os.path.join(ROOT, "oracle", "smoke", "fake_server.py"),
                               str(amcp_port), os.path.join(work, "server.log")],
                              stdout=subprocess.PIPE, text=True)
    server.stdout.readline()
    db_path = setup(binary, work, env, amcp_port)

    if os.path.exists(LIBFAKETIME) and not os.environ.get("NO_FAKETIME"):
        env = dict(env, LD_PRELOAD=LIBFAKETIME, FAKETIME=FAKETIME, FAKETIME_DONT_RESET="1")
    client = subprocess.Popen([binary, "--sqlitepath", db_path, "--rundown", rundown], env=env,
                              stdout=open(os.path.join(out, "client.log"), "w"), stderr=subprocess.STDOUT)
    try:
        win = capture.window_id(WINDOW)
        subprocess.run(["xdotool", "windowmove", win, "0", "0"], check=False)
        width = os.environ.get("WINDOW_WIDTH", "1600")
        subprocess.run(["xdotool", "windowsize", win, width, "1000"], check=False)
        time.sleep(8)  # connect, library refresh, rundown open
        for name, keys in scenes():
            for key in keys:
                subprocess.run(["xdotool", "windowfocus", "--sync", win], check=False)
                subprocess.run(["xdotool", "key", "--clearmodifiers", key], check=True)
                time.sleep(0.15)
            # Hover nowhere, so no row shows its hover colour or a tooltip.
            subprocess.run(["xdotool", "mousemove", "0", "999"], check=False)
            time.sleep(1.5)
            subprocess.run(["import", "-window", win, os.path.join(out, name + ".png")], check=True)
    finally:
        client.send_signal(signal.SIGTERM)
        try:
            client.wait(15)
        except subprocess.TimeoutExpired:
            client.kill()
        server.kill()
    shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    main()

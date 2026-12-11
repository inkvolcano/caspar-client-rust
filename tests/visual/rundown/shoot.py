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
THEME = os.environ.get("THEME", "Flat")
SCALE = float(os.environ.get("SCALE", "1"))
GREEN = (0, 255, 0)
PARK = os.environ.get("PARK", "0 %d" % int(999 * SCALE)).split()

# Scene name, steps taken before the shot (on top of the earlier scenes').
# A step is an xdotool key name, or one of the actions in step():
#   type:TEXT     types TEXT
#   drag:ROWS     presses the mouse on the selected row and moves it ROWS rows
#                 down, holding it there for the shot (drop-end puts it back)
#   frozen        a playing clip's server time stops (OSC file/time that
#                 does not move) long enough for the FROZEN badge
#   rundown-menu:Y  opens the menu bar's Rundown menu and clicks the entry
#                 Y px (unscaled) from the window's top: both clients put
#                 Allow Remote Triggering at 155 and Lock Rundown at 178
SCENES = [
    # Just opened: the open group at the top with its rows, first row current.
    ("opened", []),
    # Three rows selected with Shift+Down.
    ("multi-select", ["Shift+Down", "Shift+Down"]),
    # The open group collapsed with Left on its row, then opened again.
    ("group-collapsed", ["ctrl+Home", "Left"]),
    ("group-expanded", ["Right"]),
    # The group's clip and the Opener played (active colour, the channel's
    # palette), the Card loaded; the current row moves with them.
    ("active", ["Down", "F2"] + ["Down"] * 6 + ["F2", "Down", "F3"]),
    # The Opener's time stops moving on the server: FROZEN on its row.
    ("frozen", ["frozen"]),
    # The Auto-Loop still played: its countdown runs.
    ("auto-loop", ["ctrl+Home"] + ["Down"] * 4 + ["F2"]),
    # The long label's row disabled with Ctrl+D.
    ("disabled", ["Down", "ctrl+d"]),
    # Search open with matches.
    ("search", ["ctrl+f", "type:clip", "Return"]),
    # A row dragged two rows down, the drop indicator showing.
    ("drag", ["Escape", "ctrl+Home", "Down", "drag:3"]),
    # The middle of the rundown: the effect and mixer rows.
    ("middle", ["drop-end", "ctrl+Home"] + ["Down"] * 25),
    # The bottom: control rows, gateways, the offline server row, the closed
    # group, and the timing bar from the last row.
    ("bottom", ["Down"] * 40),
    # The closed group opened with Right.
    ("closed-group-opened", ["Right"]),
    # Rundown > Allow Remote Triggering and Lock Rundown: the tab's icon and
    # lock mark.
    ("remote-locked", ["ctrl+Home", "rundown-menu:155", "rundown-menu:178"]),
]
# Where each client's menu bar has "Rundown" (unscaled x): the menu bars are
# laid out differently (item 382's area).
RUNDOWN_MENU_X = {"cpp": 207, "rust": 197}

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
    monitor_port = capture.free_port(socket.SOCK_DGRAM)
    for name, value in [("HideWhatsNew", "true"), ("Theme", THEME),
                        ("OscMonitorPort", str(monitor_port)),
                        ("OscControlPort", str(capture.free_port(socket.SOCK_DGRAM))),
                        ("OscWebSocketPort", str(capture.free_port()))]:
        if not db.execute("UPDATE Configuration SET Value=? WHERE Name=?", (value, name)).rowcount:
            db.execute("INSERT INTO Configuration (Name, Value) VALUES(?, ?)", (name, value))
    db.commit()
    db.close()
    # One more start with the server in place, so the Library tables hold
    # its clips when the shots start: both clients then mark the row whose
    # clip the server does not have the moment the rundown opens.
    second = subprocess.Popen([binary, "--sqlitepath", db_path], env=env,
                              stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    capture.window_id(WINDOW)
    time.sleep(6)
    second.send_signal(signal.SIGTERM)
    second.wait(30)
    if os.path.exists(marker):
        os.remove(marker)
    return db_path, monitor_port


def selected_row(state):
    """The box of the selected row's pure green border in a fresh shot."""
    from PIL import Image
    path = os.path.join(state["out"], ".probe.png")
    subprocess.run(["import", "-window", state["win"], path], check=True)
    image = Image.open(path).convert("RGB")
    os.remove(path)
    mask = Image.eval(image, lambda v: 0)  # same size, black
    pixels, out = image.load(), mask.load()
    for y in range(image.size[1]):
        for x in range(image.size[0]):
            if pixels[x, y] == GREEN:
                out[x, y] = (255, 255, 255)
    return mask.convert("L").getbbox()


def focus(win):
    """Give the window the keyboard, unless it has it: setting the focus again
    sends the window a focus-out and focus-in, which is not what a user
    typing into it does."""
    now = subprocess.run(["xdotool", "getwindowfocus"], capture_output=True, text=True).stdout.strip()
    if now != win:
        subprocess.run(["xdotool", "windowfocus", "--sync", win], check=False)


def step(state, item):
    """One step of a scene: a key, or one of the actions SCENES names."""
    win = state["win"]
    kind, _, arg = item.partition(":")
    if kind == "type" and arg:
        focus(win)
        subprocess.run(["xdotool", "type", "--delay", "80", arg], check=True)
        time.sleep(0.3)
    elif kind == "drag" and arg:
        box = selected_row(state)
        if box is None:
            raise SystemExit("drag: no selected row")
        left, top, right, bottom = box
        x, y = left + int(160 * SCALE), (top + bottom) // 2
        geometry = subprocess.run(["xdotool", "getwindowgeometry", "--shell", win],
                                  capture_output=True, text=True).stdout
        origin = dict(line.split("=") for line in geometry.split())
        x, y = x + int(origin["X"]), y + int(origin["Y"])
        state["drag"] = (x, y)
        subprocess.run(["xdotool", "mousemove", str(x), str(y), "mousedown", "1"], check=True)
        rows = int(arg) * (bottom - top)
        for i in range(1, 21):
            subprocess.run(["xdotool", "mousemove", str(x), str(y + rows * i // 20)], check=True)
            time.sleep(0.05)
        time.sleep(0.5)
    elif kind == "drop-end":
        if state["drag"] is not None:
            x, y = state["drag"]
            # Back where it started, so the drop moves nothing.
            for i in range(10):
                subprocess.run(["xdotool", "mousemove", str(x), str(y + (i % 2))], check=True)
                time.sleep(0.05)
            subprocess.run(["xdotool", "key", "Escape"], check=False)
            subprocess.run(["xdotool", "mouseup", "1"], check=True)
            state["drag"] = None
            time.sleep(0.5)
    elif kind == "frozen":
        # The Opener (channel 1, layer 10) at 5 s of 10.72 s, and staying there.
        sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        # A server sends the layer's file name with every time: the Rust
        # client counts the time only while the layer names the row's file.
        packets = [capture.osc_packet("/channel/1/stage/layer/10/foreground/file/name", [("s", "AMB.mov")]),
                   capture.osc_packet("/channel/1/stage/layer/10/foreground/file/time",
                                      [("f", 5.0), ("f", 10.72)])]
        # 8 s: the C++ client looks once a second after its 3 s, and
        # did not always mark the row by the shot after 5 s.
        end = time.time() + 8
        while time.time() < end:
            for packet in packets:
                sock.sendto(packet, ("127.0.0.1", state["monitor"]))
            time.sleep(0.1)
        sock.close()
    elif kind == "click" and arg:
        # click:X/Y in the window, in unscaled pixels.
        x, y = (int(float(v) * SCALE) for v in arg.split("/"))
        geometry = subprocess.run(["xdotool", "getwindowgeometry", "--shell", win],
                                  capture_output=True, text=True).stdout
        origin = dict(line.split("=") for line in geometry.split())
        subprocess.run(["xdotool", "mousemove", str(x + int(origin["X"])), str(y + int(origin["Y"])),
                        "click", "1"], check=True)
        time.sleep(0.8)
    elif kind == "rundown-menu" and arg:
        step(state, "click:%d/12" % RUNDOWN_MENU_X[state["client"]])
        step(state, "click:250/" + arg)
    elif kind == "shot" and arg:
        subprocess.run(["import", "-window", "root", os.path.join(state["out"], arg + ".png")], check=True)
    else:
        focus(win)
        subprocess.run(["xdotool", "key", "--clearmodifiers", item], check=True)
        time.sleep(0.15)


def main():
    binary, out = os.path.abspath(sys.argv[1]), os.path.abspath(sys.argv[2])
    os.makedirs(out, exist_ok=True)
    work = tempfile.mkdtemp(prefix="caspar-visual-")
    home = os.path.join(work, "home")
    os.makedirs(home)
    rundown = os.path.join(work, "fixture.xml")
    shutil.copy(os.path.join(HERE, "fixture.xml"), rundown)

    amcp_port = capture.free_port()
    env = dict(os.environ, HOME=home, QT_QPA_PLATFORM="xcb", LANG="C.UTF-8", TZ="UTC",
               QT_SCALE_FACTOR=str(SCALE), QT_AUTO_SCREEN_SCALE_FACTOR="0",
               WINIT_X11_SCALE_FACTOR=str(SCALE))
    if os.path.basename(binary) != "casparcg-client":
        # The Rust client honours QT_SCALE_FACTOR too, as Qt does (on top of
        # the screen's scale): it takes the scale from the screen alone here.
        del env["QT_SCALE_FACTOR"]
    server = subprocess.Popen([sys.executable, os.path.join(ROOT, "oracle", "smoke", "fake_server.py"),
                               str(amcp_port), os.path.join(work, "server.log")],
                              stdout=subprocess.PIPE, text=True)
    server.stdout.readline()
    db_path, monitor_port = setup(binary, work, env, amcp_port)

    if os.path.exists(LIBFAKETIME) and not os.environ.get("NO_FAKETIME"):
        env = dict(env, LD_PRELOAD=LIBFAKETIME, FAKETIME=FAKETIME, FAKETIME_DONT_RESET="1")
    client = subprocess.Popen([binary, "--sqlitepath", db_path, "--rundown", rundown], env=env,
                              stdout=open(os.path.join(out, "client.log"), "w"), stderr=subprocess.STDOUT)
    try:
        win = capture.window_id(WINDOW)
        subprocess.run(["xdotool", "windowmove", win, "0", "0"], check=False)
        width = int(int(os.environ.get("WINDOW_WIDTH", "1600")) * SCALE)
        subprocess.run(["xdotool", "windowsize", win, str(width), str(int(1000 * SCALE))], check=False)
        time.sleep(8)  # connect, library refresh, rundown open
        state = {"win": win, "out": out, "monitor": monitor_port, "drag": None,
                 "client": "cpp" if os.path.basename(binary) == "casparcg-client" else "rust"}
        for name, steps in scenes():
            for item in steps:
                step(state, item)
            if state["drag"] is None:
                # Hover nowhere, so no row shows its hover colour or a tooltip.
                subprocess.run(["xdotool", "mousemove"] + PARK, check=False)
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

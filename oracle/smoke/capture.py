#!/usr/bin/env python3
"""Run a CasparCG client against the scripted server and play the smoke scenario.

    capture.py CLIENT_BINARY OUT_TRANSCRIPT [--keep DIR] [--name NAME]

NAME (default "smoke") picks fixtures/NAME.xml and fixtures/NAME.scenario;
oracle/playout_window/ uses "playout_window".

CLIENT_BINARY is the C++ client (Shell/casparcg-client of a CMake build) or
the Rust one (target/release/casparcg-client); both take --sqlitepath and
--rundown, and both write the same database. WINDOW_TITLE in the environment
overrides the window looked for ("CasparCG Client v").

The client is started under Xvfb (the caller provides DISPLAY, see
build.sh) with its own database and the smoke rundown. The script then plays
the steps of smoke.scenario: key presses go to the client's window through
xdotool, GPI levels come from a scripted GPI box on a pty, OSC messages go to
the client's OSC control port over UDP. After each step it waits for the
client to settle and writes down every AMCP line the server read during the
step. Polling commands (VERSION, INFO, CLS, TLS, DATA LIST, THUMBNAIL,
NDI LIST) are
left out: when they come depends on the library refresh timer, not the
rundown.

The transcript is what crates/caspar-e2e/tests/onair_smoke.rs compares the
Rust client with (fixtures/smoke.transcript).
"""
import os
import pty
import shutil
import signal
import socket
import sqlite3
import struct
import subprocess
import sys
import tempfile
import termios
import threading
import time
import tty

HERE = os.path.dirname(os.path.abspath(__file__))
FIXTURES = os.path.join(HERE, "..", "..", "crates", "caspar-e2e", "tests", "fixtures")
WINDOW = os.environ.get("WINDOW_TITLE", "CasparCG Client v")
POLLING = ("VERSION", "INFO", "CLS", "TLS", "DATA LIST", "THUMBNAIL", "NDI LIST", "MARK")


def free_port(kind=socket.SOCK_STREAM):
    s = socket.socket(socket.AF_INET, kind)
    s.bind(("127.0.0.1", 0))
    port = s.getsockname()[1]
    s.close()
    return port


class GpiBox:
    """The serial GPI box: answers the handshake and keep-alives, and sends
    the levels a step asks for. Ports are one character, '0' + port, as
    Gpi/gpio-client.cpp counts them (port 10 is ':')."""

    def __init__(self, inputs=8):
        self.inputs = inputs
        self.master, slave = pty.openpty()
        tty.setraw(self.master)
        self.name = os.ttyname(slave)
        # Keep the slave open so the pty survives until the client opens it.
        self.slave = slave
        self.lock = threading.Lock()
        threading.Thread(target=self.run, daemon=True).start()

    def send(self, two):
        with self.lock:
            os.write(self.master, two.encode("ascii") + b"\r\n")

    def run(self):
        have = b""
        while True:
            try:
                data = os.read(self.master, 4 - len(have))
            except OSError:
                time.sleep(0.01)
                continue
            have += data
            if len(have) < 4:
                continue
            two, have = have[:2].decode("ascii", "replace"), b""
            if two == "a?":
                self.send("a!")
            elif two == "i?":
                self.send("i" + chr(ord("0") + self.inputs))
            elif two == "o?":
                self.send("o4")


def osc_message(address, value):
    def pad(b):
        return b + b"\0" * (4 - len(b) % 4)
    return pad(address.encode()) + pad(b",i") + struct.pack(">i", value)


def read_scenario(name):
    """The steps, and the `set <name> <value>` lines as a dict."""
    steps, settings = [], {}
    with open(os.path.join(FIXTURES, name + ".scenario"), encoding="utf-8") as f:
        for raw in f:
            line = raw.split("#", 1)[0].strip()
            if line.startswith("set "):
                _, key, value = line.split(None, 2)
                settings[key] = value
            elif line:
                steps.append(line)
    return steps, settings


def server_lines(path):
    out = []
    with open(path, encoding="utf-8") as f:
        for raw in f:
            ms, line = raw.rstrip("\n").split("\t", 1)
            out.append((int(ms), line))
    return out


def is_polling(line):
    upper = line.upper()
    return any(upper == p or upper.startswith(p + " ") for p in POLLING)


def window_id(name_part, timeout=60):
    deadline = time.time() + timeout
    while time.time() < deadline:
        r = subprocess.run(["xdotool", "search", "--name", name_part],
                           capture_output=True, text=True)
        ids = r.stdout.split()
        if ids:
            return ids[-1]
        time.sleep(0.5)
    raise SystemExit("no client window named %r" % name_part)


def main():
    binary, out_path = sys.argv[1], sys.argv[2]
    options = dict(zip(sys.argv[3::2], sys.argv[4::2]))
    keep = options.get("--keep")
    name = options.get("--name", "smoke")
    steps, settings = read_scenario(name)
    work = keep or tempfile.mkdtemp(prefix="caspar-e2e-")
    os.makedirs(work, exist_ok=True)
    home = os.path.join(work, "home")
    os.makedirs(home, exist_ok=True)
    db_path = os.path.join(work, "Database.s3db")
    rundown = os.path.join(work, name + ".xml")
    shutil.copy(os.path.join(FIXTURES, name + ".xml"), rundown)
    server_log = os.path.join(work, "server.log")

    amcp_port = free_port()
    osc_port = free_port(socket.SOCK_DGRAM)
    env = dict(os.environ, HOME=home, QT_QPA_PLATFORM="xcb", LANG="C.UTF-8")

    server = subprocess.Popen([sys.executable, os.path.join(HERE, "fake_server.py"),
                               str(amcp_port), server_log], stdout=subprocess.PIPE, text=True)
    server.stdout.readline()
    box = GpiBox(int(settings.get("gpi-inputs", "8")))

    # First start writes the database; the settings go in while it is down.
    first = subprocess.Popen([binary, "--sqlitepath", db_path], env=env,
                             stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    window_id(WINDOW)
    time.sleep(3)
    first.send_signal(signal.SIGTERM)
    first.wait(30)
    # A start the guard saw no end of would ask for a safe start.
    marker = os.path.join(home, ".CasparCG", "Client", "starting.marker")
    if os.path.exists(marker):
        os.remove(marker)

    db = sqlite3.connect(db_path)
    db.execute("DELETE FROM Device")
    db.execute("INSERT INTO Device (Name, Address, Port, Username, Password, Description, Version, Shadow, "
               "Channels, ChannelFormats, PreviewChannel, LockedChannel, TemplatePath, MediaPath, ServerPath) "
               "VALUES('Server', '127.0.0.1', ?, '', '', '', '', 'No', 1, '1080i5000', 0, 0, '', '', '')",
               (amcp_port,))
    for name, value in [("GpiSerialPort", box.name), ("GpiBaudRate", "115200"),
                        ("OscControlPort", str(osc_port)), ("OscMonitorPort", str(free_port(socket.SOCK_DGRAM))),
                        ("OscWebSocketPort", str(free_port())), ("EnableOscInputControl", "true"),
                        ("HideWhatsNew", "true")]:
        if not db.execute("UPDATE Configuration SET Value=? WHERE Name=?", (value, name)).rowcount:
            db.execute("INSERT INTO Configuration (Name, Value) VALUES(?, ?)", (name, value))
    db.commit()
    db.close()

    client = subprocess.Popen([binary, "--sqlitepath", db_path, "--rundown", rundown], env=env,
                              stdout=open(os.path.join(work, "client.log"), "w"), stderr=subprocess.STDOUT)
    try:
        win = window_id(WINDOW)
        subprocess.run(["xdotool", "windowsize", win, "1600", "1000"], check=False)
        time.sleep(8)  # connect, library refresh, rundown open, GPI handshake
        settle = int(settings.get("settle", "800")) / 1000
        osc = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        # Our own connection to the server: MARK puts the start of a timed
        # step on the server's clock.
        marker = socket.create_connection(("127.0.0.1", amcp_port))
        marking, mark_ms = False, None

        seen = len(server_lines(server_log))
        transcript = []
        for step in steps:
            verb, _, arg = step.partition(" ")
            if verb == "mark":
                marking, mark_ms = True, None
                transcript.append("== mark")
                continue
            if verb == "unmark":
                marking, mark_ms = False, None
                transcript.append("== unmark")
                continue
            if verb in ("key", "select"):
                subprocess.run(["xdotool", "windowfocus", "--sync", win], check=False)
            if marking and mark_ms is None:
                marker.sendall(b"MARK\r\n")
                marker.recv(64)
                mark_ms = [ms for ms, line in server_lines(server_log) if line == "MARK"][-1]
            if verb == "key":
                subprocess.run(["xdotool", "key", "--clearmodifiers", arg], check=True)
            elif verb == "select":
                subprocess.run(["xdotool", "key", "--clearmodifiers", "Home"], check=True)
                if int(arg):
                    subprocess.run(["xdotool", "key", "--clearmodifiers", "--delay", "40",
                                    "--repeat", arg, "Down"], check=True)
            elif verb == "gpi":
                box.send(arg)
            elif verb == "pulse":
                port = chr(ord("0") + int(arg))
                box.send(port + "1")
                time.sleep(0.05)
                box.send(port + "0")
            elif verb == "osc":
                address, value = arg.split()
                osc.sendto(osc_message(address, int(value)), ("127.0.0.1", osc_port))
            elif verb == "wait":
                time.sleep(int(arg) / 1000)
            else:
                raise SystemExit("unknown step %r" % step)
            time.sleep(settle)
            lines = server_lines(server_log)
            fresh = [(ms, line) for ms, line in lines[seen:] if not is_polling(line)]
            seen = len(lines)
            transcript.append("== " + step)
            if marking:
                transcript.extend("%s\t+%d" % (line, round((ms - mark_ms) / 100) * 100) for ms, line in fresh)
            else:
                transcript.extend(line for _, line in fresh)
    finally:
        client.send_signal(signal.SIGTERM)
        try:
            client.wait(15)
        except subprocess.TimeoutExpired:
            client.kill()
        server.kill()

    with open(out_path, "w", encoding="utf-8") as f:
        f.write("\n".join(transcript) + "\n")
    if not keep:
        shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    main()

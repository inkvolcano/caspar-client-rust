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

Verbs: key K, keyheld MOD K (MOD held down around K), select N (Home then N x Down), gpi P / pulse P (GPI input),
osc ADDRESS INT (OSC control), movie CH LAYER FILE TIME TOTAL IN LENGTH FPS
(one frame of the server's OSC for a layer, to the monitor port), wait MS,
mark / unmark (lines between get +ms since the first one), discard (drop
everything recorded so far: the steps before it are set-up).

Settings (`set NAME VALUE` lines in the scenario): settle (ms after each
step), gpi-inputs, formats (the server's channels, as INFO lists them:
1080i5000,720p5994), preview-channel, shadow on (a second fake server as a
shadow, its lines as `shadow:`; shadow-address and shadow-formats give it an
address and channels of its own), delay-type (Milliseconds or Frames), sinks on (OSC Output, HTTP and Shell
Command land in the driver: `osc:`, `http:`, `shell:`; GPI outputs come out
as `gpo:`), allow-shell on (AllowShellCommands), round (ms for mark times),
surfaces on (after each step, what the window shows that a failed reply can
change, read over AT-SPI by oracle/server_errors/surfaces.py, as `ui+`/`ui-`
lines against the step before, and the client's new log lines about replies
and failures as `log:`; see oracle/server_errors/README.md).

Fault verbs (oracle/server_errors): fault TARGET KIND (how the fake server
answers from now on, see fake_server.py), restart (quit the client and start
it again on the same database and rundown, so the server's faults meet a
fresh connection and the first listing).
"""
import os
import pty
import re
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
POLLING = ("VERSION", "INFO", "CLS", "TLS", "DATA LIST", "THUMBNAIL", "NDI LIST", "MARK", "FAKE")
SURFACES = os.path.join(HERE, "..", "server_errors", "surfaces.py")
SURFACES_PYTHON = os.environ.get("SURFACES_PYTHON", "/usr/bin/python3.12")
LOG_PREFIX = re.compile(r"^\[[^]]*\] \[[^]]*\] ")
# The log lines a failed reply can cause: every warning and error, and the
# replies that were not a 2xx.
LOG_KEEP = re.compile(r"^\[[WCF]\] |^\[D\] Received message from .*: (?![2]\d\d )")


class Surfaces:
    """The window's failure surfaces and log, step by step (`surfaces on`)."""

    def __init__(self, home):
        self.logs = os.path.join(home, ".CasparCG", "Client", "Logs")
        self.shown = set()
        self.log_seen = {}

    def dump(self, pid):
        r = subprocess.run([SURFACES_PYTHON, SURFACES, str(pid)], capture_output=True, text=True, timeout=120)
        return set(line for line in r.stdout.splitlines() if line)

    def log_lines(self):
        out = []
        if not os.path.isdir(self.logs):
            return out
        for name in sorted(os.listdir(self.logs)):
            path = os.path.join(self.logs, name)
            with open(path, encoding="utf-8", errors="replace") as f:
                lines = f.read().splitlines()
            seen = self.log_seen.get(name, 0)
            self.log_seen[name] = len(lines)
            for line in lines[seen:]:
                line = LOG_PREFIX.sub("", line)
                if LOG_KEEP.search(line):
                    out.append("log: " + re.sub(r"127\.0\.0\.1:\d+", "127.0.0.1:PORT", line))
        return out

    def baseline(self, pid):
        self.shown = self.dump(pid)
        self.log_lines()

    def step(self, pid):
        now = self.dump(pid)
        out = ["ui- " + line for line in sorted(self.shown - now)]
        out += ["ui+ " + line for line in sorted(now - self.shown)]
        self.shown = now
        return out + self.log_lines()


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
        # What the client wrote besides the handshake: GPO pulses.
        self.written = []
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
            elif two not in ("a?", "i?", "o?"):
                with self.lock:
                    self.written.append(two)

    def take(self):
        with self.lock:
            out, self.written = self.written, []
        return out


class Sinks:
    """What reaches the outside besides AMCP: OSC Output messages on a UDP
    port, HTTP GET/POST on a TCP port, Shell Command lines in a file."""

    def __init__(self, work):
        self.lock = threading.Lock()
        self.lines = []
        self.shell_log = os.path.join(work, "shell.log")
        self.shell_seen = 0
        self.osc = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        self.osc.bind(("127.0.0.1", 0))
        self.osc_port = self.osc.getsockname()[1]
        threading.Thread(target=self.run_osc, daemon=True).start()
        import http.server
        sinks = self

        class Handler(http.server.BaseHTTPRequestHandler):
            def answer(self):
                length = int(self.headers.get("Content-Length") or 0)
                body = self.rfile.read(length).decode("utf-8", "replace") if length else ""
                kind = self.headers.get("Content-Type", "")
                sinks.add("http: %s %s %s %s" % (self.command, self.path, kind, body))
                self.send_response(200)
                self.send_header("Content-Length", "2")
                self.end_headers()
                self.wfile.write(b"ok")

            do_GET = answer
            do_POST = answer

            def log_message(self, *args):
                pass

        self.http = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.http_port = self.http.server_address[1]
        threading.Thread(target=self.http.serve_forever, daemon=True).start()

    def add(self, line):
        with self.lock:
            self.lines.append(line)

    def run_osc(self):
        while True:
            data, _ = self.osc.recvfrom(65536)
            self.add("osc: " + decode_osc(data))

    def take(self):
        if os.path.exists(self.shell_log):
            with open(self.shell_log, encoding="utf-8", errors="replace") as f:
                shell = f.read().splitlines()
            for line in shell[self.shell_seen:]:
                self.add("shell: " + line)
            self.shell_seen = len(shell)
        with self.lock:
            out, self.lines = self.lines, []
        return out


def decode_osc(data):
    """One OSC packet as text: `path ,tags args`, a bundle as its messages."""
    def string(at):
        end = data.index(b"\0", at)
        return data[at:end].decode("utf-8", "replace"), (end // 4 + 1) * 4

    if data.startswith(b"#bundle\0"):
        at, parts = 16, []
        while at < len(data):
            size = struct.unpack(">i", data[at:at + 4])[0]
            parts.append(decode_osc(data[at + 4:at + 4 + size]))
            at += 4 + size
        return "#bundle " + " | ".join(parts)
    path, at = string(0)
    tags, at = string(at)
    args = []
    for tag in tags[1:]:
        if tag == "i":
            args.append(str(struct.unpack(">i", data[at:at + 4])[0]))
            at += 4
        elif tag == "f":
            args.append(repr(struct.unpack(">f", data[at:at + 4])[0]))
            at += 4
        elif tag == "d":
            args.append(repr(struct.unpack(">d", data[at:at + 8])[0]))
            at += 8
        elif tag == "h":
            args.append(str(struct.unpack(">q", data[at:at + 8])[0]))
            at += 8
        elif tag == "s":
            value, at = string(at)
            args.append('"%s"' % value)
        else:
            args.append(tag)
    return " ".join([path, tags] + args)


def osc_packet(address, values):
    """One OSC message with int, float (f), double (d) or string values."""
    def pad(b):
        return b + b"\0" * (4 - len(b) % 4)
    tags, args = ",", b""
    for kind, value in values:
        tags += kind
        if kind == "i":
            args += struct.pack(">i", value)
        elif kind == "f":
            args += struct.pack(">f", value)
        elif kind == "d":
            args += struct.pack(">d", value)
        else:
            args += pad(value.encode())
    return pad(address.encode()) + pad(tags.encode()) + args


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
    # `set rundown NAME` opens fixtures/NAME.xml instead of the scenario's own.
    rundown = os.path.join(work, settings.get("rundown", name) + ".xml")
    shutil.copy(os.path.join(FIXTURES, settings.get("rundown", name) + ".xml"), rundown)
    server_log = os.path.join(work, "server.log")

    amcp_port = free_port()
    osc_port = free_port(socket.SOCK_DGRAM)
    env = dict(os.environ, HOME=home, QT_QPA_PLATFORM="xcb", LANG="C.UTF-8")
    surfaces = Surfaces(home) if settings.get("surfaces") == "on" else None
    if surfaces:
        env["QT_LINUX_ACCESSIBILITY_ALWAYS_ON"] = "1"

    formats = settings.get("formats", "1080i5000")
    server = subprocess.Popen([sys.executable, os.path.join(HERE, "fake_server.py"),
                               str(amcp_port), server_log, formats], stdout=subprocess.PIPE, text=True)
    server.stdout.readline()
    # A shadow server: every command written to a server is written to it too.
    shadow = None
    shadow_log = os.path.join(work, "shadow.log")
    shadow_address = settings.get("shadow-address", "127.0.0.1")
    shadow_formats = settings.get("shadow-formats", formats)
    if settings.get("shadow") == "on":
        shadow_port = free_port()
        shadow = subprocess.Popen([sys.executable, os.path.join(HERE, "fake_server.py"),
                                   str(shadow_port), shadow_log, shadow_formats, shadow_address],
                                  stdout=subprocess.PIPE, text=True)
        shadow.stdout.readline()
    sinks = Sinks(work) if settings.get("sinks") == "on" else None
    monitor_port = free_port(socket.SOCK_DGRAM)
    # Placeholders in the rundown: the work folder and the sinks' ports.
    with open(rundown, encoding="utf-8") as f:
        text = f.read()
    text = text.replace("@WORK@", work)
    if sinks:
        text = text.replace("@HTTP@", str(sinks.http_port))
    with open(rundown, "w", encoding="utf-8") as f:
        f.write(text)
    box = GpiBox(int(settings.get("gpi-inputs", "8")))

    # First start writes the database; the settings go in while it is down.
    first = subprocess.Popen([binary, "--sqlitepath", db_path], env=env,
                             stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    window_id(WINDOW)
    time.sleep(3)
    first.send_signal(signal.SIGTERM)
    first.wait(30)
    # A start the guard saw no end of would ask for a safe start.
    marker_file = os.path.join(home, ".CasparCG", "Client", "starting.marker")
    if os.path.exists(marker_file):
        os.remove(marker_file)

    db = sqlite3.connect(db_path)
    db.execute("DELETE FROM Device")
    db.execute("INSERT INTO Device (Name, Address, Port, Username, Password, Description, Version, Shadow, "
               "Channels, ChannelFormats, PreviewChannel, LockedChannel, TemplatePath, MediaPath, ServerPath) "
               "VALUES('Server', '127.0.0.1', ?, '', '', '', '', 'No', ?, ?, ?, 0, '', '', '')",
               (amcp_port, len(formats.split(",")), formats, int(settings.get("preview-channel", "0"))))
    if shadow:
        db.execute("INSERT INTO Device (Name, Address, Port, Username, Password, Description, Version, Shadow, "
                   "Channels, ChannelFormats, PreviewChannel, LockedChannel, TemplatePath, MediaPath, ServerPath) "
                   "VALUES('Backup', ?, ?, '', '', '', '', 'Yes', ?, ?, 0, 0, '', '', '')",
                   (shadow_address, shadow_port, len(shadow_formats.split(",")), shadow_formats))
    if sinks:
        db.execute("DELETE FROM OscOutput")
        db.execute("INSERT INTO OscOutput (Name, Address, Port, Description) VALUES('Sink', '127.0.0.1', ?, '')",
                   (sinks.osc_port,))
    for name, value in [("GpiSerialPort", box.name), ("GpiBaudRate", "115200"),
                        ("OscControlPort", str(osc_port)), ("OscMonitorPort", str(monitor_port)),
                        ("OscWebSocketPort", str(free_port())), ("EnableOscInputControl", "true"),
                        ("HideWhatsNew", "true")] + \
            ([("AllowShellCommands", "true")] if settings.get("allow-shell") == "on" else []) + \
            ([("DelayType", settings["delay-type"])] if "delay-type" in settings else []):
        if not db.execute("UPDATE Configuration SET Value=? WHERE Name=?", (value, name)).rowcount:
            db.execute("INSERT INTO Configuration (Name, Value) VALUES(?, ?)", (name, value))
    db.commit()
    db.close()

    def start():
        process = subprocess.Popen([binary, "--sqlitepath", db_path, "--rundown", rundown], env=env,
                                   stdout=open(os.path.join(work, "client.log"), "a"), stderr=subprocess.STDOUT)
        window = window_id(WINDOW)
        subprocess.run(["xdotool", "windowsize", window, "1600", "1000"], check=False)
        time.sleep(8)  # connect, library refresh, rundown open, GPI handshake
        return process, window

    def stop(process):
        process.send_signal(signal.SIGTERM)
        try:
            process.wait(15)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait(15)
        # Gone, so the next start does not find this window.
        deadline = time.time() + 15
        while time.time() < deadline and subprocess.run(
                ["xdotool", "search", "--name", WINDOW], capture_output=True, text=True).stdout.split():
            time.sleep(0.2)
        if os.path.exists(marker_file):
            os.remove(marker_file)
        # Nor offer to recover what auto-save kept from a run ended this way
        # (the C++ client asks in a modal box before it connects).
        shutil.rmtree(os.path.join(home, ".CasparCG", "Client", "AutoSave"), ignore_errors=True)

    client = None
    try:
        client, win = start()
        if surfaces:
            surfaces.baseline(client.pid)
        settle = int(settings.get("settle", "800")) / 1000
        osc = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        # Our own connection to the server: MARK puts the start of a timed
        # step on the server's clock.
        marker = socket.create_connection(("127.0.0.1", amcp_port))
        marking, mark_ms = False, None

        seen = len(server_lines(server_log))
        shadow_seen = len(server_lines(shadow_log)) if shadow and os.path.exists(shadow_log) else 0
        box.take()
        if sinks:
            sinks.take()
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
            if verb in ("key", "keyheld", "select"):
                subprocess.run(["xdotool", "windowfocus", "--sync", win], check=False)
            if marking and mark_ms is None:
                marker.sendall(b"MARK\r\n")
                marker.recv(64)
                mark_ms = [ms for ms, line in server_lines(server_log) if line == "MARK"][-1]
            if verb == "key":
                subprocess.run(["xdotool", "key", "--clearmodifiers", arg], check=True)
            elif verb == "keyheld":
                # keyheld MOD KEY: MOD stays down until the client has had KEY.
                # `key shift+F2` lets go of Shift at once, and the C++ client
                # asks the X server for the modifiers when it handles F2
                # (queryKeyboardModifiers), so it sees none.
                modifier, key = arg.split()
                subprocess.run(["xdotool", "keydown", "--clearmodifiers", modifier], check=True)
                time.sleep(0.15)
                subprocess.run(["xdotool", "key", key], check=True)
                time.sleep(0.4)
                subprocess.run(["xdotool", "keyup", modifier], check=True)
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
            elif verb == "movie":
                # The server's OSC for a playing layer, as one frame of it:
                # movie <channel> <layer> <file> <time> <total> <in> <length> <fps>
                ch, layer, file_name, t, total, clip_in, length, fps = arg.split()
                base = "/channel/%s/stage/layer/%s/foreground/file" % (ch, layer)
                for packet in (osc_packet("/channel/%s/framerate" % ch, [("f", float(fps)), ("f", 1.0)]),
                               osc_packet(base + "/clip", [("f", float(clip_in)), ("f", float(length))]),
                               osc_packet(base + "/name", [("s", file_name)]),
                               osc_packet(base + "/time", [("f", float(t)), ("f", float(total))])):
                    osc.sendto(packet, ("127.0.0.1", monitor_port))
            elif verb == "wait":
                time.sleep(int(arg) / 1000)
            elif verb == "fault":
                marker.sendall(("FAKE %s\r\n" % arg).encode())
                marker.recv(64)
            elif verb == "restart":
                stop(client)
                client, win = start()
            elif verb == "discard":
                pass  # what came before is set-up: dropped below
            else:
                raise SystemExit("unknown step %r" % step)
            time.sleep(settle)
            lines = server_lines(server_log)
            fresh = [(ms, line) for ms, line in lines[seen:] if not is_polling(line)]
            seen = len(lines)
            transcript.append("== " + step)
            if marking:
                rounding = int(settings.get("round", "100"))
                transcript.extend("%s\t+%d" % (line, round((ms - mark_ms) / rounding) * rounding)
                                  for ms, line in fresh)
            else:
                transcript.extend(line for _, line in fresh)
            if shadow:
                shadow_lines = server_lines(shadow_log) if os.path.exists(shadow_log) else []
                transcript.extend("shadow: " + line for _, line in shadow_lines[shadow_seen:]
                                  if not is_polling(line))
                shadow_seen = len(shadow_lines)
            transcript.extend("gpo: " + two for two in box.take())
            if sinks:
                transcript.extend(sinks.take())
            if surfaces:
                transcript.extend(surfaces.step(client.pid))
            if verb == "discard":
                transcript = ["== discard"]
    finally:
        if client:
            stop(client)
        server.kill()
        if shadow:
            shadow.kill()

    with open(out_path, "w", encoding="utf-8") as f:
        f.write("\n".join(transcript) + "\n")
    if not keep:
        shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    main()

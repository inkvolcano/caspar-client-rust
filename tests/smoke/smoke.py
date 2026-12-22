#!/usr/bin/env python3
"""Smoke test of an installed or unpacked CasparCG Client package (work item 118).

Runs the real packaged executable twice against a fake CasparCG Server, in a
fresh home folder, and checks what a venue would notice first:

1. First start, as after installing: the client creates its database
   (on Windows listing the server on this machine, as the C++ client's
   does), opens the rundown given on the command line and is closed the
   normal way. It must exit with 0, log no errors, report the rundown's
   items, leave no startup markers behind, and put the database and the logs
   where the C++ client keeps them (~/.CasparCG/Client) and nothing anywhere
   else in the home folder.
2. Second start on that database, with Localhost (127.0.0.1:5250, the fake
   server) listed: it must connect, store the version the server reported,
   open the rundown again, close cleanly, and not say the last session did
   not close normally.

The client closes itself when the file named by CASPAR_SMOKE_QUIT_FILE
appears (caspar-ui src/smoke.rs). Only the standard library is used, so the
script runs on any runner's Python 3.

    python3 tests/smoke/smoke.py /usr/bin/casparcg-client
    python3 tests/smoke/smoke.py "/Applications/CasparCG Client.app/Contents/MacOS/casparcg-client"
    py -3 tests\\smoke\\smoke.py C:\\smoke\\casparcg-client-v2.3.1-322\\casparcg-client.exe

Linux needs a display: run it under xvfb-run. Exit status 0 is a pass; every
failure is printed, as a GitHub error annotation on Actions.
"""

import argparse
import fnmatch
import os
import re
import shutil
import socket
import sqlite3
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
RUNDOWN = HERE / "smoke rundown.xml"
PORT = 5250  # The Localhost server a new database lists (caspar-db).
SERVER_VERSION = "2.4.0 Smoke"
QUIT_VAR = "CASPAR_SMOKE_QUIT_FILE"
REPORT = "Smoke test: closing"

# Where the client may write in the home folder. The C++ client keeps its
# database, logs, markers and settings in ~/.CasparCG/Client on every OS.
# The rest is what the OS or its graphics and font stacks write for any
# program started with this HOME.
ALLOWED_OUTSIDE = [
    ".cache/*",  # Mesa shader cache, fontconfig
    ".local/share/recently-used.xbel",
    "Library/Caches/*",
    "Library/Saved Application State/*",
    "Library/WebKit/*",
    "Library/HTTPStorages/*",
    "Library/Preferences/com.apple.*",
]

# Errors the C++ client logs as well, on purpose kept by the port. Each is a
# regular expression over the log line.
KNOWN_ERRORS = [
    # None today. (The C++ client's Open Recent UNIQUE error on every reopen
    # is fixed in the port: C++ known issue 40.)
]

ON_ACTIONS = os.environ.get("GITHUB_ACTIONS") == "true"
failures = []


def fail(message):
    failures.append(message)
    print(f"::error::{message}" if ON_ACTIONS else f"FAIL: {message}", flush=True)


def note(message):
    print(message, flush=True)


class FakeServer:
    """Just enough of CasparCG Server's AMCP for a client to connect, list
    its channels and refresh its library."""

    REPLIES = {
        "VERSION SERVER": f"201 VERSION OK\r\n{SERVER_VERSION}\r\n",
        "VERSION": f"201 VERSION OK\r\n{SERVER_VERSION}\r\n",
        "INFO": "200 INFO OK\r\n1 1080i5000 PLAYING\r\n2 720p5000 PLAYING\r\n\r\n",
        "CLS": '200 CLS OK\r\n"AMB" MOVIE 6445960 20170413102808 268 1/25\r\n\r\n',
        "TLS": '200 TLS OK\r\n"LOWER-THIRD" 1024 20170413102808 HTML\r\n\r\n',
        "DATA LIST": "200 DATA LIST OK\r\n\r\n",
        "THUMBNAIL LIST": "200 THUMBNAIL LIST OK\r\n\r\n",
    }

    def __init__(self):
        self.sock = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
        self.sock.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        self.sock.bind(("127.0.0.1", PORT))
        self.sock.listen(8)
        self.lock = threading.Lock()
        self.lines = []
        self.connections = 0
        threading.Thread(target=self._accept, daemon=True).start()

    def _accept(self):
        while True:
            try:
                conn, _ = self.sock.accept()
            except OSError:
                return
            with self.lock:
                self.connections += 1
            threading.Thread(target=self._serve, args=(conn,), daemon=True).start()

    def _serve(self, conn):
        buffer = b""
        with conn:
            while True:
                try:
                    data = conn.recv(4096)
                except OSError:
                    return
                if not data:
                    return
                buffer += data
                while b"\r\n" in buffer:
                    raw, buffer = buffer.split(b"\r\n", 1)
                    line = raw.decode("utf-8", "replace")
                    with self.lock:
                        self.lines.append(line)
                    command = line.strip()
                    reply = self.REPLIES.get(command.upper())
                    if reply is None:
                        word = command.split(" ")[0].upper() if command else "COMMAND"
                        reply = f"202 {word} OK\r\n"
                    try:
                        conn.sendall(reply.encode("utf-8"))
                    except OSError:
                        return

    def mark(self):
        with self.lock:
            return len(self.lines), self.connections

    def seen_since(self, mark, command):
        with self.lock:
            return any(l.strip().upper() == command for l in self.lines[mark[0]:])

    def connections_since(self, mark):
        with self.lock:
            return self.connections - mark[1]

    def close(self):
        self.sock.close()


def wait_for(what, condition, timeout, process):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if condition():
            return True
        if process.poll() is not None:
            fail(f"the client exited with {process.returncode} while waiting for {what}")
            return False
        time.sleep(0.1)
    fail(f"timed out after {timeout} s waiting for {what}")
    return False


def client_dir(home):
    return home / ".CasparCG" / "Client"


def show_early_exit(label, home, before, out_path):
    """What a client that stopped early logged and printed, so a crash at
    start (e.g. 0xC000001D, an illegal instruction under emulation) says
    how far it got."""
    after, _ = read_logs(home)
    note(f"[{label}] log before it stopped:\n{after[len(before):].rstrip() or '(nothing)'}")
    try:
        printed = Path(out_path).read_text(encoding="utf-8", errors="replace")
    except OSError:
        printed = ""
    note(f"[{label}] output before it stopped:\n{printed.rstrip()[-8000:] or '(nothing)'}")


def read_logs(home):
    logs = sorted((client_dir(home) / "Logs").glob("Client_*.log"))
    return "".join(p.read_text(encoding="utf-8", errors="replace") for p in logs), logs


def run_client(args, home, work, label, server, extra_args, min_up, connect):
    """Starts the client, waits for it to connect when `connect`, keeps it
    up `min_up` seconds and closes it. Returns the log text this run added,
    or None when it did not get that far."""
    quit_file = work / f"quit-{label}"
    out_path = work / f"{label}.out"
    env = dict(os.environ)
    env["HOME"] = str(home)
    env["USERPROFILE"] = str(home)
    # Windows takes the home folder from the profile, not USERPROFILE.
    env["CASPAR_TEST_HOME"] = str(home)
    env[QUIT_VAR] = str(quit_file)
    env.pop("XDG_CONFIG_HOME", None)
    env.pop("XDG_DATA_HOME", None)
    env.pop("XDG_CACHE_HOME", None)
    before, _ = read_logs(home)
    mark = server.mark()
    command = [args.client, *extra_args]
    note(f"[{label}] starting: {command}")
    started = time.monotonic()
    with open(out_path, "wb") as out:
        process = subprocess.Popen(command, env=env, stdout=out, stderr=subprocess.STDOUT, cwd=work)
    try:
        # The handshake: the client asks the server's channels once connected.
        if connect and not wait_for("the client to connect to the fake server and ask INFO",
                        lambda: server.seen_since(mark, "INFO"), args.timeout, process):
            show_early_exit(label, home, before, out_path)
            return None
        if connect:
            note(f"[{label}] connected after {time.monotonic() - started:.1f} s")
        # Past the startup guard's five seconds, so the start counts as
        # finished, and some frames with the server connected.
        while time.monotonic() - started < min_up and process.poll() is None:
            time.sleep(0.1)
        if process.poll() is not None:
            fail(f"[{label}] the client exited with {process.returncode} on its own")
            show_early_exit(label, home, before, out_path)
            return None
        # Empty: any words in it are menu commands to run before closing.
        quit_file.write_text("")
        try:
            code = process.wait(timeout=args.timeout)
        except subprocess.TimeoutExpired:
            fail(f"[{label}] the client did not quit within {args.timeout} s of being asked "
                 "(a prompt such as unsaved changes may be up)")
            return None
        note(f"[{label}] exited with {code} after {time.monotonic() - started:.1f} s")
        if code != 0:
            fail(f"[{label}] exit code {code}, expected 0")
    finally:
        if process.poll() is None:
            process.kill()
            process.wait()
        # The log lines are echoed on stderr too; show only the rest.
        logged = read_logs(home)[0]
        output = [l for l in out_path.read_text(encoding="utf-8", errors="replace").splitlines()
                  if l.strip() and l not in logged]
        if output:
            note(f"[{label}] other output:\n" + "\n".join(output))
    after, _ = read_logs(home)
    return after[len(before):] if after.startswith(before) else after


def check_expected(label, text, patterns):
    """Every `--expect-log` pattern matches a line this run logged."""
    if text is None:
        return
    for pattern in patterns:
        if not any(re.search(pattern, line) for line in text.splitlines()):
            fail(f"[{label}] no log line matches {pattern!r}")


def check_log(label, text, expect_report, connected):
    """No errors, and the closing report says what the run should have had."""
    if text is None:
        return
    note(f"[{label}] log:\n{text.rstrip()}")
    for line in text.splitlines():
        if re.search(r"\] \[[CF]\] ", line) or "panicked" in line:
            if any(re.search(known, line) for known in KNOWN_ERRORS):
                note(f"[{label}] known error, as the C++ client logs it: {line}")
                continue
            fail(f"[{label}] error in the log: {line}")
        elif re.search(r"\] \[W\] ", line):
            # Warnings are shown, not failed: a runner without NDI or a sound
            # card warns as a venue PC without them would.
            print(f"::warning::[{label}] {line}" if ON_ACTIONS else f"warning: {line}", flush=True)
    reports = [l for l in text.splitlines() if REPORT in l]
    if not reports:
        fail(f"[{label}] the log has no '{REPORT}' line: the quit hook did not run")
        return
    report = reports[-1]
    rundown, items = expect_report
    m = re.search(r'rundown "(.*)" with (\d+) items', report)
    if not m:
        fail(f"[{label}] unreadable report: {report}")
        return
    if rundown is not None:
        if not m.group(1).replace("\\\\", "\\").endswith(rundown):
            fail(f"[{label}] the open rundown is {m.group(1)!r}, expected {rundown!r}")
        if int(m.group(2)) != items:
            fail(f"[{label}] the rundown has {m.group(2)} items, expected {items}")
    if connected and f'server "Localhost" connected {SERVER_VERSION}' not in report:
        fail(f"[{label}] Localhost is not reported connected with version {SERVER_VERSION}: {report}")


def read_only(path):
    """Opens a database without writing to it (a file: URI, so spaces and
    drive letters are escaped properly on every OS)."""
    return sqlite3.connect(f"{path.resolve().as_uri()}?mode=ro", uri=True)


def devices(home):
    db = read_only(client_dir(home) / "Database.s3db")
    try:
        return db.execute("SELECT Name, Address, Port, Version FROM Device").fetchall()
    finally:
        db.close()


def add_localhost(home):
    """What an operator does in Settings > Servers on a new install: add the
    server on this machine. A new database on Windows already lists it."""
    db = sqlite3.connect(client_dir(home) / "Database.s3db")
    try:
        with db:
            db.execute(
                "INSERT INTO Device (Name, Address, Port, Username, Password, Description, Version, "
                "Shadow, Channels, ChannelFormats, PreviewChannel, LockedChannel, TemplatePath, "
                "MediaPath, ServerPath) VALUES('Localhost', '127.0.0.1', ?, '', '', '', '', 'No', "
                "0, '', 0, 0, '', '', '')", (PORT,))
    finally:
        db.close()


def check_locations(home, label):
    """The database, logs and settings are where the C++ client keeps them,
    and the client wrote nothing else in the home folder."""
    folder = client_dir(home)
    database = folder / "Database.s3db"
    if not database.is_file():
        fail(f"[{label}] no database at {database}")
    else:
        db = read_only(database)
        try:
            version = db.execute(
                "SELECT Value FROM Configuration WHERE Name = 'DatabaseVersion'").fetchone()
            note(f"[{label}] database version {version[0] if version else None}")
            if not version or not version[0]:
                fail(f"[{label}] the database has no DatabaseVersion")
            settings = db.execute("SELECT COUNT(*) FROM Configuration").fetchone()[0]
            if settings < 10:
                fail(f"[{label}] the database holds {settings} settings; the defaults are missing")
        finally:
            db.close()
    if not list((folder / "Logs").glob("Client_*.log")):
        fail(f"[{label}] no log in {folder / 'Logs'}")
    for marker in ("starting.marker", "running.marker"):
        if (folder / marker).exists():
            fail(f"[{label}] {marker} is still there after a normal close")
    written = sorted(
        p.relative_to(home).as_posix() for p in home.rglob("*") if p.is_file()
    )
    shown = [p for p in written if not p.startswith(".cache/")]
    note(f"[{label}] files in the home folder (without .cache):\n  " + "\n  ".join(shown))
    for path in written:
        if path.startswith(".CasparCG/Client/"):
            continue
        if any(fnmatch.fnmatch(path, pattern) for pattern in ALLOWED_OUTSIDE):
            continue
        fail(f"[{label}] written outside ~/.CasparCG/Client: ~/{path}")


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("client", help="the packaged casparcg-client executable")
    parser.add_argument("--work", help="folder for the home folder and outputs (default: a new temporary one)")
    parser.add_argument("--timeout", type=float, default=90, help="seconds to wait for each step")
    parser.add_argument("--min-up", type=float, default=8, help="seconds the first run stays open")
    parser.add_argument("--expect-log", action="append", default=[], metavar="REGEX",
                        help="a line every run must log, e.g. the renderer it drew with "
                             "(software-rendering.yml); may be given more than once")
    args = parser.parse_args()

    if not Path(args.client).is_file():
        fail(f"no client at {args.client}")
        return 1
    args.client = str(Path(args.client).resolve())
    work = Path(args.work) if args.work else Path(tempfile.mkdtemp(prefix="caspar-smoke-"))
    work = work.resolve()
    home = work / "home"
    if home.exists():
        shutil.rmtree(home)
    home.mkdir(parents=True)
    # A folder with a space, and a rundown name with one: paths at venues have both.
    rundowns = work / "smoke rundowns"
    rundowns.mkdir(exist_ok=True)
    rundown = rundowns / RUNDOWN.name
    shutil.copyfile(RUNDOWN, rundown)
    items = RUNDOWN.read_text(encoding="utf-8").count("<item>")
    note(f"work folder {work}")

    try:
        server = FakeServer()
    except OSError as error:
        fail(f"cannot listen on 127.0.0.1:{PORT} for the fake server: {error}")
        return 1
    try:
        # 1. A new install: the database is made, the rundown opens.
        windows = sys.platform == "win32"
        first = run_client(args, home, work, "first-start", server,
                           ["--rundown", str(rundown)], args.min_up, connect=windows)
        check_log("first-start", first, (RUNDOWN.name, items), connected=windows)
        check_expected("first-start", first, args.expect_log)
        check_locations(home, "first-start")
        if failures:
            return 1
        listed = devices(home)
        note(f"servers in the new database: {listed}")
        if windows:
            if [d[:3] for d in listed] != [("Localhost", "127.0.0.1", PORT)]:
                fail(f"a new database on Windows lists {listed}, expected only Localhost 127.0.0.1:{PORT}")
        elif listed:
            fail(f"a new database lists servers {listed}; the C++ client adds none outside Windows")
        else:
            add_localhost(home)
        # 2. Started again on that database: connects, opens the rundown.
        second = run_client(args, home, work, "second-start", server,
                            ["--rundown", str(rundown)], 6, connect=True)
        check_log("second-start", second, (RUNDOWN.name, items), connected=True)
        check_expected("second-start", second, args.expect_log)
        if second is not None and "did not close normally" in second:
            fail("[second-start] the first run's close was not recorded as normal")
        check_locations(home, "second-start")
        local = [d for d in devices(home) if d[0] == "Localhost"]
        if not local or local[0][3] != SERVER_VERSION:
            fail(f"the server's version did not reach the database: {local}")
    finally:
        server.close()
    if failures:
        note(f"{len(failures)} failure(s); outputs in {work}")
        return 1
    note("smoke test passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())

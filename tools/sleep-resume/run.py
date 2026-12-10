#!/usr/bin/env python3
"""Sleep and resume, C++ client against Rust client (work item 295).

    tools/sleep-resume/run.py --cpp <C++ casparcg-client> --rust <Rust casparcg-client> [--out DIR]

A machine going to sleep is simulated on Linux the way the work item asks:
the client process is stopped with SIGSTOP (nothing in it runs, its timers
fall behind) while the network around it changes, then continued with
SIGCONT. Each client runs under Xvfb against a scripted CasparCG server on
127.0.0.1 that logs every connection and line, with a database that names
that one server. Cases:

  asleep-server-restarted   stopped 12 s; meanwhile the server drops the
                            connection and refuses for 3 s, then listens
                            again (a server restarted, or a network that
                            came back with the venue switch rebooted).
                            How long after waking is the server connected
                            again?
  asleep-nothing-changed    stopped 20 s with the server untouched (a short
                            sleep on a network that stayed). Does the client
                            keep its connection, or reconnect?
  awake-server-restarted    not stopped: the server drops and refuses 3 s
                            (the baseline both clients are known to share).

Writes OUT/report.md (default target/sleep-resume) and prints it. Needs Xvfb
and sqlite3 (apt install xvfb sqlite3 libxkbcommon-x11-0). The C++ client
creates the database; both runs then copy it.
"""
import argparse
import os
import shutil
import signal
import socket
import sqlite3
import subprocess
import sys
import tempfile
import threading
import time

POLLING_ANSWERS = {
    "VERSION": "201 VERSION OK\r\n2.4.3 6efed52 Stable\r\n",
    "INFO": "200 INFO OK\r\n1 1080i5000 PLAYING\r\n2 1080i5000 PLAYING\r\n\r\n",
    "CLS": "200 CLS OK\r\n\r\n",
    "TLS": "200 TLS OK\r\n\r\n",
    "DATA LIST": "200 DATA LIST OK\r\n\r\n",
    "THUMBNAIL LIST": "200 THUMBNAIL LIST OK\r\n\r\n",
}


class Server:
    """A CasparCG server that answers the connect handshake and logs, and can
    drop everything and refuse for a while."""

    def __init__(self):
        self.port = None
        self.accepted = []  # monotonic times of accepted connections
        self.lines = []  # (time, connection, line)
        self.clients = []
        self.listener = None
        self.lock = threading.Lock()
        self.listen()

    def listen(self):
        sock = socket.socket()
        sock.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        end = time.monotonic() + 10
        while True:
            try:
                sock.bind(("127.0.0.1", self.port or 0))
                break
            except OSError:
                if time.monotonic() > end:
                    raise
                time.sleep(0.1)
        sock.listen(16)
        self.port = sock.getsockname()[1]
        self.listener = sock
        threading.Thread(target=self.accept, args=(sock,), daemon=True).start()

    def accept(self, sock):
        while True:
            try:
                conn, _ = sock.accept()
            except OSError:
                return
            with self.lock:
                self.accepted.append(time.monotonic())
                number = len(self.accepted)
                self.clients.append(conn)
            threading.Thread(target=self.serve, args=(conn, number), daemon=True).start()

    def serve(self, conn, number):
        data = b""
        while True:
            try:
                chunk = conn.recv(4096)
            except OSError:
                return
            if not chunk:
                return
            data += chunk
            while b"\r\n" in data:
                line, data = data.split(b"\r\n", 1)
                text = line.decode("utf-8", "replace")
                with self.lock:
                    self.lines.append((time.monotonic(), number, text))
                command = text.split(" ")[0].upper()
                two = " ".join(text.upper().split(" ")[:2])
                answer = POLLING_ANSWERS.get(two) or POLLING_ANSWERS.get(command) or "202 %s OK\r\n" % command
                try:
                    conn.sendall(answer.encode())
                except OSError:
                    return

    def drop_and_refuse(self, seconds):
        with self.lock:
            for conn in self.clients:
                try:
                    conn.shutdown(socket.SHUT_RDWR)
                except OSError:
                    pass
                conn.close()
            self.clients.clear()
        try:
            self.listener.shutdown(socket.SHUT_RDWR)
        except OSError:
            pass
        self.listener.close()
        time.sleep(seconds)
        self.listen()

    def connections(self):
        with self.lock:
            return len(self.accepted)

    def wait_connections(self, n, limit):
        end = time.monotonic() + limit
        while time.monotonic() < end:
            if self.connections() >= n:
                with self.lock:
                    return self.accepted[n - 1]
            time.sleep(0.05)
        return None


def prepare_database(cpp, home, server_port):
    """The C++ client makes the database; then one server and no What's New."""
    os.makedirs(home, exist_ok=True)
    env = dict(os.environ, HOME=home)
    proc = subprocess.Popen([cpp], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                            start_new_session=True)
    database = os.path.join(home, ".CasparCG", "Client", "Database.s3db")
    end = time.monotonic() + 40
    while time.monotonic() < end and not os.path.exists(database):
        time.sleep(0.2)
    time.sleep(4)
    os.killpg(proc.pid, signal.SIGKILL)
    proc.wait()
    db = sqlite3.connect(database)
    db.execute("DELETE FROM Device")
    db.execute(
        "INSERT INTO Device (Name, Address, Port, Username, Password, Description, Version, Shadow, Channels, "
        "ChannelFormats, PreviewChannel, LockedChannel, TemplatePath, MediaPath, ServerPath) VALUES "
        "('Venue', '127.0.0.1', ?, '', '', '', '', 'No', 2, '1080i5000,1080i5000', 0, 0, '', '', '')",
        (server_port,))
    for name, value in (("HideWhatsNew", "true"),):
        if db.execute("SELECT 1 FROM Configuration WHERE Name = ?", (name,)).fetchone():
            db.execute("UPDATE Configuration SET Value = ? WHERE Name = ?", (value, name))
        else:
            db.execute("INSERT INTO Configuration (Name, Value) VALUES (?, ?)", (name, value))
    db.commit()
    db.close()
    marker = os.path.join(home, ".CasparCG", "Client", "starting.marker")
    if os.path.exists(marker):
        os.remove(marker)
    return database


def run_case(kind, binary, template_home, server, case, out):
    home = tempfile.mkdtemp(prefix="%s-%s-" % (kind, case), dir=out)
    shutil.copytree(template_home, home, dirs_exist_ok=True)
    env = dict(os.environ, HOME=home, XDG_CONFIG_HOME=os.path.join(home, ".config"))
    log = open(os.path.join(out, "%s-%s.log" % (kind, case)), "w")
    before = server.connections()
    proc = subprocess.Popen([binary], env=env, stdout=log, stderr=subprocess.STDOUT, start_new_session=True)
    result = {}
    try:
        if server.wait_connections(before + 1, 60) is None:
            return {"error": "never connected"}
        # Past the first five seconds: the original's reconnect timer, started
        # by the first attempt, is still running until then, and a drop
        # inside that window is retried when it fires, not five seconds on.
        time.sleep(8)
        connected = server.connections()
        if case == "awake-server-restarted":
            t0 = time.monotonic()
            server.drop_and_refuse(3)
            again = server.wait_connections(connected + 1, 30)
            result["back after"] = None if again is None else again - t0
        elif case == "asleep-server-restarted":
            os.killpg(proc.pid, signal.SIGSTOP)
            time.sleep(2)
            server.drop_and_refuse(3)
            time.sleep(7)
            woke = time.monotonic()
            os.killpg(proc.pid, signal.SIGCONT)
            again = server.wait_connections(connected + 1, 30)
            result["back after wake"] = None if again is None else again - woke
        elif case == "asleep-nothing-changed":
            os.killpg(proc.pid, signal.SIGSTOP)
            time.sleep(20)
            os.killpg(proc.pid, signal.SIGCONT)
            time.sleep(10)
            result["new connections"] = server.connections() - connected
        result["alive"] = proc.poll() is None
        return result
    finally:
        try:
            os.killpg(proc.pid, signal.SIGCONT)
            os.killpg(proc.pid, signal.SIGKILL)
        except ProcessLookupError:
            pass
        proc.wait()


def fmt(result):
    if "error" in result:
        return result["error"]
    parts = []
    for key, value in result.items():
        if isinstance(value, float):
            parts.append("%s %.1f s" % (key, value))
        elif value is None:
            parts.append("%s: never" % key)
        else:
            parts.append("%s: %s" % (key, value))
    return ", ".join(parts)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--cpp", required=True)
    parser.add_argument("--rust", required=True)
    parser.add_argument("--out", default=os.path.join("target", "sleep-resume"))
    parser.add_argument("--display", default=":95")
    args = parser.parse_args()
    out = os.path.abspath(args.out)
    shutil.rmtree(out, ignore_errors=True)
    os.makedirs(out)
    xvfb = subprocess.Popen(["Xvfb", args.display, "-screen", "0", "1600x1000x24", "-nolisten", "tcp"],
                            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    os.environ["DISPLAY"] = args.display
    os.environ.setdefault("QT_QPA_PLATFORM", "xcb")
    time.sleep(1)
    server = Server()
    rows = []
    try:
        template = os.path.join(out, "home-template")
        prepare_database(os.path.abspath(args.cpp), template, server.port)
        for case in ("awake-server-restarted", "asleep-server-restarted", "asleep-nothing-changed"):
            row = [case]
            for kind, binary in (("cpp", args.cpp), ("rust", args.rust)):
                row.append(fmt(run_case(kind, os.path.abspath(binary), template, server, case, out)))
            rows.append(row)
    finally:
        xvfb.terminate()
    lines = ["| Case | C++ client | Rust client |", "|---|---|---|"]
    lines += ["| %s | %s | %s |" % tuple(row) for row in rows]
    report = "\n".join(lines) + "\n"
    with open(os.path.join(out, "report.md"), "w") as f:
        f.write(report)
    print(report)
    return 0


if __name__ == "__main__":
    sys.exit(main())

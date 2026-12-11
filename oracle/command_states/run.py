#!/usr/bin/env python3
"""Runs every command of commands.txt in every state in the original client
(the harness build.sh links) and writes the transcript the Rust test
compares with (item 387).

    run.py HARNESS CLIENT_CHECKOUT [STATE|STATE:N ...]

With no cells it runs them all and writes
crates/caspar-client/tests/fixtures/command_states.transcript; with cells
(a state, or state:N for the Nth entry of commands.txt) it prints those blocks.

Each cell is one start of the client on a fresh home folder: a copy of a
database the client wrote on its first start (one server, "Server", on this
worker's fake_server.py, or none for the noservers state), the smoke rundown
(crates/caspar-e2e/tests/fixtures/smoke.xml) opened with --rundown. The
harness puts the window in the state, runs the command, and writes what it
saw; transcript.py turns that into the block.
"""
import os
import queue
import shutil
import socket
import sqlite3
import subprocess
import sys
import tempfile
import threading
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(os.path.join(HERE, "..", ".."))
sys.path.insert(0, HERE)
import transcript  # noqa: E402

RUNDOWN = os.path.join(ROOT, "crates", "caspar-e2e", "tests", "fixtures", "smoke.xml")
OUT = os.path.join(ROOT, "crates", "caspar-client", "tests", "fixtures", "command_states.transcript")
STATES = ["none", "one", "many", "onair", "locked", "noservers"]
# What each cell's harness wrote, kept so that transcript.py changes need
# no new run (RAW_ONLY=1 rebuilds the transcript from them).
RAW = os.environ.get("RAW", os.path.join(HERE, "build", "raw"))


def block_from(path, state, command):
    with open(path, encoding="utf-8") as f:
        home = f.readline().rstrip("\n")
        raw = [l.rstrip("\n").split("\t", 1) for l in f if "\t" in l]
    return transcript.block(state, command, raw, home)


def commands():
    with open(os.path.join(HERE, "commands.txt"), encoding="utf-8") as f:
        return [l.rstrip("\n") for l in f if l.strip() and not l.startswith("#")]


def free_port():
    s = socket.socket()
    s.bind(("127.0.0.1", 0))
    port = s.getsockname()[1]
    s.close()
    return port


class Worker:
    def __init__(self, n, harness):
        self.harness = harness
        self.display = ":%d" % (90 + n)
        self.dir = tempfile.mkdtemp(prefix="cmdstates%d-" % n)
        self.xvfb = subprocess.Popen(["Xvfb", self.display, "-screen", "0", "1600x1000x24", "-noreset"],
                                     stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        time.sleep(1)
        env = dict(os.environ, DISPLAY=self.display)
        self.wm = subprocess.Popen(["openbox"], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        self.port = free_port()
        self.log = os.path.join(self.dir, "server.log")
        self.server = subprocess.Popen([sys.executable, os.path.join(HERE, "fake_server.py"), str(self.port), self.log],
                                       stdout=subprocess.PIPE)
        self.server.stdout.readline()
        self.template = self.make_template()

    def env(self, home):
        return dict(os.environ, DISPLAY=self.display, HOME=home, QT_QPA_PLATFORM="xcb",
                    LC_ALL="C.UTF-8", TZ="UTC", QT_LINUX_ACCESSIBILITY_ALWAYS_ON="0")

    def make_template(self):
        home = os.path.join(self.dir, "template")
        os.makedirs(home)
        db = os.path.join(home, "Database.s3db")
        env = self.env(home)
        env.update(CELL_STATE="init", CELL_OUT=os.path.join(home, "init.txt"), CELL_AMCP=self.log)
        subprocess.run([self.harness, "--sqlitepath", db], env=env, timeout=120,
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        c = sqlite3.connect(db)
        c.execute("DELETE FROM Device")
        settings = [("HideWhatsNew", "true"), ("OscControlPort", str(free_port())),
                    ("OscMonitorPort", str(free_port())), ("OscWebSocketPort", str(free_port())),
                    ("SheetCachePort", str(free_port()))]
        for name, value in settings:
            if not c.execute("UPDATE Configuration SET Value=? WHERE Name=?", (value, name)).rowcount:
                c.execute("INSERT INTO Configuration (Name, Value) VALUES(?, ?)", (name, value))
        c.commit()
        c.close()
        shutil.copy(db, os.path.join(self.dir, "noservers.s3db"))
        c = sqlite3.connect(db)
        c.execute("INSERT INTO Device (Name, Address, Port, Username, Password, Description, Version, Shadow, "
                  "Channels, ChannelFormats, PreviewChannel, LockedChannel, TemplatePath, MediaPath, ServerPath) "
                  "VALUES('Server', '127.0.0.1', ?, '', '', '', '', 'No', 2, '1080i5000,1080i5000', 0, 0, '', '', '')",
                  (self.port,))
        c.commit()
        c.close()
        return db

    def cell(self, state, command):
        home = tempfile.mkdtemp(dir=self.dir)
        data = os.path.join(home, ".CasparCG", "Client")
        os.makedirs(data)
        db = os.path.join(home, "Database.s3db")
        shutil.copy(os.path.join(self.dir, "noservers.s3db") if state == "noservers" else self.template, db)
        rundown = os.path.join(home, "Show.xml")
        shutil.copy(RUNDOWN, rundown)
        out = os.path.join(home, "cell.txt")
        env = self.env(home)
        env.update(CELL_STATE=state, CELL_COMMAND=command, CELL_OUT=out, CELL_AMCP=self.log)
        try:
            subprocess.run([self.harness, "--sqlitepath", db, "--rundown", rundown], env=env, timeout=90,
                           stdout=open(os.path.join(home, "client.log"), "w"), stderr=subprocess.STDOUT)
        except subprocess.TimeoutExpired:
            pass
        keep = os.path.join(RAW, "%s-%s.txt" % (state, command.replace("/", "_").replace(">", "_")))
        os.makedirs(RAW, exist_ok=True)
        with open(keep, "w", encoding="utf-8") as f:
            f.write(home + "\n")
            if os.path.exists(out):
                with open(out, encoding="utf-8") as cell:
                    f.write(cell.read())
        shutil.rmtree(home, ignore_errors=True)
        return block_from(keep, state, command)

    def close(self):
        for p in (self.server, self.wm, self.xvfb):
            p.kill()
        shutil.rmtree(self.dir, ignore_errors=True)


def main():
    harness, _client = sys.argv[1], sys.argv[2]
    wanted = sys.argv[3:]
    cmds = commands()
    cells = []
    for state in STATES:
        for n, command in enumerate(cmds):
            name = "%s:%d" % (state, n + 1)
            if not wanted or state in wanted or name in wanted:
                cells.append((len(cells), state, command))
    jobs = queue.Queue()
    results = {}
    for c in cells:
        keep = os.path.join(RAW, "%s-%s.txt" % (c[1], c[2].replace("/", "_").replace(">", "_")))
        if os.environ.get("RESUME") and os.path.exists(keep):
            # RESUME=1: cells already in build/raw are not run again.
            results[c[0]] = block_from(keep, c[1], c[2])
        else:
            jobs.put(c)
    if os.environ.get("RAW_ONLY"):
        for i, state, command in cells:
            keep = os.path.join(RAW, "%s-%s.txt" % (state, command.replace("/", "_").replace(">", "_")))
            results[i] = block_from(keep, state, command)
        cells = []
        jobs = queue.Queue()
    workers = [Worker(n, harness) for n in range(int(os.environ.get("WORKERS", "2")) if not jobs.empty() else 0)]

    def work(w):
        while True:
            try:
                i, state, command = jobs.get_nowait()
            except queue.Empty:
                return
            results[i] = w.cell(state, command)
            print("%s | %s" % (state, command), file=sys.stderr, flush=True)

    threads = [threading.Thread(target=work, args=(w,)) for w in workers]
    for t in threads:
        t.start()
    for t in threads:
        t.join()
    for w in workers:
        w.close()
    text = "".join(results[i] for i in sorted(results))
    if wanted:
        sys.stdout.write(text)
    else:
        with open(OUT, "w", encoding="utf-8") as f:
            f.write(transcript.HEADER + text)
        print("wrote", OUT)


if __name__ == "__main__":
    main()

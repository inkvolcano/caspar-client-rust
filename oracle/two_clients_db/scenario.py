"""Runs a two-client scenario on one database file (work item 291).

    python3 -I scenario.py <scenario.txt> <database file> <client A> <client B>

Clients A and B are dbclient programs (the C++ oracle's or the Rust example),
each a process of its own, as two client windows would be. Another program
holding the file is played by this script with Python's sqlite3. The
transcript goes to stdout; see crates/caspar-db/tests/two_clients/scenario.txt
for the commands.
"""
import os
import sqlite3
import subprocess
import sys
import threading
import time


class Client:
    def __init__(self, program, database):
        self.process = subprocess.Popen(
            [program, database], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
            text=True, bufsize=1, env=dict(os.environ, QT_QPA_PLATFORM="offscreen"))

    def run(self, command):
        self.process.stdin.write(command + "\n")
        self.process.stdin.flush()
        lines = []
        while True:
            line = self.process.stdout.readline()
            if line == "":
                lines.append("(the client ended)")
                return lines
            line = line.rstrip("\n")
            if line == ".":
                return lines
            lines.append(line)


def hold(database, kind, seconds, ready):
    connection = sqlite3.connect(database, timeout=30, isolation_level=None)
    if kind == "write":
        connection.execute("BEGIN IMMEDIATE")
    else:
        connection.execute("BEGIN")
        connection.execute("SELECT count(*) FROM Configuration").fetchall()
    ready.set()
    time.sleep(seconds)
    connection.execute("ROLLBACK")
    connection.close()


def main():
    script, database, program_a, program_b = sys.argv[1:5]
    if os.path.exists(database):
        os.remove(database)
    clients = {}
    holder = None
    for raw in open(script, encoding="utf-8"):
        line = raw.rstrip("\n")
        if not line.strip():
            print()
            continue
        if line.startswith("#"):
            print(line)
            continue
        words = line.split()
        if words[0] in ("A", "B"):
            name = words[0]
            if name not in clients:
                clients[name] = Client(program_a if name == "A" else program_b, database)
            began = time.monotonic()
            lines = clients[name].run(" ".join(words[1:]))
            waited = round(time.monotonic() - began)
            print(line)
            for answer in lines:
                print("  " + answer)
            if waited >= 1:
                print(f"  (waited {waited} s)")
            if words[1] == "quit":
                clients[name].process.wait()
                del clients[name]
        elif words[0] == "hold":
            ready = threading.Event()
            holder = threading.Thread(target=hold, args=(database, words[1], float(words[2]), ready))
            holder.start()
            ready.wait()
            print(line)
        elif words[0] == "wait":
            holder.join()
            print(line)
        elif words[0] == "integrity":
            connection = sqlite3.connect(database, timeout=30)
            result = connection.execute("PRAGMA integrity_check").fetchone()[0]
            connection.close()
            print(line)
            print("  " + result)
        else:
            raise SystemExit(f"unknown scenario line: {line}")
    for client in clients.values():
        client.run("quit")


main()

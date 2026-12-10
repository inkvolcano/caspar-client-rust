#!/usr/bin/env python3
"""Record everything a CasparCG client puts on the wire while it connects
and then sits idle.

    capture.py CLIENT_BINARY SCENE OUT_DIR [--seconds N] [--proxy on|off]

SCENE is one of SCENES below. The client gets its own home and database
(created by a first start, as oracle/smoke/capture.py does), one server
`Server` at 127.0.0.1 on a free port served by wire_server.py, and free
ports for its OSC listeners so two captures can run side by side. Nothing
else is changed from a fresh database: auto refresh, thumbnails and the rest
are the defaults unless the scene says otherwise.

The client is given wire_server.py's HTTP proxy in http_proxy, https_proxy
and all_proxy (both cases), so the update check is recorded; `--proxy off`
starts it with no proxy variables at all.

Three recordings land in OUT_DIR:

- server.log: every byte the client wrote on each AMCP connection, with
  the time (wire_server.py's format);
- syn.log: every connection attempt to the server port (tcpdump on lo,
  `<ms since the epoch>\\tSYN` / `\\tRST`), refused attempts included;
- server.log also has `proxy N > ...`: the request heads the client sent
  to the HTTP proxy it was given (HTTPS_PROXY), which refuses them;
- strace.log: the client's network system calls (socket, connect,
  setsockopt, bind, sendto, sendmsg), for socket options (keepalive) and
  for anything sent anywhere but the AMCP server.

compare.py turns them into one transcript per client and compares.
"""
import os
import select
import shutil
import signal
import socket
import sqlite3
import subprocess
import sys
import threading
import time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "smoke"))
from capture import free_port, window_id  # noqa: E402  (oracle/smoke/capture.py)

WINDOW = os.environ.get("WINDOW_TITLE", "CasparCG Client v")

# name: (server options, configuration rows, seconds to record)
SCENES = {
    # Connect, then ten minutes with nothing touched. Auto refresh is off in
    # a fresh database; two thumbnails make the thumbnail worker fetch.
    # 630 s: ten minutes, and no 60 s timer due near the end of the recording.
    "idle": (["--thumbnails", "2"], [], 630),
    # The same with Auto Refresh Library on, every 60 s.
    "autorefresh": (["--thumbnails", "2"],
                    [("AutoRefreshLibrary", "true"), ("RefreshLibraryInterval", "60")], 630),
    # The server goes away 20 s after the client connected and comes back
    # 12 s later: the reconnect attempts and what is sent on reconnecting.
    "reconnect": (["--drop-at", "20", "--down", "12"], [], 75),
    # The server comes up 12.5 s after the client's first attempt (between
    # its third and fourth attempt, whenever each program got to its first).
    "late": (["--up-after", "12.5"], [], 40),
}


TCPDUMP_HINT = ("tcpdump needs root (CAP_NET_RAW) or passwordless sudo (sudo -n), "
                "and the tcpdump package (apt-get install tcpdump)")


def start_tcpdump(port, timeout=30):
    """Starts tcpdump on lo for SYN/RST to and from `port` and waits until it
    captures. Exits with tcpdump's own words if it can't start, instead of
    waiting forever for a "listening on" that never comes."""
    sudo = [] if os.geteuid() == 0 else ["sudo", "-n"]
    command = sudo + ["tcpdump", "-i", "lo", "-nn", "-l", "--immediate-mode", "-tt",
                      "tcp port %d and (tcp[tcpflags] & (tcp-syn|tcp-rst) != 0)" % port]
    try:
        syn = subprocess.Popen(command, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    except FileNotFoundError as e:
        raise SystemExit("capture.py: tcpdump could not start: %s not found. %s." % (e.filename, TCPDUMP_HINT))
    # Capturing once it says so on stderr. Read raw bytes with a deadline:
    # a line-buffered read would block past the deadline.
    said = b""
    deadline = time.monotonic() + timeout
    fd = syn.stderr.fileno()
    while b"listening on" not in said:
        left = deadline - time.monotonic()
        if left <= 0:
            problem = "no \"listening on\" within %d s" % timeout
            break
        ready, _, _ = select.select([fd], [], [], left)
        if not ready:
            continue
        chunk = os.read(fd, 4096)
        if not chunk:
            problem = "it exited with status %s" % syn.wait(5)
            break
        said += chunk
    else:
        return sudo, syn
    if syn.poll() is None:
        # Under sudo, syn is sudo: SIGKILL can't be passed on, and without a
        # terminal the root tcpdump would outlive it. Kill tcpdump first.
        if sudo:
            subprocess.run(sudo + ["pkill", "-KILL", "-P", str(syn.pid)], check=False)
        syn.kill()
        syn.wait(5)
    words = said.decode(errors="replace").strip() or "(nothing on stderr)"
    raise SystemExit("capture.py: tcpdump could not start (%s): %s\n  command: %s\n  %s."
                     % (problem, words, " ".join(command), TCPDUMP_HINT))


def main():
    binary, scene, out = sys.argv[1], sys.argv[2], sys.argv[3]
    options = dict(zip(sys.argv[4::2], sys.argv[5::2]))
    server_options, rows, seconds = SCENES[scene]
    seconds = int(options.get("--seconds", seconds))
    if os.path.exists(out):
        shutil.rmtree(out)
    os.makedirs(out)
    work = os.path.join(out, "work")
    home = os.path.join(work, "home")
    os.makedirs(home)
    db_path = os.path.join(work, "Database.s3db")
    proxy_port = free_port()
    # Only our proxy: whatever the machine has set goes.
    env = {k: v for k, v in os.environ.items() if "proxy" not in k.lower()}
    env.update(HOME=home, QT_QPA_PLATFORM="xcb", LANG="C.UTF-8",
               XDG_CONFIG_HOME=os.path.join(home, ".config"))
    first_env = dict(env)
    if options.get("--proxy", "on") == "on":
        for key in ("http_proxy", "https_proxy", "HTTP_PROXY", "HTTPS_PROXY", "all_proxy", "ALL_PROXY"):
            env[key] = "http://127.0.0.1:%d" % proxy_port

    # First start writes the database; the settings go in while it is down.
    # (no proxy at all: its update check goes nowhere)
    first = subprocess.Popen([binary, "--sqlitepath", db_path], env=first_env,
                             stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    window_id(WINDOW)
    time.sleep(3)
    first.send_signal(signal.SIGTERM)
    first.wait(30)
    marker = os.path.join(home, ".CasparCG", "Client", "starting.marker")
    if os.path.exists(marker):
        os.remove(marker)

    amcp_port = free_port()
    ports = {"amcp": amcp_port, "proxy": proxy_port}
    db = sqlite3.connect(db_path)
    db.execute("DELETE FROM Device")
    db.execute("INSERT INTO Device (Name, Address, Port, Username, Password, Description, Version, Shadow, "
               "Channels, ChannelFormats, PreviewChannel, LockedChannel, TemplatePath, MediaPath, ServerPath) "
               "VALUES('Server', '127.0.0.1', ?, '', '', '', '', 'No', 1, '1080i5000', 0, 0, '', '', '')",
               (amcp_port,))
    settings = [("HideWhatsNew", "true")]
    for key, kind in (("OscMonitorPort", socket.SOCK_DGRAM), ("OscControlPort", socket.SOCK_DGRAM),
                      ("OscWebSocketPort", socket.SOCK_STREAM)):
        ports[key] = free_port(kind)
        settings.append((key, str(ports[key])))
    for name, value in settings + rows:
        if not db.execute("UPDATE Configuration SET Value=? WHERE Name=?", (value, name)).rowcount:
            db.execute("INSERT INTO Configuration (Name, Value) VALUES(?, ?)", (name, value))
    db.commit()
    db.close()
    with open(os.path.join(out, "ports"), "w") as f:
        f.write("".join("%s %d\n" % kv for kv in ports.items()))

    sudo, syn = start_tcpdump(amcp_port)
    server = subprocess.Popen([sys.executable, os.path.join(HERE, "wire_server.py"), str(amcp_port),
                               os.path.join(out, "server.log"), "--proxy", str(proxy_port)] + server_options,
                              stdout=subprocess.PIPE, text=True)
    server.stdout.readline()
    attempts = []
    first_attempt = threading.Event()

    def read_syn():
        for line in syn.stdout:
            # 1733840000.123456 IP 127.0.0.1.40000 > 127.0.0.1.5250: Flags [S], ...
            parts = line.split()
            if len(parts) < 7 or parts[1] != "IP":
                continue
            stamp, dst, flags = float(parts[0]), parts[4].rstrip(":"), parts[6].strip("[],")
            to_server = dst.endswith(".%d" % amcp_port)
            if flags == "S" and to_server:
                attempts.append("%d\tSYN" % (stamp * 1000))
                if not first_attempt.is_set():
                    first_attempt.set()
                    # wire_server.py --up-after: its countdown starts now.
                    server.send_signal(signal.SIGUSR1)
            elif "R" in flags and not to_server:
                attempts.append("%d\tRST" % (stamp * 1000))

    reader = threading.Thread(target=read_syn, daemon=True)
    reader.start()
    launched = time.time()
    client = subprocess.Popen(["strace", "-f", "-qq", "-tt", "-e",
                               "trace=socket,connect,setsockopt,bind,sendto,sendmsg",
                               "-o", os.path.join(out, "strace.log"),
                               binary, "--sqlitepath", db_path], env=env,
                              stdout=open(os.path.join(out, "client.log"), "w"), stderr=subprocess.STDOUT)
    with open(os.path.join(out, "launched"), "w") as f:
        f.write("%d\n" % (launched * 1000))
    try:
        window_id(WINDOW)
        time.sleep(seconds)
    finally:
        ended = time.time()
        # Recording ends before the quit: what a client sends while quitting
        # is not part of connect and idle.
        server.kill()
        time.sleep(0.5)
        if sudo:
            subprocess.run(sudo + ["pkill", "-INT", "-P", str(syn.pid)], check=False)
        syn.send_signal(signal.SIGINT)
        syn.wait(10)
        reader.join(10)
        client.send_signal(signal.SIGTERM)
        try:
            client.wait(20)
        except subprocess.TimeoutExpired:
            client.kill()
            client.wait()
    with open(os.path.join(out, "syn.log"), "w") as f:
        f.write("".join(line + "\n" for line in attempts))
    with open(os.path.join(out, "ended"), "w") as f:
        f.write("%d\n" % (ended * 1000))


if __name__ == "__main__":
    main()

#!/usr/bin/env python3
"""A scripted CasparCG server that writes down every byte a client sends.

    wire_server.py PORT LOGFILE [--thumbnails N] [--drop-at S --down S]
                   [--up-after S] [--proxy PORT]

Answers like oracle/smoke/fake_server.py (a 2.3 server with one 1080i5000
channel, two clips, one template), plus N thumbnails in THUMBNAIL LIST whose
THUMBNAIL RETRIEVE answers with a tiny PNG, so the client's thumbnail worker
has something to fetch.

The log has one event per line, `<ms since the epoch>\\t<event>`:

    1733840000000\\tconn 1 open
    1733840000006\\tconn 1 > VERSION SERVER\\r\\n
    1733840020000\\tdown

A received line is written with its terminator, every byte that is not
printable ASCII as \\xHH (so `\\r\\n`, a lone `\\n`, a BOM or a trailing space
all show). Bytes left without a newline when a connection closes are written
as `conn N > ...` with no terminator.

--drop-at S closes every connection S seconds after the first one opened
and stops listening for --down seconds: attempts in that time are refused,
as when a server is restarted. --up-after S starts listening only S seconds
after SIGUSR1 (capture.py sends it at the client's first connection
attempt): a server that comes up after the client.
--proxy PORT also serves an HTTP proxy there that logs each request head as
`proxy N > <line>` and answers 502: what the client asks the internet for
(the update check) without reaching it.
"""
import signal
import socket
import sys
import threading
import time

START = time.monotonic()
LOCK = threading.Lock()

CLIPS = ['"AMB"  MOVIE  6445960 20170413094041 268 1/25',
         '"CG1080I50"  STILL  6159792 20170413094041 0 0/1']
TEMPLATES = ['"CASPAR_TEXT"  6159792 20170413094041 HTML']
# A 1x1 PNG, base64, as the server sends thumbnails.
PNG = ("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk"
       "YPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==")


def ms():
    # Wall clock, so the log lines up with capture.py's tcpdump times.
    return int(time.time() * 1000)


def escape(raw):
    out = []
    for b in raw:
        if 0x20 <= b < 0x7f and b != 0x5c:
            out.append(chr(b))
        else:
            out.append("\\x%02x" % b)
    return "".join(out).replace("\\x0d", "\\r").replace("\\x0a", "\\n")


class Server:
    def __init__(self, port, log, thumbnails):
        self.port = port
        self.log = log
        self.thumbnails = ['"THUMB%d"  20170413T094041  %d' % (i + 1, 1000 + i) for i in range(thumbnails)]
        self.conns = {}
        self.next_id = 1
        self.listener = None
        self.first_open = None

    def write(self, event):
        with LOCK:
            self.log.write("%d\t%s\n" % (ms(), event))
            self.log.flush()

    def reply(self, line):
        words = line.split()
        verb = words[0].upper() if words else ""
        rest = " ".join(words[1:]).upper()
        if verb == "VERSION":
            return "201 VERSION OK\r\n2.3.3 LTS\r\n"
        if verb == "INFO" and not rest:
            return "200 INFO OK\r\n1 1080i5000 PLAYING\r\n\r\n"
        if verb == "INFO":
            return "201 INFO OK\r\n<channel/>\r\n"
        if verb == "CLS":
            return "200 CLS OK\r\n" + "".join(c + "\r\n" for c in CLIPS) + "\r\n"
        if verb == "TLS":
            return "200 TLS OK\r\n" + "".join(t + "\r\n" for t in TEMPLATES) + "\r\n"
        if verb == "DATA" and rest.startswith("LIST"):
            return "200 DATA LIST OK\r\n\r\n"
        if verb == "THUMBNAIL" and rest.startswith("LIST"):
            return "200 THUMBNAIL LIST OK\r\n" + "".join(t + "\r\n" for t in self.thumbnails) + "\r\n"
        if verb == "THUMBNAIL" and rest.startswith("RETRIEVE"):
            return "201 THUMBNAIL RETRIEVE OK\r\n" + PNG + "\r\n"
        return "202 %s OK\r\n" % (verb or "EMPTY")

    def serve(self, conn, ident):
        buffer = b""
        try:
            while True:
                data = conn.recv(65536)
                if not data:
                    break
                buffer += data
                while b"\n" in buffer:
                    raw, buffer = buffer.split(b"\n", 1)
                    self.write("conn %d > %s" % (ident, escape(raw + b"\n")))
                    line = raw.rstrip(b"\r").decode("utf-8", "replace")
                    conn.sendall(self.reply(line).encode("utf-8"))
        except OSError:
            pass
        if buffer:
            self.write("conn %d > %s" % (ident, escape(buffer)))
        with LOCK:
            known = self.conns.pop(ident, None)
        if known is not None:
            self.write("conn %d close" % ident)
        try:
            conn.close()
        except OSError:
            pass

    def listen(self):
        s = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
        s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        s.bind(("127.0.0.1", self.port))
        s.listen(8)
        self.listener = s
        threading.Thread(target=self.accept, args=(s,), daemon=True).start()

    def accept(self, s):
        while True:
            try:
                conn, _ = s.accept()
            except OSError:
                return
            with LOCK:
                ident = self.next_id
                self.next_id += 1
                self.conns[ident] = conn
                if self.first_open is None:
                    self.first_open = time.monotonic()
            self.write("conn %d open" % ident)
            threading.Thread(target=self.serve, args=(conn, ident), daemon=True).start()

    def drop(self):
        """Close every connection and stop listening."""
        # shutdown, not only close: close alone leaves the socket listening
        # while the accept thread still holds it.
        try:
            self.listener.shutdown(socket.SHUT_RDWR)
        except OSError:
            pass
        self.listener.close()
        with LOCK:
            conns, self.conns = list(self.conns.items()), {}
        self.write("down")
        for ident, conn in conns:
            self.write("conn %d close" % ident)
            try:
                conn.shutdown(socket.SHUT_RDWR)
            except OSError:
                pass
            conn.close()


def proxy(port, server):
    """An HTTP proxy that writes down each request head and refuses it."""
    s = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    s.bind(("127.0.0.1", port))
    s.listen(8)
    count = [0]

    def serve(conn, ident):
        buffer = b""
        with conn:
            while b"\r\n\r\n" not in buffer:
                data = conn.recv(65536)
                if not data:
                    break
                buffer += data
            head = buffer.split(b"\r\n\r\n", 1)[0]
            for line in head.split(b"\r\n"):
                server.write("proxy %d > %s" % (ident, escape(line + b"\r\n")))
            conn.sendall(b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
        server.write("proxy %d close" % ident)

    def accept():
        while True:
            conn, _ = s.accept()
            count[0] += 1
            server.write("proxy %d open" % count[0])
            threading.Thread(target=serve, args=(conn, count[0]), daemon=True).start()

    threading.Thread(target=accept, daemon=True).start()


def main():
    port, path = int(sys.argv[1]), sys.argv[2]
    options = dict(zip(sys.argv[3::2], sys.argv[4::2]))
    log = open(path, "w", encoding="utf-8")
    server = Server(port, log, int(options.get("--thumbnails", "0")))
    if "--proxy" in options:
        proxy(int(options["--proxy"]), server)
    # capture.py sends SIGUSR1 at the client's first attempt: the start of
    # --up-after's countdown, and nothing otherwise.
    signalled = threading.Event()
    signal.signal(signal.SIGUSR1, lambda *_: signalled.set())
    if "--up-after" in options:
        print("listening", flush=True)
        while not signalled.wait(0.05):
            pass
        time.sleep(float(options["--up-after"]))
        server.listen()
        server.write("up")
    else:
        server.listen()
        print("listening", flush=True)
    if "--drop-at" in options:
        while server.first_open is None:
            time.sleep(0.01)
        delay = server.first_open + float(options["--drop-at"]) - time.monotonic()
        time.sleep(max(0.0, delay))
        server.drop()
        time.sleep(float(options.get("--down", "12")))
        server.listen()
        server.write("up")
    while True:
        time.sleep(3600)


if __name__ == "__main__":
    main()

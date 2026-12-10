#!/usr/bin/env python3
"""A scripted CasparCG server for the end-to-end smoke tests.

Listens on one AMCP port, answers every command the way a 2.3 server with
one 1080i5000 channel, two clips and one template answers, and appends every
line a client writes to a log as `<ms since start>\t<line>`. The same script
serves the C++ client (the capture) and the Rust client.

    fake_server.py PORT LOGFILE [FORMATS [HOST]]

FORMATS (default 1080i5000) is the comma-separated video format of each
channel, as INFO lists them; HOST (default 127.0.0.1) the address to listen
on, so that a second server can have an address of its own (127.0.0.2).
"""
import socket
import sys
import threading
import time

START = time.monotonic()
FORMATS = (sys.argv[3] if len(sys.argv) > 3 else "1080i5000").split(",")
LOCK = threading.Lock()

CLIPS = ['"AMB"  MOVIE  6445960 20170413094041 268 1/25',
         '"CG1080I50"  STILL  6159792 20170413094041 0 0/1']
TEMPLATES = ['"CASPAR_TEXT"  6159792 20170413094041 HTML']


def reply(line):
    """The reply to one command line, as the server writes it."""
    words = line.split()
    verb = words[0].upper() if words else ""
    rest = " ".join(words[1:]).upper()
    if verb == "VERSION":
        return "201 VERSION OK\r\n2.3.3 LTS\r\n"
    if verb == "INFO" and not rest:
        return "200 INFO OK\r\n" + "".join("%d %s PLAYING\r\n" % (n + 1, f)
                                             for n, f in enumerate(FORMATS)) + "\r\n"
    if verb == "INFO":
        return "201 INFO OK\r\n<channel/>\r\n"
    if verb == "CLS":
        return "200 CLS OK\r\n" + "".join(c + "\r\n" for c in CLIPS) + "\r\n"
    if verb == "TLS":
        return "200 TLS OK\r\n" + "".join(t + "\r\n" for t in TEMPLATES) + "\r\n"
    if verb == "DATA" and rest.startswith("LIST"):
        return "200 DATA LIST OK\r\n\r\n"
    if verb == "THUMBNAIL" and rest.startswith("LIST"):
        return "200 THUMBNAIL LIST OK\r\n\r\n"
    if verb == "THUMBNAIL":
        return "404 THUMBNAIL RETRIEVE ERROR\r\n"
    if verb == "MARK":
        # Written by capture.py on its own connection: the time a step starts.
        return "202 MARK OK\r\n"
    return "202 %s OK\r\n" % (verb or "EMPTY")


def serve(conn, log):
    buffer = b""
    with conn:
        while True:
            data = conn.recv(65536)
            if not data:
                return
            buffer += data
            while b"\r\n" in buffer:
                raw, buffer = buffer.split(b"\r\n", 1)
                line = raw.decode("utf-8", "replace")
                with LOCK:
                    log.write("%d\t%s\n" % ((time.monotonic() - START) * 1000, line))
                    log.flush()
                conn.sendall(reply(line).encode("utf-8"))


def main():
    port, path = int(sys.argv[1]), sys.argv[2]
    log = open(path, "w", encoding="utf-8")
    server = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    server.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    server.bind((sys.argv[4] if len(sys.argv) > 4 else "127.0.0.1", port))
    server.listen(4)
    print("listening", flush=True)
    while True:
        conn, _ = server.accept()
        threading.Thread(target=serve, args=(conn, log), daemon=True).start()


if __name__ == "__main__":
    main()

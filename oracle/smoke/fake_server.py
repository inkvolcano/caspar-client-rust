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

With FAKE_SERVER_EMPTY=1 in the environment the server has no clips and no
templates (an empty Library).

Faults (oracle/server_errors): a client line `FAKE <target> <kind>` sets how
the server answers from then on, and is answered `202 FAKE OK` on that
connection. <target> is `play` (every command that is not a listing or a
poll), or a listing/poll verb (`CLS`, `TLS`, `VERSION`, `INFO`, `DATA`,
`THUMBNAIL`, `CINF`). <kind> is a failure code (400, 401, 402, 403, 404, 500,
501, 502: the reply a CasparCG 2.3 server writes for it), `silent` (no reply
at all), `drop` (half a reply, then the connection closes) or `ok` (back to
normal). `FAKE reset` clears every fault.
"""
import os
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
if os.environ.get("FAKE_SERVER_EMPTY") == "1":
    CLIPS, TEMPLATES = [], []


# target -> kind, set by FAKE lines.
FAULTS = {}
POLLS = ("VERSION", "INFO", "CLS", "TLS", "DATA", "THUMBNAIL", "CINF")


def command_name(line):
    """The command's name as a server writes it back in a reply: `CG` and
    `DATA`, `THUMBNAIL` and `INFO` take their sub-command along, as
    AMCPCommandRepository names them (`CG ADD`, `DATA LIST`, ...)."""
    words = line.upper().split()
    if not words:
        return "EMPTY"
    verb = words[0]
    if verb in ("CG", "MIXER") and len(words) > 2:
        return "%s %s" % (verb, words[2]) if verb == "CG" else verb
    if verb in ("DATA", "THUMBNAIL", "INFO") and len(words) > 1 and not words[1][0].isdigit():
        return "%s %s" % (verb, words[1])
    return verb


def failure(code, line):
    """What a CasparCG 2.3 server writes when a command fails with code."""
    name = command_name(line)
    if code == 400:
        return "400 ERROR\r\n%s\r\n" % line
    if code == 500:
        return "500 FAILED\r\n"
    if code in (401, 403, 404):
        return "%d %s ERROR\r\n" % (code, name)
    return "%d %s FAILED\r\n" % (code, name)


def fault_for(line):
    verb = line.split()[0].upper() if line.split() else ""
    if verb in ("MARK", "FAKE"):
        return None
    return FAULTS.get(verb if verb in POLLS else "play")


def reply(line):
    """The reply to one command line, as the server writes it."""
    words = line.split()
    verb = words[0].upper() if words else ""
    rest = " ".join(words[1:]).upper()
    if verb == "FAKE":
        if rest == "RESET":
            FAULTS.clear()
        elif len(words) == 3:
            target = words[1].upper()
            if words[2].lower() == "ok":
                FAULTS.pop(target if target in POLLS else "play", None)
            else:
                FAULTS[target if target in POLLS else "play"] = words[2].lower()
        return "202 FAKE OK\r\n"
    kind = fault_for(line)
    if kind and kind.isdigit():
        return failure(int(kind), line)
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
                kind = fault_for(line)
                if kind == "silent":
                    continue
                answer = reply(line).encode("utf-8")
                if kind == "drop":
                    # Half the reply - for a listing the header and part of
                    # the first entry - then the connection goes.
                    cut = answer.index(b"\r\n") + 2 + 6 if answer.startswith(b"200") else 6
                    conn.sendall(answer[:cut])
                    time.sleep(0.05)
                    conn.shutdown(socket.SHUT_RDWR)
                    return
                conn.sendall(answer)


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

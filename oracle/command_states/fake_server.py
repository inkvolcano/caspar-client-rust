#!/usr/bin/env python3
"""The CasparCG 2.4 server of the Rust operator tests
(crates/caspar-client/tests/e2e/common/fake_server.rs), for the C++ side of
the command matrix: the same replies, the same clips, every line logged.

    fake_server.py PORT LOGFILE
"""
import socket
import sys
import threading

LOCK = threading.Lock()
# common::Clip::movie("AMB", 268), Clip::still("CG1080I50").
CLIPS = [("AMB", "MOVIE", 268), ("CG1080I50", "STILL", 0)]


def answer(command):
    if command in ("VERSION SERVER", "VERSION"):
        return "201 VERSION OK\r\n2.4.3 Stable\r\n"
    if command == "INFO":
        return "200 INFO OK\r\n1 1080i5000 PLAYING\r\n2 1080i5000 PLAYING\r\n\r\n"
    if command == "CLS":
        return "200 CLS OK\r\n" + "".join(
            '"%s"  %s  6445960 20260101120000 %d 1/25\r\n' % c for c in CLIPS) + "\r\n"
    if command == "TLS":
        return "200 TLS OK\r\n\r\n"
    if command == "DATA LIST":
        return "200 DATA LIST OK\r\n\r\n"
    if command == "THUMBNAIL LIST":
        return "200 THUMBNAIL LIST OK\r\n\r\n"
    verb = command.split()[0] if command.split() else ""
    return "202 %s OK\r\n" % verb


def serve(conn, log):
    buffer = b""
    with conn:
        while True:
            data = conn.recv(65536)
            if not data:
                return
            buffer += data
            while b"\n" in buffer:
                raw, buffer = buffer.split(b"\n", 1)
                line = raw.rstrip(b"\r").decode("utf-8", "replace")
                with LOCK:
                    log.write(line + "\n")
                    log.flush()
                conn.sendall(answer(line).encode("utf-8"))


def main():
    port, path = int(sys.argv[1]), sys.argv[2]
    log = open(path, "w", encoding="utf-8")
    server = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    server.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    server.bind(("127.0.0.1", port))
    server.listen(8)
    print("listening", flush=True)
    while True:
        conn, _ = server.accept()
        threading.Thread(target=serve, args=(conn, log), daemon=True).start()


if __name__ == "__main__":
    main()

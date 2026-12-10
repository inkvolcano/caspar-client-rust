#!/usr/bin/env python3
"""Starts one server per case of cases.txt and prints `name url` per case.

    servers.py cases.txt crates/qtcompat/tests/data/tls

Serves until killed. The Rust tests start the same servers in Rust
(qtcompat::network::testing); this copy is for the Qt probe.
"""
import socket, ssl, struct, sys, threading, time

cases_file, certs = sys.argv[1], sys.argv[2]

def listener():
    s = socket.socket()
    s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    s.bind(("127.0.0.1", 0))
    s.listen(64)
    return s

def read_request(c):
    data = b""
    while b"\r\n\r\n" not in data:
        chunk = c.recv(4096)
        if not chunk:
            break
        data += chunk
    return data.decode("latin-1")

def answer(c, status, headers="", body=b""):
    c.sendall(("HTTP/1.1 %s\r\n%sContent-Length: %d\r\nConnection: close\r\n\r\n"
               % (status, headers, len(body))).encode() + body)

def handle(kind, c):
    try:
        if kind.startswith("tls:") or kind == "redirect":
            name = kind[4:] if kind.startswith("tls:") else "good"
            ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
            key = "untrusted" if name == "untrusted-chain" else name
            ctx.load_cert_chain("%s/%s.crt" % (certs, name), "%s/%s.key" % (certs, key))
            c = ctx.wrap_socket(c, server_side=True)
            path = read_request(c).split(" ")[1]
            if kind == "redirect" and path == "/insecure":
                answer(c, "302 Found", "Location: http://localhost:9/\r\n")
            elif kind == "redirect" and path == "/no-location":
                answer(c, "302 Found")
            elif kind == "redirect" and path == "/ftp":
                answer(c, "302 Found", "Location: ftp://localhost/x\r\n")
            elif kind == "redirect" and path.startswith("/n") and int(path[2:]) > 0:
                answer(c, "302 Found", "Location: /n%d\r\n" % (int(path[2:]) - 1))
            else:
                answer(c, "200 OK", "", b"ok")
        elif kind == "close":
            c.recv(4096)
        elif kind == "reset":
            c.recv(4096)
            c.setsockopt(socket.SOL_SOCKET, socket.SO_LINGER, struct.pack("ii", 1, 0))
        elif kind == "not-http":
            read_request(c)
            c.sendall(b"NOT HTTP AT ALL\r\n\r\n")
        elif kind == "short-body":
            read_request(c)
            c.sendall(b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\nabc")
        elif kind == "plain-http":
            c.recv(4096)
            answer(c, "400 Bad Request")
    except Exception:
        pass
    finally:
        c.close()

def serve(kind, s):
    while True:
        c, _ = s.accept()
        threading.Thread(target=handle, args=(kind, c), daemon=True).start()

for line in open(cases_file):
    if not line.strip() or line.startswith("#"):
        continue
    name, kind, url = line.rstrip("\n").split("\t")
    s = listener()
    port = s.getsockname()[1]
    if kind == "none":
        s.close()
    else:
        threading.Thread(target=serve, args=(kind, s), daemon=True).start()
    print(name, url.replace("{port}", str(port)), flush=True)
print("ready", flush=True)
while True:
    time.sleep(3600)

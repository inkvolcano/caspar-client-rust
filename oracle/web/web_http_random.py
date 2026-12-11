#!/usr/bin/env python3
"""Random (seeded) scenarios for the caspar-web differential check (item 178).

Writes a scenario file in the format of tests/data/http_scenarios.txt:

    R <path> <hex response>                 what the local server answers
    S <name> <method> <hex url> [<hex key> <hex value>]...
    N                                       a new HttpRequest from here on

The routes are random responses (status lines, Content-Length, chunked with
extensions and trailers, close-delimited, HTTP/1.0, gzip/deflate, empty
bodies, invalid UTF-8, redirects of every kind, Basic authentication) and the
requests are random URLs (host spellings that reach the server, IDNA and
IPv6 hosts that do not, credentials in the URL, odd paths, typed queries,
fragments) with random query items, as GET or POST.

    python3 oracle/web/web_http_random.py [count] [seed] > scenarios.txt

`oracle/web/build.sh` runs the original against the default (1,500 cases,
seed 178) and writes the golden file crates/caspar-web/tests/differential.rs
replays. Larger runs: see oracle/web/README.md.

Nothing generated may hold four ASCII digits in a row, because both sides
write the server's port back as PORT and a run of digits could match it.
"""
import gzip
import random
import re
import sys
import os
import zlib

COUNT = int(sys.argv[1]) if len(sys.argv) > 1 else 1500
SEED = int(sys.argv[2]) if len(sys.argv) > 2 else 178
rng = random.Random(SEED)
# WEB_RANDOM_NOAUTH=1 leaves out credentials and authentication (for bisecting)
NOAUTH = os.environ.get("WEB_RANDOM_NOAUTH") == "1"
# WEB_RANDOM_AUTH=1 makes credentials and 401 routes common (mutation testing,
# item 363: the default mix rarely reuses cached credentials across channels)
AUTH = os.environ.get("WEB_RANDOM_AUTH") == "1" and not NOAUTH

# A new HttpRequest (a new QNetworkAccessManager) every BLOCK requests, so
# what one request leaves behind (connections, credentials) reaches the next
# ones of its block only
BLOCK = 25
DIGITS = re.compile(rb"[0-9]{4}")


def ok(b):
    return not DIGITS.search(b) and b"PORT" not in b


# ---------------------------------------------------------------- text pools

TEXT = ([chr(c) for c in range(0x20, 0x7f) if not chr(c).isdigit()] * 2 + list("0123")
        + ["ä", "ü", "é", "€", "中", "\U0001F600", " ", "\u0080", "\t"]
        + ["%41", "%2F", "%25", "%3a", "%C3%BC", "%zz", "%", "%00", "%80", "%ED%A0%80", "+", "&", "=", "#",
           "?", "/", ";", "..", "."])
SAFE = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOQRSUVWXYZ-_.~"  # no P/T: never spells PORT


def text(maxlen, pool=TEXT):
    while True:
        s = "".join(rng.choice(pool) for _ in range(rng.randint(0, maxlen)))
        if ok(s.encode()):
            return s


def word(lo=1, hi=8):
    return "".join(rng.choice("abcdefghijklmnopqrsuvwxyz") for _ in range(rng.randint(lo, hi)))


# ---------------------------------------------------------------- hosts

# Spellings Qt and the port both resolve to the server (127.0.0.1)
LOCAL_HOSTS = ["127.0.0.1", "127.1", "127.0.1", "0x7f.1", "0x7F.0.0.1", "0177.0.0.1", "127.0.0.01",
               "localhost", "LOCALHOST", "LocalHost", "localhost.", "%6c%6f%63%61%6c%68%6f%73%74",
               "ｌｏｃａｌｈｏｓｔ",  # fullwidth "localhost"
               "ℓocalhost", "LOCALHOST", "127。0。0。1", "127．0．0．1"]
# Spellings that reach nothing: IDNA names (.invalid never resolves), IPv6
# (the server listens on IPv4 only), bad hosts
DEAD_HOSTS = ["bücher.invalid", "BÜCHER.invalid", "xn--bcher-kva.invalid", "中文.invalid",
              "straße.invalid", "αβγ.invalid", "\U0001F600.invalid", "xn--.invalid",
              "a..b.invalid", "-x-.invalid", "x_y.invalid", "[::1]", "[::]", "[0:0::1]", "[::1%25lo]",
              "[fe80::1%25eth0]", "[v1.x]", "ho st", "[::1", "h%zz", "%31%32%37.0.0.1"]


def host():
    r = rng.random()
    if r < 0.75:
        return rng.choice(LOCAL_HOSTS[:7]) if rng.random() < 0.5 else rng.choice(LOCAL_HOSTS)
    return rng.choice(DEAD_HOSTS)


def userinfo():
    r = rng.random()
    if r < (0.25 if AUTH else 0.7) or NOAUTH:
        return ""
    users = ["user", "u", "", "us er", "üser", "a%40b", "a@b", "x:y", "%zz", "UPPER"]
    pws = [None, "", "pw", "p:w", "p@w", "p%3Aw", "été", "s e c", "#"]
    u, p = rng.choice(users), rng.choice(pws)
    return u + ("" if p is None else ":" + p) + "@"


# ---------------------------------------------------------------- routes

ROUTES = []  # paths that answer something other than 404


def status_line(code, version="HTTP/1.1"):
    reasons = {200: "OK", 201: "Created", 204: "No Content", 301: "Moved", 302: "Found", 303: "See Other",
               307: "Temporary", 308: "Permanent", 304: "Not Modified", 401: "Unauthorized", 404: "Not Found",
               500: "Internal Server Error"}
    r = rng.random()
    reason = reasons.get(code, "Whatever") if r < 0.8 else rng.choice(["", "x y z", "é".encode().decode(), "OK"])
    sep = " " if (reason or rng.random() < 0.5) else ""
    return f"{version} {code}{sep}{reason}".encode("utf-8")


def body_bytes():
    kind = rng.choice(["ascii", "ascii", "utf8", "invalid", "bom", "nul", "empty", "large", "json"])
    if kind == "ascii":
        b = word(0, 40).encode()
    elif kind == "utf8":
        b = text(30).encode()
    elif kind == "invalid":
        b = bytes(rng.choice([0x61, 0x62, 0xc3, 0xa4, 0xff, 0xfe, 0xe2, 0x82, 0xf0, 0x9f, 0x80, 0xed, 0xa0, 0xc0])
                  for _ in range(rng.randint(1, 20)))
    elif kind == "bom":
        b = b"\xef\xbb\xbf" + word(0, 10).encode()
    elif kind == "nul":
        b = word(0, 5).encode() + b"\x00" + word(0, 5).encode()
    elif kind == "empty":
        b = b""
    elif kind == "large":
        b = (word(5, 20) + " ").encode() * rng.randint(500, 3000)
    else:
        b = ('{"state":"%s","list":[true,false,null]}' % word()).encode()
    return b if ok(b) else b"fallback"


def encode_body(b):
    enc = rng.choice([None, None, None, "gzip", "deflate", "rawdeflate", "identity", "GZIP"])
    if enc in ("gzip", "GZIP"):
        return gzip.compress(b, mtime=0), enc
    if enc == "deflate":
        return zlib.compress(b), enc
    if enc == "rawdeflate":
        c = zlib.compressobj(wbits=-15)
        return c.compress(b) + c.flush(), "deflate"
    return b, enc


def chunked(b):
    out = b""
    i = 0
    while i < len(b):
        n = rng.randint(1, max(1, min(len(b) - i, rng.choice([1, 3, 16, 100, 5000]))))
        size = format(n, rng.choice(["x", "X"]))
        if rng.random() < 0.1:
            size = "0" + size
        ext = rng.choice(["", "", "", ";a=b", "; x", ';n="v"'])
        out += f"{size}{ext}\r\n".encode() + b[i:i + n] + b"\r\n"
        i += n
    out += b"0" + rng.choice([b"", b";end"]) + b"\r\n"
    if rng.random() < 0.3:
        out += b"X-Trailer: " + word().encode() + b"\r\n"
    return out + b"\r\n"


def extra_headers():
    h = []
    for _ in range(rng.randint(0, 3)):
        h.append(rng.choice([b"Server: test", b"Content-Type: text/plain; charset=" + rng.choice([b"utf-8", b"iso-8859-1", b"x"]),
                             b"Cache-Control: no-cache", b"X-Empty:", b"X-Spaces:    padded   ",
                             b"x-lower: " + word().encode(), b"Vary: Accept-Encoding"]))
    return h


def plain_route():
    code = rng.choice([200, 200, 200, 201, 202, 203, 299, 400, 403, 404, 410, 418, 500, 502, 503, 599])
    body, enc = encode_body(body_bytes())
    framing = rng.choice(["length", "length", "length-lower", "chunked", "chunked", "close", "http10", "http10-length"])
    head = [status_line(code, "HTTP/1.0" if framing.startswith("http10") else "HTTP/1.1")] + extra_headers()
    if enc:
        head.append(b"Content-Encoding: " + enc.encode())
    if framing == "length":
        head.append(b"Content-Length: " + str(len(body)).encode())
    elif framing == "length-lower":
        head.append(b"content-length: " + str(len(body)).encode())
    elif framing == "http10-length":
        head.append(b"Content-Length: " + str(len(body)).encode())
    elif framing == "close":
        head.append(b"Connection: close")
    if framing == "chunked":
        head.append(rng.choice([b"Transfer-Encoding: chunked", b"transfer-encoding: Chunked"]))
        body = chunked(body)
    resp = b"\r\n".join(head) + b"\r\n\r\n" + body
    if rng.random() < 0.08 and framing not in ("close", "http10", "http10-length"):
        resp = b"HTTP/1.1 100 Continue\r\n\r\n" + resp
    return resp


def empty_route():
    kind = rng.choice(["204", "304", "cl0", "chunk0", "close0", "http10-0", "205"])
    if kind == "204":
        return status_line(204) + b"\r\n\r\n"
    if kind == "205":
        return status_line(205) + b"\r\nContent-Length: 0\r\n\r\n"
    if kind == "304":
        return status_line(304) + b"\r\nETag: \"x\"\r\n\r\n"
    if kind == "cl0":
        return status_line(rng.choice([200, 404, 500])) + b"\r\nContent-Length: 0\r\n\r\n"
    if kind == "chunk0":
        return status_line(200) + b"\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n"
    if kind == "close0":
        return status_line(200) + b"\r\nConnection: close\r\n\r\n"
    return status_line(200, "HTTP/1.0") + b"\r\n\r\n"


def location():
    target = rng.choice(ROUTES) if ROUTES and rng.random() < 0.7 else "/" + word()
    rel = target.lstrip("/")
    r = rng.choice(["abs-path", "abs-path", "rel", "dotdot", "query", "frag", "netpath", "absolute", "absolute",
                    "creds", "upper", "dead", "ftp", "space", "unicode", "empty", "pct", "tab", "backslash"])
    if r == "abs-path":
        return target + rng.choice(["", "?from=r", "?a=b&c", "#f"])
    if r == "rel":
        return rel
    if r == "dotdot":
        return "x/../" + rel
    # never back to the same URL: redirect loops are the fixed scenario
    # "loop" in tests/data/http_scenarios.txt
    if r == "query":
        return target + "?q=" + word()
    if r == "frag":
        return target + "#" + word()
    if r == "netpath":
        return "//127.0.0.1:PORT" + target
    if r == "absolute":
        return "http://" + rng.choice(LOCAL_HOSTS[:10]) + ":PORT" + target
    if r == "creds" and not NOAUTH:
        return "http://" + rng.choice(["u:p@", "u@", ":p@", "us%20er:p%40w@"]) + "127.0.0.1:PORT" + rng.choice(["/auth", target])
    if r == "upper":
        return "HTTP://LOCALHOST:PORT" + target
    if r == "dead":
        return "http://" + rng.choice(DEAD_HOSTS[:6]) + target
    if r == "ftp":
        return "ftp://127.0.0.1/x"
    if r == "space":
        return target + " x"
    if r == "unicode":
        return target + "/ä中"
    if r == "empty":
        return ""
    if r == "pct":
        return target + "%2Fx%zz"
    if r == "tab":
        return target + "\tx"
    return "\\" + rel


def redirect_route():
    code = rng.choice([301, 302, 303, 307, 308, 300, 305])
    loc = location()
    head = [status_line(code)]
    if loc != "" or rng.random() < 0.5:
        head.append(b"Location: " + loc.encode("utf-8"))
    body = word(0, 6).encode()
    head.append(b"Content-Length: " + str(len(body)).encode())
    return b"\r\n".join(head) + b"\r\n\r\n" + body


def make_routes(n):
    out = []
    # plain and empty first so redirects can point at them
    for i in range(n):
        path = f"/d{word(1, 3)}{i % 10}"
        while path in ROUTES:
            path += "x"
        kind = rng.random()
        if kind < 0.45:
            resp = plain_route()
        elif kind < 0.6:
            resp = empty_route()
        elif kind < (0.85 if AUTH else 0.65) and not NOAUTH:
            resp = b"AUTH"
        else:
            resp = redirect_route()
        ROUTES.append(path)
        out.append((path, resp))
    # route paths that need encoding in a URL
    for raw, path in [("/sp ace", "/sp%20ace"), ("/ä", "/%C3%A4"), ("/a%2fb", "/a%2fb")]:
        out.append((path, plain_route()))
    return out


# ---------------------------------------------------------------- requests

def path():
    r = rng.random()
    if r < 0.6:
        p = rng.choice(ROUTES)
    elif r < 0.7:
        p = rng.choice(["/sp ace", "/ä", "/a%2fb", "/x/../" + rng.choice(ROUTES).lstrip("/"),
                        "/./" + rng.choice(ROUTES).lstrip("/")])
    elif r < 0.75:
        p = rng.choice(["", "/"])
    else:
        p = "/" + "/".join(text(8) .replace("?", "").replace("#", "") for _ in range(rng.randint(1, 3)))
    return p


def url():
    scheme = rng.choice(["http", "http", "http", "HTTP", "Http"])
    h = host()
    port = rng.choice([":PORT", ":PORT", ":PORT", ":0PORT"]) if not h.startswith("[") or h.endswith("]") else ""
    u = f"{scheme}://{userinfo()}{h}{port}{path()}"
    if rng.random() < 0.2:
        u += "?" + text(12).replace("#", "")
    if rng.random() < 0.1:
        u += "#" + text(6)
    return u


def query_items():
    items = []
    for _ in range(rng.choice([0, 0, 1, 2, 3, 5])):
        items.append((text(8), text(12)))
    return items


def hx(s):
    return s.encode("utf-8").hex()


def main():
    routes = make_routes(max(40, COUNT // 15))
    print("# Generated by oracle/web/web_http_random.py %d %d: do not edit." % (COUNT, SEED))
    for path_, resp in routes:
        print(f"R\t{path_}\t{resp.hex()}")
    for i in range(COUNT):
        if i % BLOCK == 0 and i:
            print("N")
        method = "POST" if rng.random() < 0.35 else "GET"
        fields = ["S", f"r{i + 1}", method, hx(url())]
        for k, v in query_items():
            fields += [hx(k), hx(v)]
        print("\t".join(fields))


main()

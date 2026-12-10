#!/usr/bin/env python3
"""Writes the corpus web_url_oracle reads: hand-picked URLs and query items
that rundown HTTP GET/POST items use, plus seeded random ones that exercise
every character class QUrl treats differently.

    python3 web_url_corpus.py [count] [seed] > corpus.txt
"""
import random
import sys

HAND = [
    "http://example.com/api", "HTTP://Example.COM:80/a b/c?x=1#frag", "http://host/path?existing=1",
    "example.com/x", "http://user:pa ss@host:8080/p%41th/\u00e4", "http://[::1]:9000/x",
    "http://host/a/../b", "http://192.168.1.10/trigger", "https://h/\u00fc?q=\u00fc", "http://h/%zz",
    "", "http://h:abc/", "localhost:8080/x", "http://127.1/", "http://0x7f.0.0.1:81/",
    "http://010.0.0.1/", "http://[::ffff:1.2.3.4]/", "http://[2001:DB8::1%25eth0]/",
    "http://b\u00fccher.de/", "http://B\u00dcCHER.example/", "http://xn--bcher-kva.de/",
    "http://my_host.local:8000/a//b/./c/../d", "http://h/a/./", "http://h/..", "http://h?x", "http://h#f",
    "http://@h/", "http://u@h/", "http://:p@h/", "http://a@b@c/", "http://h:65535/", "http://h:65536/",
    "http://h:/", "http:///x", "http:x", "//h/x", "/x", "x:y", "1http://h/", "http://[v1.x]/",
    "http://%31%32%37.0.0.1/", "http://h%41st/", "http://h%zz/", "http:// 1.2.3.4/", "http://ho st/",
    "http://h/%2e%2E/x", "http://h/a?b?c#d#e", "http://10.0.0.5:8088/api/?Function=Cut&Input=1",
    "http://h/\u20ac/\U0001F600", "http://h/%C3%BC%e2%82%ac%F0%9F%98%80", "http://h/%C0%80%ff",
    "file:///C:/x.txt", "https://hooks.example.net/trigger/abc-123",
]
HAND_QUERIES = [
    [], [("a", "1")], [("name", "Hello World"), ("x", "a&b=c+d%e")], [("\u00fc", "\u00e9/?#[]@!$'()*,;:")],
    [("", "")], [("k", "")], [("a b", "~-._")], [("k", "%41")], [("k", "%zz%41")], [("k", "\u20ac\U0001F600")],
    [("k", "%C3%BC")], [("k", "\t\n\x7f")], [("k", '"<>\\^`{|}')], [("=&", "#")],
]
ALPHABET = (
    [chr(c) for c in range(0x20, 0x7f)] * 3 + ["\t", "\n", "\x00", "\x7f", "\u00e4", "\u00fc", "\u20ac",
    "\U0001F600", "\u00a0", "\ufffe", "\u0080"] + ["%41", "%2F", "%25", "%3a", "%C3%BC", "%E2%82%AC", "%zz", "%",
    "%4", "%00", "%7F", "%80", "%C0%AF", "%ED%A0%80", "%EF%BF%BE", "://", "//", "/./", "/../", "@", ":", "[", "]",
    "?", "#", "."]
)

def rand_text(rng, maxlen):
    return "".join(rng.choice(ALPHABET) for _ in range(rng.randint(0, maxlen)))

def rand_url(rng):
    scheme = rng.choice(["http://", "https://", "HTTP://", "", "ftp://", "x:", "http:"])
    host = rng.choice(["h", "Example.com", "10.0.0.1", "127.1", "[::1]", "my_host", rand_text(rng, 6)])
    if rng.random() < 0.2:
        host = rand_text(rng, 4) + "@" + host
    if rng.random() < 0.3:
        host += ":" + rng.choice(["80", "8080", "", "x", "99999", rand_text(rng, 3)])
    path = "/" + rand_text(rng, 12) if rng.random() < 0.9 else ""
    tail = ""
    if rng.random() < 0.3:
        tail += "?" + rand_text(rng, 6)
    if rng.random() < 0.3:
        tail += "#" + rand_text(rng, 6)
    return scheme + host + path + tail

def h(s):
    return s.encode("utf-8", "surrogatepass").hex()

def main():
    count = int(sys.argv[1]) if len(sys.argv) > 1 else 1500
    seed = int(sys.argv[2]) if len(sys.argv) > 2 else 20261210
    rng = random.Random(seed)
    lines = []
    for url in HAND:
        for q in HAND_QUERIES[:4] if len(url) % 2 else HAND_QUERIES:
            lines.append("\t".join(["q", h(url)] + [h(x) for kv in q for x in kv]))
    for _ in range(count):
        q = [(rand_text(rng, 5), rand_text(rng, 8)) for _ in range(rng.randint(0, 3))]
        lines.append("\t".join(["q", h(rand_url(rng))] + [h(x) for kv in q for x in kv]))
    bases = ["http://a/b/c/d;p?q", "https://h:8443/x/y/", "http://h", "http://u:p@h/a?b#c"]
    locations = ["g", "./g", "g/", "/g", "//g", "?y", "g?y", "#s", "g#s", ";x", "", ".", "./", "..", "../",
                 "../g", "../..", "../../", "../../g", "../../../g", "/./g", "/../g", "g.", ".g", "g..", "..g",
                 "./../g", "./g/.", "g/./h", "g/../h", "g;x=1/./y", "g;x=1/../y", "http:g", "https://other/",
                 "http://h/%7Euser", "/a b", "/\u00fc", "ftp://x/", "%zz", "//[::1]:8/p"]
    for b in bases:
        for loc in locations:
            lines.append("\t".join(["r", h(b), h(loc)]))
    for _ in range(count // 5):
        lines.append("\t".join(["r", h(rng.choice(bases)), h(rand_text(rng, 10))]))
    sys.stdout.write("\n".join(lines) + "\n")

main()

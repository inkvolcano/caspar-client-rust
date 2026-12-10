#!/usr/bin/env python3
"""A scripted CasparCG server for the venue acceptance run.

It speaks enough AMCP for a client to connect, fill its Library and play:
VERSION, INFO, CLS, TLS, DATA LIST and THUMBNAIL LIST get canned answers in
the server's own format, and every other command gets "202 <COMMAND> OK".
While a movie plays it also sends the layer's OSC (framerate, file/time,
file/clip, file/name) to the client's OSC monitor port ten times a second,
the way a 2.3 server does, so that Auto Play and the progress bars see
clips end. Every line a client sends is written to the log as one JSON
object per line:

    {"t": 1234, "wall": 1765375323.123456, "conn": 1, "line": "PLAY 1-10 \\"AMB\\" ..."}

where t is milliseconds since the server started and wall the clock time
(logdiff.py uses it to put each client log line in its step). The log is the AMCP stream
that tools/acceptance/run.py compares between the C++ and the Rust client.

    fake_caspar.py --port 5250 --log amcp.jsonl
"""

import argparse
import json
import re
import socket
import socketserver
import struct
import threading
import time

MEDIA = [
    '"AMB" MOVIE 6445960 20240101120000 268 1/25',
    '"CG1080I50" MOVIE 6159792 20240101120000 264 1/25',
    '"GO1080P25" MOVIE 16694084 20240101120000 445 1/25',
    '"LOGO" STILL 1184522 20240101120000 0 0/1',
    '"BUMPERS/OPEN" MOVIE 2457600 20240101120000 125 1/25',
]
TEMPLATES = [
    '"LOWER-THIRD" 3842 20240101120000',
    '"CLOCK" 2210 20240101120000',
]
INFO = ['1 1080i5000 PLAYING', '2 1080i5000 PLAYING']

FRAMES = {}
for _entry in MEDIA:
    _m = re.match(r'"([^"]+)" (\w+) \d+ \d+ (\d+) (\d+)/(\d+)', _entry)
    if _m and _m.group(2) == 'MOVIE':
        FRAMES[_m.group(1)] = int(_m.group(3)) * int(_m.group(4)) / int(_m.group(5))

START = time.monotonic()
LOCK = threading.Lock()
CONNECTIONS = [0]


def answer(line):
    """The server's reply to one command line, CRLF-terminated."""
    words = line.strip().split()
    if not words:
        return ''
    head = words[0].upper()
    rest = ' '.join(w.upper() for w in words[1:2])
    if head == 'VERSION':
        what = rest or 'SERVER'
        value = {'SERVER': '2.3.3.0 0b6b0aa', 'FLASH': '11.8.800.94', 'TEMPLATEHOST': 'n/a'}.get(what, '2.3.3')
        return '201 VERSION OK\r\n%s\r\n' % value
    if head == 'INFO' and len(words) == 1:
        return '200 INFO OK\r\n' + ''.join(i + '\r\n' for i in INFO) + '\r\n'
    if head == 'CLS':
        return '200 CLS OK\r\n' + ''.join(m + '\r\n' for m in MEDIA) + '\r\n'
    if head == 'TLS':
        return '200 TLS OK\r\n' + ''.join(t + '\r\n' for t in TEMPLATES) + '\r\n'
    if head == 'DATA' and rest == 'LIST':
        return '200 DATA LIST OK\r\n\r\n'
    if head == 'THUMBNAIL' and rest == 'LIST':
        return '200 THUMBNAIL LIST OK\r\n\r\n'
    if head == 'THUMBNAIL':
        return '404 THUMBNAIL RETRIEVE ERROR\r\n'
    return '202 %s OK\r\n' % head


def osc_string(text):
    data = text.encode('utf-8') + b'\0'
    return data + b'\0' * (-len(data) % 4)


def osc_message(address, *args):
    tags = ','
    body = b''
    for arg in args:
        if isinstance(arg, float):
            tags += 'f'
            body += struct.pack('>f', arg)
        elif isinstance(arg, int):
            tags += 'i'
            body += struct.pack('>i', arg)
        else:
            tags += 's'
            body += osc_string(arg)
    return osc_string(address) + osc_string(tags) + body


class Layers:
    """The movies playing on the server's layers, as far as OSC needs them."""

    PLAY = re.compile(r'^(PLAY|LOADBG|LOAD)\s+(\d+)-(\d+)(?:\s+"([^"]+)")?', re.I)
    STOP = re.compile(r'^(STOP|CLEAR)\s+(\d+)(?:-(\d+))?\s*$', re.I)

    def __init__(self, osc_port):
        self.lock = threading.Lock()
        self.playing = {}
        self.background = {}
        self.osc = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        self.target = ('127.0.0.1', osc_port)
        if osc_port:
            threading.Thread(target=self.tick, daemon=True).start()

    def command(self, line):
        now = time.monotonic()
        with self.lock:
            m = self.PLAY.match(line)
            if m:
                verb, key, name = m.group(1).upper(), (int(m.group(2)), int(m.group(3))), m.group(4)
                if verb == 'PLAY':
                    clip = name.upper() if name else self.background.pop(key, None)
                    if clip in FRAMES:
                        self.playing[key] = (clip, now)
                    elif name:
                        self.playing.pop(key, None)
                elif name and name.upper() in FRAMES:
                    self.background[key] = name.upper()
                return
            m = self.STOP.match(line)
            if m:
                channel = int(m.group(2))
                for key in list(self.playing):
                    if key[0] == channel and (m.group(3) is None or key[1] == int(m.group(3))):
                        del self.playing[key]

    def tick(self):
        while True:
            time.sleep(0.1)
            now = time.monotonic()
            with self.lock:
                playing = dict(self.playing)
            for (channel, layer), (clip, started) in playing.items():
                total = FRAMES[clip]
                elapsed = min(now - started, total)
                base = '/channel/%d/stage/layer/%d/foreground/' % (channel, layer)
                for packet in (osc_message('/channel/%d/framerate' % channel, 25.0, 1.0),
                               osc_message(base + 'file/time', float(elapsed), float(total)),
                               osc_message(base + 'file/clip', 0.0, float(total)),
                               osc_message(base + 'file/name', clip.lower() + '.mov'),
                               osc_message(base + 'paused', 0)):
                    try:
                        self.osc.sendto(packet, self.target)
                    except OSError:
                        pass


class Handler(socketserver.StreamRequestHandler):
    def handle(self):
        with LOCK:
            CONNECTIONS[0] += 1
            conn = CONNECTIONS[0]
        self.server.record({'conn': conn, 'event': 'connect'})
        self.request.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
        for raw in self.rfile:
            line = raw.decode('utf-8', 'replace').rstrip('\r\n')
            self.server.record({'conn': conn, 'line': line})
            refused = self.server.refusal(line)
            if refused is None:
                self.server.layers.command(line)
            reply = refused or answer(line)
            if reply:
                try:
                    self.wfile.write(reply.encode('utf-8'))
                except OSError:
                    break
        self.server.record({'conn': conn, 'event': 'disconnect'})


class Server(socketserver.ThreadingTCPServer):
    allow_reuse_address = True
    daemon_threads = True

    def __init__(self, port, log, osc_port=6250):
        super().__init__(('127.0.0.1', port), Handler)
        self.log = open(log, 'a', buffering=1, encoding='utf-8')
        self.layers = Layers(osc_port)
        # Commands refused on purpose: {'PLAY': 404}; set by run.py's `fault`.
        self.faults = {}

    def refusal(self, line):
        """The failure reply for a command a `fault` refuses, else None.
        The text is the server's own: `<code> <COMMAND> FAILED` (2.3) for
        4xx, `<code> <COMMAND> ERROR` for 5xx."""
        words = line.strip().split()
        code = self.faults.get(words[0].upper()) if words else None
        if code is None:
            return None
        return '%d %s %s\r\n' % (code, words[0].upper(), 'FAILED' if code < 500 else 'ERROR')

    def record(self, entry):
        entry = dict(t=int((time.monotonic() - START) * 1000), wall=round(time.time(), 6), **entry)
        with LOCK:
            self.log.write(json.dumps(entry) + '\n')


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--port', type=int, default=5250)
    parser.add_argument('--log', required=True)
    parser.add_argument('--osc-port', type=int, default=6250, help='the client\'s OSC monitor port (0: no OSC)')
    args = parser.parse_args()
    server = Server(args.port, args.log, args.osc_port)
    print('ready', flush=True)
    server.serve_forever()


if __name__ == '__main__':
    main()

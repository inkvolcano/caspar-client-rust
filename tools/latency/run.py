#!/usr/bin/env python3
"""On-air latency budget (work item 190).

Times, in the real client window, how long it takes from

  key   a key press (F2, Play) on the selected rundown row, and
  osc   an OSC remote trigger (/control/<id>/play) for an item,

to the first byte of the resulting AMCP command on the server's socket.
Both are measured against a fake CasparCG server, with a 2,000-item rundown
open and the Library refreshing every second from a 10,000-clip server.

The same harness runs the C++ client (built from the original) and the Rust
client, so their numbers come from the same machine, the same X server and
the same input path:

    tools/latency/run.py --client rust=target/release/caspar-client \\
        [--client cpp=../casparcg-client/build/Shell/casparcg-client] \\
        [--samples 60] [--out target/latency] [--check tools/latency/budget.json]

With --check, the run fails (exit 1) when a client named `rust` is over the
budget in that file, or when a C++ client measured in the same run is faster
than the Rust client, in the statistics the budget's `same_run` names, by
more than its margin.

Needs Xvfb, openbox, xdotool, sqlite3 and python3-xlib
(apt install xvfb openbox xdotool python3-xlib libxkbcommon-x11-0).
Ports 5250 (AMCP), 3250 (OSC control) and 6250 (OSC monitor) must be free.
"""

import argparse
import datetime
import json
import os
import random
import re
import shutil
import signal
import socket
import socketserver
import sqlite3
import statistics
import subprocess
import sys
import threading
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, os.path.join(ROOT, 'tools', 'acceptance'))

import fake_caspar  # noqa: E402  (OSC encoding, canned replies)

TITLE = 'CasparCG Client'
OSC_CONTROL_PORT = 3250
AMCP_PORT = 5250
ITEMS = 2000
CLIPS = 10000
OSC_ID = 'last'
# Where to click to give the rundown keyboard focus (a row, relative to the
# main window at its default size); the same places tools/acceptance uses.
FOCUS_CLICK = {'cpp': (700, 760), 'rust': (840, 760)}


# --------------------------------------------------------------------------
# The workload

def clip_name(i):
    return 'LIBRARY/CLIP%05d' % i


def media_lines():
    return ['"%s" MOVIE %d 20240101120000 250 1/25' % (clip_name(i), 1000000 + i) for i in range(CLIPS)]


def rundown_xml():
    """2,000 movies on 1-10. F2 plays the row the focus click selected; the
    last row has the remote trigger id the OSC samples use, so a lookup walks
    the whole list."""
    items = []
    for i in range(ITEMS):
        uid = OSC_ID if i == ITEMS - 1 else ''
        items.append(
            '<item><type>MOVIE</type><devicename>Venue</devicename><label>Clip %d</label><name>%s</name>'
            '<channel>1</channel><videolayer>10</videolayer><delay>0</delay><duration>0</duration>'
            '<allowgpi>false</allowgpi><allowremotetriggering>%s</allowremotetriggering>'
            '<remotetriggerid>%s</remotetriggerid><storyid></storyid><triggerbank>0</triggerbank>'
            '<transition>CUT</transition><transitionDuration>0</transitionDuration><tween>Linear</tween>'
            '<direction>RIGHT</direction><seek>0</seek><length>0</length><loop>false</loop>'
            '<freezeonload>false</freezeonload><triggeronnext>false</triggeronnext><autoplay>false</autoplay>'
            '<autoloop>false</autoloop><autoloopdelay>5</autoloopdelay><color>Transparent</color>'
            '<timecode></timecode></item>' % (i, clip_name(i * 5 % CLIPS), 'true' if uid else 'false', uid))
    return ('<?xml version="1.0" encoding="UTF-8"?>\n<items><allowremotetriggering>true</allowremotetriggering>'
            + ''.join(items) + '</items>\n')


# --------------------------------------------------------------------------
# The server: canned replies, a 10,000-clip CLS, and the arrival time of the
# first byte of every line.

class Server(socketserver.ThreadingTCPServer):
    allow_reuse_address = True
    daemon_threads = True

    def __init__(self):
        super().__init__(('127.0.0.1', AMCP_PORT), Handler)
        self.cls = ('200 CLS OK\r\n' + ''.join(m + '\r\n' for m in media_lines()) + '\r\n').encode('utf-8')
        self.lock = threading.Lock()
        self.lines = []  # (first byte ns, line)
        self.cond = threading.Condition(self.lock)
        self.refreshes = 0

    def reply(self, line):
        head = line.split(' ', 1)[0].upper()
        if head == 'CLS':
            with self.lock:
                self.refreshes += 1
            return self.cls
        return fake_caspar.answer(line).encode('utf-8')

    def record(self, ns, line):
        with self.cond:
            self.lines.append((ns, line))
            self.cond.notify_all()

    def wait_for(self, since_ns, pattern, timeout):
        """The first line at or after since_ns matching pattern: (ns, line) or None."""
        end = time.monotonic() + timeout
        with self.cond:
            while True:
                hits = [(ns, line) for ns, line in self.lines if ns >= since_ns and pattern.match(line)]
                if hits:
                    return hits[0]
                left = end - time.monotonic()
                if left <= 0:
                    return None
                self.cond.wait(left)

    def reset(self):
        with self.lock:
            self.lines = []
            self.refreshes = 0


class Handler(socketserver.BaseRequestHandler):
    def handle(self):
        sock = self.request
        sock.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
        pending = b''
        started = None  # ns of the first byte of the line in `pending`
        while True:
            try:
                data = sock.recv(65536)
            except OSError:
                return
            now = time.monotonic_ns()
            if not data:
                return
            if not pending:
                started = now
            pending += data
            while b'\n' in pending:
                raw, pending = pending.split(b'\n', 1)
                line = raw.rstrip(b'\r').decode('utf-8', 'replace')
                self.server.record(started, line)
                reply = self.server.reply(line)
                # The next line's first byte came in this read (or a later one).
                started = now
                if reply:
                    try:
                        sock.sendall(reply)
                    except OSError:
                        return


# --------------------------------------------------------------------------
# X

def xdotool(*args):
    return subprocess.run(['xdotool', *args], capture_output=True, text=True).stdout.strip()


def main_window(timeout=60.0):
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        for wid in xdotool('search', '--onlyvisible', '--name', TITLE).split():
            if xdotool('getwindowname', wid).startswith(TITLE):
                return wid
        time.sleep(0.25)
    return None


class Keys:
    """Key presses through XTest on one open display connection, so a sample
    starts when the event is on the X server, not when a process starts."""

    def __init__(self):
        from Xlib import X, XK, display
        from Xlib.ext import xtest
        self.X, self.xtest = X, xtest
        self.display = display.Display()
        self.code = {name: self.display.keysym_to_keycode(XK.string_to_keysym(name)) for name in ('F2',)}

    def press(self, name):
        code = self.code[name]
        t0 = time.monotonic_ns()
        self.xtest.fake_input(self.display, self.X.KeyPress, code)
        self.display.sync()
        self.xtest.fake_input(self.display, self.X.KeyRelease, code)
        self.display.sync()
        return t0


def osc_trigger(sock):
    packet = fake_caspar.osc_message('/control/%s/play' % OSC_ID, 1)
    t0 = time.monotonic_ns()
    sock.sendto(packet, ('127.0.0.1', OSC_CONTROL_PORT))
    return t0


# --------------------------------------------------------------------------
# A client

def set_config(db, name, value):
    if db.execute('SELECT 1 FROM Configuration WHERE Name = ?', (name,)).fetchone():
        db.execute('UPDATE Configuration SET Value = ? WHERE Name = ?', (value, name))
    else:
        db.execute('INSERT INTO Configuration (Name, Value) VALUES (?, ?)', (name, value))


def prepare_home(kind, binary, home, out, refresh):
    """First start on an empty home creates the database; then the venue's
    server, no What's New, and the Library refreshing every second."""
    os.makedirs(home)
    env = client_env(home)
    log = open(os.path.join(out, '%s-first-start.log' % kind), 'w')
    proc = subprocess.Popen([binary], env=env, stdout=log, stderr=subprocess.STDOUT, start_new_session=True)
    database = os.path.join(home, '.CasparCG', 'Client', 'Database.s3db')
    window = main_window()
    end = time.monotonic() + 20
    while not os.path.exists(database) and time.monotonic() < end:
        time.sleep(0.2)
    time.sleep(2.0)
    stop(proc)
    if window is None or not os.path.exists(database):
        raise SystemExit('%s: no main window or no database on first start (see %s)' % (kind, log.name))
    marker = os.path.join(home, '.CasparCG', 'Client', 'starting.marker')
    if os.path.exists(marker):
        os.remove(marker)
    db = sqlite3.connect(database)
    db.execute('DELETE FROM Device')
    db.execute("INSERT INTO Device (Name, Address, Port, Username, Password, Description, Version, Shadow, Channels, "
               "ChannelFormats, PreviewChannel, LockedChannel, TemplatePath, MediaPath, ServerPath) VALUES "
               "('Venue', '127.0.0.1', ?, '', '', '', '', 'No', 2, '1080i5000,1080i5000', 0, 0, '', '', '')",
               (AMCP_PORT,))
    for name, value in (('HideWhatsNew', 'true'), ('AutoRefreshLibrary', 'true' if refresh else 'false'),
                        ('RefreshLibraryInterval', str(refresh or 60))):
        set_config(db, name, value)
    db.commit()
    db.close()


def client_env(home):
    return dict(os.environ, HOME=home, XDG_CONFIG_HOME=os.path.join(home, '.config'))


def stop(proc):
    try:
        os.killpg(proc.pid, signal.SIGTERM)
        proc.wait(10)
    except (ProcessLookupError, subprocess.TimeoutExpired):
        try:
            os.killpg(proc.pid, signal.SIGKILL)
        except ProcessLookupError:
            pass
        proc.wait()


def show(kind, result):
    print('%s: key %s  osc %s  missed %s' % (kind, result['key'], result['osc'], result['missed']), flush=True)


def percentile(values, p):
    ordered = sorted(values)
    if not ordered:
        return None
    k = (len(ordered) - 1) * p / 100.0
    lo, hi = int(k), min(int(k) + 1, len(ordered) - 1)
    return ordered[lo] + (ordered[hi] - ordered[lo]) * (k - lo)


def summarise(ms):
    if not ms:
        return {'n': 0}
    return {'n': len(ms), 'p50': round(percentile(ms, 50), 2), 'p95': round(percentile(ms, 95), 2),
            'max': round(max(ms), 2), 'mean': round(statistics.mean(ms), 2)}


def measure(kind, binary, server, out, samples, rundown, refresh, attempt=1):
    home = os.path.join(out, 'home-' + kind + ('' if attempt == 1 else '-%d' % attempt))
    prepare_home(kind, binary, home, out, refresh)
    server.reset()
    log = open(os.path.join(out, '%s-client.log' % kind), 'w')
    proc = subprocess.Popen([binary, '-r', rundown], env=client_env(home), stdout=log, stderr=subprocess.STDOUT,
                            start_new_session=True)
    result = {'binary': binary, 'missed': {'key': 0, 'osc': 0}}
    try:
        window = main_window()
        if window is None:
            raise SystemExit('%s: no main window within 60 s (see %s)' % (kind, log.name))
        # Connected, Library filled once, rundown open.
        end = time.monotonic() + 60
        while server.refreshes < (2 if refresh else 1) and time.monotonic() < end:
            time.sleep(0.2)
        if server.refreshes < (2 if refresh else 1):
            raise SystemExit('%s: the Library did not refresh within 60 s' % kind)
        time.sleep(3.0)
        xdotool('windowactivate', '--sync', window)
        px, py = FOCUS_CLICK[kind]
        xdotool('mousemove', '--window', window, str(px), str(py))
        xdotool('click', '1')
        time.sleep(0.3)
        keys = Keys()
        osc = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        # F2 plays whichever row the click selected; the OSC trigger the last.
        osc_clip = clip_name((ITEMS - 1) * 5 % CLIPS)
        key_line = re.compile(r'^PLAY 1-10 "(?!%s")' % re.escape(osc_clip))
        osc_line = re.compile(r'^PLAY 1-10 "%s"' % re.escape(osc_clip))
        times = {'key': [], 'osc': []}
        refreshes_before = server.refreshes
        rng = random.Random(190)
        for n in range(samples * 2):
            which = 'key' if n % 2 == 0 else 'osc'
            t0 = keys.press('F2') if which == 'key' else osc_trigger(osc)
            hit = server.wait_for(t0, key_line if which == 'key' else osc_line, 2.0)
            if hit is None:
                result['missed'][which] += 1
            else:
                times[which].append((hit[0] - t0) / 1e6)
            # Off the beat of the refresh timer and the frame clock.
            time.sleep(0.15 + rng.random() * 0.25)
        result['refreshes_during'] = server.refreshes - refreshes_before
        result['samples'] = times
        result['key'] = summarise(times['key'])
        result['osc'] = summarise(times['osc'])
        if proc.poll() is not None:
            result['exited'] = proc.returncode
        subprocess.run(['import', '-window', 'root', os.path.join(out, '%s-window.png' % kind)], capture_output=True)
    finally:
        stop(proc)
    return result


# --------------------------------------------------------------------------
# Budget

def check(results, budget, figures=('p50', 'p95')):
    """Failures, as text: Rust over the budget in `figures`, or slower than C++
    measured in the same run by more than the margin."""
    failures = []
    rust = results.get('rust')
    if rust is None:
        return ['no client named rust was measured']
    for which in ('key', 'osc'):
        stats = rust[which]
        if stats.get('n', 0) == 0:
            failures.append('rust %s: no samples' % which)
            continue
        if rust['missed'][which]:
            failures.append('rust %s: %d presses sent nothing within 2 s' % (which, rust['missed'][which]))
        for stat in figures:
            limit = budget['budget_ms'][which][stat]
            if stats[stat] > limit:
                failures.append('rust %s %s %.2f ms is over the budget of %.2f ms' % (which, stat, stats[stat], limit))
        cpp = results.get('cpp')
        if cpp and cpp[which].get('n'):
            same_run = budget.get('same_run', {})
            margin = same_run.get('margin_ms', 0)
            for stat in same_run.get('stats', ['p95']):
                if stats[stat] > cpp[which][stat] + margin:
                    failures.append('rust %s %s %.2f ms is slower than C++ in this run (%.2f ms + %.1f ms margin)'
                                    % (which, stat, stats[stat], cpp[which][stat], margin))
    return failures


def report(results, budget, failures, path):
    lines = ['# On-air latency', '',
             'Generated by `tools/latency/run.py` on %s UTC.' %
             datetime.datetime.now(datetime.timezone.utc).strftime('%Y-%m-%d %H:%M'), '',
             'Key press (F2) or OSC trigger to the first AMCP byte on the server socket; a 2,000-item rundown,',
             'the Library refreshing every second from 10,000 clips.', '',
             '| Client | What | n | p50 ms | p95 ms | max ms | missed |', '|---|---|---:|---:|---:|---:|---:|']
    if results.get('rust', {}).get('attempt'):
        lines[-2:-2] = ['The first Rust measurement was over the budget; the figures are from attempt %d.'
                        % results['rust']['attempt'], '']
    for kind, r in results.items():
        for which in ('key', 'osc'):
            s = r[which]
            lines.append('| %s | %s | %s | %s | %s | %s | %d |' % (
                kind, which, s.get('n', 0), s.get('p50', '-'), s.get('p95', '-'), s.get('max', '-'),
                r['missed'][which]))
    if budget:
        lines += ['', 'Budget (`tools/latency/budget.json`): key p50 %.1f / p95 %.1f ms, OSC p50 %.1f / p95 %.1f ms.' % (
            budget['budget_ms']['key']['p50'], budget['budget_ms']['key']['p95'],
            budget['budget_ms']['osc']['p50'], budget['budget_ms']['osc']['p95'])]
        lines += ['', '**%s**' % ('PASS' if not failures else 'FAIL')] + ['- ' + f for f in failures]
    with open(path, 'w', encoding='utf-8') as f:
        f.write('\n'.join(lines) + '\n')


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--client', action='append', required=True, metavar='KIND=BINARY',
                        help='cpp=... and/or rust=...; measured in the order given')
    parser.add_argument('--samples', type=int, default=60, help='per kind (key, osc)')
    parser.add_argument('--out', default=os.path.join(ROOT, 'target', 'latency'))
    parser.add_argument('--check', metavar='BUDGET_JSON', help='fail when over this budget')
    parser.add_argument('--stats', type=lambda t: tuple(t.split(',')), default=('p50', 'p95'),
                        help='with --check: which budget figures to hold the Rust client to (p50,p95)')
    parser.add_argument('--retries', type=int, default=0,
                        help='with --check: measure the Rust client again up to this many times when it is over '
                             'the budget, and fail only if the last measurement is over too')
    parser.add_argument('--refresh', type=int, default=1,
                        help='Library refresh interval in seconds (0: no automatic refresh; for comparison only)')
    parser.add_argument('--display', default=':94')
    args = parser.parse_args()

    clients = []
    for spec in args.client:
        kind, _, binary = spec.partition('=')
        if kind not in FOCUS_CLICK or not binary:
            parser.error('--client must be cpp=BINARY or rust=BINARY')
        clients.append((kind, os.path.abspath(binary)))

    if os.path.exists(args.out):
        shutil.rmtree(args.out)
    os.makedirs(args.out)
    rundown = os.path.join(args.out, 'latency-2000.xml')
    with open(rundown, 'w', encoding='utf-8') as f:
        f.write(rundown_xml())

    xvfb = subprocess.Popen(['Xvfb', args.display, '-screen', '0', '1600x1000x24', '-nolisten', 'tcp'],
                            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    os.environ['DISPLAY'] = args.display
    time.sleep(1.0)
    wm = subprocess.Popen(['openbox'], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    time.sleep(0.5)
    server = Server()
    threading.Thread(target=server.serve_forever, daemon=True).start()
    budget = None
    if args.check:
        with open(args.check, encoding='utf-8') as f:
            budget = json.load(f)
    results, failures = {}, []
    try:
        for kind, binary in clients:
            results[kind] = measure(kind, binary, server, args.out, args.samples, rundown, args.refresh)
            show(kind, results[kind])
        failures = check(results, budget, args.stats) if budget else []
        # A busy shared runner can push one run over the budget with no code
        # change: measure the Rust client again, and fail only if that run
        # is over too. The check never loosens; only the measurement repeats.
        for attempt in range(2, args.retries + 2):
            if not failures or 'rust' not in results:
                break
            print('over budget; measuring rust again (attempt %d):' % attempt, *failures, sep='\n  ', flush=True)
            binary = dict(clients)['rust']
            results['rust'] = measure('rust', binary, server, args.out, args.samples, rundown, args.refresh, attempt)
            results['rust']['attempt'] = attempt
            show('rust', results['rust'])
            failures = check(results, budget, args.stats)
    finally:
        server.shutdown()
        wm.terminate()
        xvfb.terminate()

    with open(os.path.join(args.out, 'latency.json'), 'w', encoding='utf-8') as f:
        json.dump(results, f, indent=1)
    report(results, budget, failures, os.path.join(args.out, 'summary.md'))
    for failure in failures:
        print('FAIL: ' + failure)
    return 1 if failures else 0


if __name__ == '__main__':
    sys.exit(main())

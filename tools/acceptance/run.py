#!/usr/bin/env python3
"""The venue acceptance run (work item 108): a show day, scripted.

It follows what a venue does on the day it switches:

  night    The C++ client is installed: its first start creates
           ~/.CasparCG/Client/Database.s3db, the venue's server is added, and
           last night's rundown is opened and saved by the C++ client.
  cpp      Reference: the C++ client runs the show day (show-day.txt) on a
           copy of that install.
  rust     The Rust build is installed over the same C++ install (same home,
           same database, same rundown) and runs the same show day.
  putback  The venue goes back: the C++ client starts on the home the Rust
           client left, opens the rundown the Rust client saved, and runs the
           show day once more.

Every client talks to the same fake server (fake_caspar.py), which records
the AMCP it reads; a GPI box on a pty and OSC over UDP drive the rest. The
report compares, step by step, what the Rust client and the Put Back C++
client sent with what the C++ client sent, plus the files they left.

    tools/acceptance/run.py --cpp /path/to/casparcg-client/build/Shell/casparcg-client \\
        --rust target/debug/caspar-client [--out target/acceptance] [--report docs/acceptance.md]

Needs Xvfb, openbox, xdotool, wmctrl and sqlite3 (apt install xvfb openbox
xdotool wmctrl sqlite3 libxkbcommon-x11-0). Ports 5250 (AMCP), 3250 (OSC
control) and 6250 (OSC monitor) must be free.
"""

import argparse
import datetime
import difflib
import hashlib
import json
import os
import pty
import shlex
import shutil
import signal
import socket
import sqlite3
import subprocess
import sys
import termios
import threading
import time
import tty

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, HERE)

import fake_caspar  # noqa: E402
import home_diff  # noqa: E402

TITLE = 'CasparCG Client'
OSC_CONTROL_PORT = 3250
SETTLE_MS = 1200
INSPECTOR_EDIT = '<label>Lower third (guest)</label>'

# What the Rust client needs for each step, named in the report while the
# Rust client fails that step: opening and saving from the window (#121),
# rows played on real commands, not the panel's stand-in (#148, on top of
# #130's playout), and the rundown tree keeping the keyboard (#187).
WIRED_BY = {
    'open': '#121', 'autoplay': '#148', 'group': '#148, #187', 'osc-item': '#148', 'gpi': '#148, #187',
    'hotkey-next': '#148, #187', 'inspector': '#148, #187', 'osc-rundown': '#148, #187', 'load-play': '#148, #187',
    'library': '', 'stop': '#148, #187', 'save': '#121', 'quit': '',
}

# Where to click, relative to the main window, for the steps the keyboard
# can't reach. None: this client has no such place yet; the step says so.
# Template Push's Identify button on screen (the window opens centred on the 1600x1000 screen).
PUSH_IDENTIFY = {'cpp': (896, 474), 'rust': (932, 390)}

PROFILES = {
    'cpp': {'rundown_empty': (700, 760), 'inspector_label': (1345, 835)},
    'rust': {'rundown_empty': (840, 760), 'inspector_label': (1350, 898)},
}


# --------------------------------------------------------------------------
# The script

class Step:
    def __init__(self, ident, title):
        self.id = ident
        self.title = title
        self.actions = []
        self.expect = []


def read_script(path):
    steps = []
    with open(path, encoding='utf-8') as f:
        for number, raw in enumerate(f, 1):
            line = raw.strip()
            if not line or line.startswith('#'):
                continue
            word, _, rest = line.partition(' ')
            if word == 'step':
                parts = shlex.split(rest)
                steps.append(Step(parts[0], ' '.join(parts[1:])))
            elif not steps:
                raise SystemExit('%s:%d: an action before the first step' % (path, number))
            elif word == 'expect':
                steps[-1].expect.append(rest)
            elif word in ('select', 'key', 'gpi', 'osc', 'inspector-label', 'wait', 'save', 'quit',
                          'fault', 'press', 'menu'):
                steps[-1].actions.append((word, rest))
            else:
                raise SystemExit('%s:%d: unknown action %r' % (path, number, word))
    return steps


# --------------------------------------------------------------------------
# The GPI box: the protocol of gpio-client.cpp on a pty

class GpiBox:
    """Answers the client's a?/i?/o? like a box with 8 GPI and 4 GPO ports,
    and pulses a GPI port on request. GPO writes from the client are kept."""

    def __init__(self):
        self.master, slave = pty.openpty()
        self.path = os.ttyname(slave)
        tty.setraw(slave)
        attrs = termios.tcgetattr(slave)
        attrs[4] = attrs[5] = termios.B115200
        termios.tcsetattr(slave, termios.TCSANOW, attrs)
        self.slave = slave  # kept open, so the master never sees a hangup
        self.lock = threading.Lock()
        self.wire = []
        self.seen_hello = threading.Event()
        threading.Thread(target=self.read, daemon=True).start()

    def send(self, two):
        os.write(self.master, two.encode('ascii') + b'\r\n')

    def read(self):
        buffer = b''
        while True:
            try:
                data = os.read(self.master, 64)
            except OSError:
                time.sleep(0.01)
                continue
            if not data:
                time.sleep(0.01)
                continue
            buffer += data
            while b'\n' in buffer:
                frame, buffer = buffer.split(b'\n', 1)
                two = frame.rstrip(b'\r').decode('ascii', 'replace')
                if two == 'a?':
                    self.seen_hello.set()
                    self.send('a!')
                elif two == 'i?':
                    self.send('i8')
                elif two == 'o?':
                    self.send('o4')
                else:
                    with self.lock:
                        self.wire.append(two)

    def pulse(self, port):
        self.send('%d1' % port)
        time.sleep(0.1)
        self.send('%d0' % port)


# --------------------------------------------------------------------------
# X and the clients

def x(*args, check=False):
    return subprocess.run(['xdotool', *args], capture_output=True, text=True, check=check).stdout.strip()


def main_window(timeout=40.0, title=TITLE):
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        for wid in x('search', '--onlyvisible', '--name', title).split():
            name = x('getwindowname', wid)
            if name.startswith(title):
                return wid
        time.sleep(0.25)
    return None


def other_windows(main):
    out = []
    for wid in x('search', '--onlyvisible', '--name', '.').split():
        if wid != main:
            out.append((wid, x('getwindowname', wid)))
    return out


def osc_send(address, value):
    sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    sock.sendto(fake_caspar.osc_message(address, int(value)), ('127.0.0.1', OSC_CONTROL_PORT))
    sock.close()


def configure(database, gpi_path):
    db = sqlite3.connect(database)
    for name, value in (('GpiSerialPort', gpi_path), ('HideWhatsNew', 'true')):
        if db.execute('SELECT 1 FROM Configuration WHERE Name = ?', (name,)).fetchone():
            db.execute('UPDATE Configuration SET Value = ? WHERE Name = ?', (value, name))
        else:
            db.execute('INSERT INTO Configuration (Name, Value) VALUES (?, ?)', (name, value))
    db.commit()
    db.close()


def add_venue_server(database):
    db = sqlite3.connect(database)
    db.execute("INSERT INTO Device (Name, Address, Port, Username, Password, Description, Version, Shadow, Channels, "
               "ChannelFormats, PreviewChannel, LockedChannel, TemplatePath, MediaPath, ServerPath) VALUES "
               "('Venue', '127.0.0.1', 5250, '', '', '', '', 'No', 2, '1080i5000,1080i5000', 0, 0, '', '', '')")
    db.commit()
    db.close()


class Session:
    """One client run: start, steps, quit. Records what happened."""

    def __init__(self, phase, kind, binary, home, rundown, server, box, out):
        self.phase, self.kind, self.binary = phase, kind, binary
        self.home, self.rundown = home, rundown
        self.server, self.box, self.out = server, box, out
        self.profile = PROFILES[kind]
        self.notes = {}
        self.window = None
        self.process = None
        # --surfaces: the status bar, title and tabs (surfaces.py), sampled.
        self.surfaces = None
        self.sampler = None

    def note(self, step, text):
        self.notes.setdefault(step, []).append(text)

    def start(self, args):
        env = client_env(self.home)
        log = open(os.path.join(self.out, '%s-client.log' % self.phase), 'w')
        self.process = subprocess.Popen([self.binary, *args], env=env, stdout=log, stderr=subprocess.STDOUT,
                                        start_new_session=True)
        self.window = main_window()
        if self.window is None:
            return False
        time.sleep(1.0)
        # A modal box at start (What's New, safe start) would eat the script.
        for wid, name in other_windows(self.window):
            if name and not name.startswith(TITLE) and name not in ('openbox',):
                x('windowactivate', '--sync', wid)
                x('key', 'Return')
        self.focus()
        return True

    def focus(self):
        x('windowactivate', '--sync', self.window)

    def click(self, where):
        px, py = where
        x('mousemove', '--window', self.window, str(px), str(py))
        x('click', '1')

    def select(self, step, row):
        self.focus()
        self.click(self.profile['rundown_empty'])
        time.sleep(0.15)
        x('key', 'Home')
        for _ in range(row):
            time.sleep(0.05)
            x('key', 'Down')
        time.sleep(0.2)

    def act(self, step, word, rest):
        if word == 'select':
            self.select(step, int(rest))
        elif word == 'key':
            self.focus()
            for key in rest.split():
                x('key', key)
                time.sleep(0.15)
        elif word == 'gpi':
            self.box.pulse(int(rest))
        elif word == 'osc':
            address, value = rest.split()
            osc_send(address, value)
        elif word == 'inspector-label':
            where = self.profile['inspector_label']
            if where is None:
                self.note(step, 'no Inspector Label field to type into in this client')
                return
            self.focus()
            self.click(where)
            time.sleep(0.15)
            x('key', 'ctrl+a')
            x('type', '--delay', '20', rest)
            x('key', 'Return')
            time.sleep(0.3)
        elif word == 'wait':
            time.sleep(int(rest) / 1000.0)
        elif word == 'save':
            before = file_state(self.rundown)
            self.focus()
            x('key', 'ctrl+s')
            end = time.monotonic() + 5
            while time.monotonic() < end and file_state(self.rundown) == before:
                time.sleep(0.1)
            if file_state(self.rundown) == before:
                self.note(step, 'Ctrl+S did not write %s' % os.path.basename(self.rundown))
        elif word == 'quit':
            self.quit(step)
        elif word == 'fault':
            command, code = rest.split()
            if code == 'off':
                self.server.faults.pop(command.upper(), None)
            else:
                self.server.faults[command.upper()] = int(code)
        elif word in ('press', 'menu'):
            if self.surfaces is None:
                self.note(step, '%s needs --surfaces (AT-SPI)' % word)
                return
            if word == 'press':
                nth, words = 1, rest.split()
                if words[0].isdigit():
                    nth, words = int(words[0]), words[1:]
                done = self.surfaces.press(words[0], ' '.join(words[1:]), nth)
            else:
                title, entry = rest.split(' ', 1)
                done = self.surfaces.menu(title, entry)
            if not done:
                self.note(step, 'nothing to %s: %s' % (word, rest))
            time.sleep(0.3)

    def quit(self, step):
        subprocess.run(['wmctrl', '-i', '-c', self.window], capture_output=True)
        try:
            self.process.wait(15)
        except subprocess.TimeoutExpired:
            boxes = [name for _, name in other_windows(self.window)]
            self.note(step, 'did not quit within 15 s (open windows: %s); killed' % (', '.join(boxes) or 'none'))
            os.killpg(self.process.pid, signal.SIGKILL)
            self.process.wait()

    def screenshot(self, name):
        subprocess.run(['import', '-window', 'root', os.path.join(self.out, '%s-%s.png' % (self.phase, name))],
                       capture_output=True)

    def run(self, steps, args, surfaces=False):
        self.server.record({'phase': self.phase, 'event': 'launch'})
        # The first step's AMCP includes what the client sends on connecting.
        if steps:
            self.server.record({'step': steps[0].id})
        if not self.start(args):
            self.note('open', 'no main window within 40 s')
            return
        if surfaces and steps:
            import surfaces as surfaces_module
            self.surfaces = surfaces_module.Surfaces(self.process.pid, self.window, self.kind)
            self.sampler = surfaces_module.Sampler(self.surfaces, self.home)
            self.sampler.step(steps[0].id)
        for index, step in enumerate(steps):
            if index:
                self.server.record({'step': step.id})
                if self.sampler:
                    self.sampler.step(step.id)
            for word, rest in step.actions:
                if self.process.poll() is not None and word != 'quit':
                    self.note(step.id, 'the client had exited')
                    break
                self.act(step.id, word, rest)
            if step.id != 'quit':
                if not any(word == 'wait' for word, _ in step.actions):
                    time.sleep(SETTLE_MS / 1000.0)
                if self.sampler:
                    self.sampler.end_of_step()
                self.screenshot(step.id)
        if self.sampler:
            self.sampler.stop()
        if self.process.poll() is None:
            self.quit('quit')
        self.server.record({'step': '<end>'})
        if self.sampler:
            with open(os.path.join(self.out, '%s-surfaces.txt' % self.phase), 'w', encoding='utf-8') as f:
                f.write(self.sampler.text())


def file_state(path):
    try:
        st = os.stat(path)
        return (st.st_mtime_ns, st.st_size)
    except FileNotFoundError:
        return None


def sha(path):
    try:
        with open(path, 'rb') as f:
            return hashlib.sha256(f.read()).hexdigest()[:12]
    except FileNotFoundError:
        return None


def client_env(home):
    """The environment a client runs in: its home, and its temp and runtime folders inside that home
    so that the home diff (item 415) sees every temp file it leaves."""
    tmp, runtime = os.path.join(home, '.tmp'), os.path.join(home, '.runtime')
    for path in (tmp, runtime):
        os.makedirs(path, mode=0o700, exist_ok=True)
    return dict(os.environ, HOME=home, XDG_CONFIG_HOME=os.path.join(home, '.config'), TMPDIR=tmp,
                XDG_RUNTIME_DIR=runtime)


def template_push(binary, kind, home, out):
    """Start Template Push on home, press Identify (which saves its settings, as Compare and
    Assignments do: closing doesn't), and close it. Item 415 then diffs the settings it left."""
    if not binary or not os.path.exists(binary):
        return 'no Template Push binary at %s' % binary
    log = open(os.path.join(out, '%s-push.log' % kind), 'w')
    process = subprocess.Popen([binary], env=client_env(home), stdout=log, stderr=subprocess.STDOUT,
                               start_new_session=True)
    window = main_window(title='CasparCG Template Push')
    if window is None:
        os.killpg(process.pid, signal.SIGKILL)
        process.wait()
        return 'no Template Push window within 40 s'
    time.sleep(1.0)
    x('windowactivate', '--sync', window)
    x('mousemove', *map(str, PUSH_IDENTIFY[kind]))
    x('click', '1')
    time.sleep(2.0)
    subprocess.run(['import', '-window', 'root', os.path.join(out, '%s-push.png' % kind)], capture_output=True)
    subprocess.run(['wmctrl', '-i', '-c', window], capture_output=True)
    try:
        process.wait(15)
    except subprocess.TimeoutExpired:
        os.killpg(process.pid, signal.SIGKILL)
        process.wait()
        return 'Template Push did not close within 15 s; killed'
    return None


# --------------------------------------------------------------------------
# What the server heard

def by_step(log_path):
    """{step id: [AMCP lines]} from a server log, plus the connections seen."""
    steps, current = {}, None
    with open(log_path, encoding='utf-8') as f:
        for raw in f:
            entry = json.loads(raw)
            if 'step' in entry:
                current = entry['step']
                steps.setdefault(current, [])
            elif 'line' in entry and current is not None:
                steps[current].append(entry['line'])
            elif 'line' in entry:
                steps.setdefault('<before>', []).append(entry['line'])
    return steps


def compare(reference, other):
    """'same', or a short unified diff."""
    if reference == other:
        return 'same', []
    diff = list(difflib.unified_diff(reference, other, 'C++', 'this run', lineterm='', n=1))[2:]
    return 'differs', diff


def database_facts(path):
    db = sqlite3.connect(path)
    schema = sorted(r[0] for r in db.execute("SELECT sql FROM sqlite_master WHERE sql IS NOT NULL"))
    config = dict(db.execute('SELECT Name, Value FROM Configuration'))
    devices = db.execute('SELECT Name, Address, Port FROM Device ORDER BY Id').fetchall()
    version = config.get('DatabaseVersion')
    db.close()
    return {'schema': schema, 'config': config, 'devices': devices, 'version': version}


# --------------------------------------------------------------------------

def git(*args, cwd):
    try:
        return subprocess.run(['git', *args], cwd=cwd, capture_output=True, text=True).stdout.strip()
    except OSError:
        return ''


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--cpp', required=True, help='the C++ casparcg-client binary')
    parser.add_argument('--rust', required=True, help='the Rust caspar-client binary')
    parser.add_argument('--push-cpp', help='the C++ Template Push binary (default: next to --cpp\'s build)')
    parser.add_argument('--push-rust', help='the Rust caspar-push binary (default: next to --rust)')
    parser.add_argument('--script', default=os.path.join(HERE, 'show-day.txt'))
    parser.add_argument('--out', default=os.path.join(ROOT, 'target', 'acceptance'))
    parser.add_argument('--report', default=None,
                        help='default docs/acceptance.md for show-day.txt, <out>/acceptance.md for other scripts')
    parser.add_argument('--display', default=':93')
    parser.add_argument('--phases', default='cpp,rust,putback',
                        help='which show-day phases run after night (comma separated)')
    parser.add_argument('--surfaces', action='store_true',
                        help='record the status bar, window title and tabs at every step over AT-SPI '
                             '(surfaces.py; run under dbus-run-session -- with_atspi.sh, with python3.12)')
    parser.add_argument('--surfaces-report', default=os.path.join(ROOT, 'docs', 'parity', 'status-show.md'))
    parser.add_argument('--cpp-without-decided-fixes', action='store_true',
                        help='the C++ client was built without oracle/decided_fixes/apply.py: read its '
                             'FROZEN lines (known issue 72) as cleared in the surfaces report')
    args = parser.parse_args()
    args.phases = [p for p in args.phases.split(',') if p]
    if args.report is None:
        default_script = os.path.abspath(args.script) == os.path.join(HERE, 'show-day.txt')
        args.report = os.path.join(ROOT, 'docs', 'acceptance.md') if default_script \
            else os.path.join(args.out, 'acceptance.md')

    if not args.push_cpp:
        build = os.path.dirname(os.path.dirname(os.path.abspath(args.cpp)))
        args.push_cpp = os.path.join(build, 'Push', 'CasparCG Template Push')
    if not args.push_rust:
        args.push_rust = os.path.join(os.path.dirname(os.path.abspath(args.rust)), 'caspar-push')
    steps = read_script(args.script)
    if os.path.exists(args.out):
        shutil.rmtree(args.out)
    os.makedirs(args.out)

    xvfb = subprocess.Popen(['Xvfb', args.display, '-screen', '0', '1600x1000x24', '-nolisten', 'tcp'],
                            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    os.environ['DISPLAY'] = args.display
    time.sleep(1.0)
    wm = subprocess.Popen(['openbox'], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    time.sleep(0.5)

    server = fake_caspar.Server(5250, os.path.join(args.out, 'night-amcp.jsonl'))
    threading.Thread(target=server.serve_forever, daemon=True).start()
    box = GpiBox()

    results = {}
    try:
        results = run_phases(args, steps, server, box)
    finally:
        server.shutdown()
        wm.terminate()
        xvfb.terminate()
    write_report(args, steps, results)
    print('report: %s' % os.path.relpath(args.report, os.getcwd()))
    if args.surfaces and 'rows' in results:
        import surfaces as surfaces_module
        same = surfaces_module.write_report(args, steps, results['out'])
        print('surfaces: %s' % os.path.relpath(args.surfaces_report, os.getcwd()))
        results['pass'] = results.get('pass') and same
    # Item 414: each phase's Client_<date>.log against the C++ client's.
    import logdiff
    phases = [p for p in ('cpp', 'rust', 'putback') if os.path.exists(os.path.join(args.out, '%s-amcp.jsonl' % p))]
    if len(phases) > 1:
        log_report = os.path.join(os.path.dirname(os.path.abspath(args.report)), 'acceptance-log.md')
        logdiff.run(args.out, phases, log_report)
        print('log report: %s' % os.path.relpath(log_report, os.getcwd()))
    return 0 if results.get('pass') else 1


def switch_log(server, path):
    server.log = open(path, 'a', buffering=1, encoding='utf-8')
    with server.layers.lock:
        server.layers.playing.clear()
        server.layers.background.clear()


def run_phases(args, steps, server, box):
    out = args.out
    homes = {p: os.path.join(out, 'home-' + p) for p in ('night', 'cpp', 'rust', 'putback')}
    rel_db = os.path.join('.CasparCG', 'Client', 'Database.s3db')
    rel_rundown = os.path.join('Rundowns', 'last-night.xml')
    results = {'notes': {}, 'files': {}, 'out': out}

    # Night before: install the C++ client and save last night's rundown with it.
    night = homes['night']
    os.makedirs(os.path.join(night, 'Rundowns'))
    first = Session('night', 'cpp', args.cpp, night, None, server, box, out)
    first.run([], [])
    database = os.path.join(night, rel_db)
    if not os.path.exists(database):
        results['notes']['night'] = ['the C++ client created no database'] + sum(first.notes.values(), [])
        return results
    add_venue_server(database)
    configure(database, box.path)
    seed = os.path.join(HERE, 'last-night.seed.xml')
    rundown = os.path.join(night, rel_rundown)
    shutil.copy(seed, rundown)
    save_step = Step('save', 'save')
    save_step.actions = [('wait', '3000'), ('save', '')]
    keeper = Session('night', 'cpp', args.cpp, night, rundown, server, box, out)
    keeper.run([save_step], ['-r', rundown])
    results['files']['night'] = sha(rundown)
    results['notes']['night'] = sum(first.notes.values(), []) + sum(keeper.notes.values(), [])
    results['night_rewritten'] = sha(rundown) != sha(seed)
    shutil.copy(rundown, os.path.join(out, 'night-rundown.xml'))
    shutil.copy(database, os.path.join(out, 'night-Database.s3db'))
    results['db_night'] = database_facts(database)

    # The show day: C++ for reference, Rust over the same install, then back.
    sources = {'cpp': 'night', 'rust': 'night', 'putback': 'rust'}
    kinds = {'cpp': ('cpp', args.cpp), 'rust': ('rust', args.rust), 'putback': ('cpp', args.cpp)}
    for phase in [p for p in ('cpp', 'rust', 'putback') if p in args.phases]:
        shutil.copytree(homes[sources[phase]], homes[phase], symlinks=True)
        home = homes[phase]
        configure(os.path.join(home, rel_db), box.path)
        results['home_before_' + phase] = home_diff.snapshot(home)
        log = os.path.join(out, '%s-amcp.jsonl' % phase)
        switch_log(server, log)
        kind, binary = kinds[phase]
        path = os.path.join(home, rel_rundown)
        session = Session(phase, kind, binary, home, path, server, box, out)
        session.run(steps, ['-r', path], surfaces=args.surfaces)
        results['notes'][phase] = session.notes
        results[phase] = by_step(log)
        results['files'][phase] = sha(path)
        shutil.copy(path, os.path.join(out, '%s-rundown.xml' % phase))
        results['db_' + phase] = database_facts(os.path.join(home, rel_db))
        if phase in ('cpp', 'rust'):
            problem = template_push(args.push_cpp if phase == 'cpp' else args.push_rust, kind, home, out)
            if problem:
                session.note('quit', problem)
        results['home_after_' + phase] = home_diff.snapshot(home)
    # Everything written to disk (item 415): the C++ and Rust homes after the same show and quit.
    results['home_diff'] = home_diff.compare(results['home_after_cpp'], results['home_after_rust'],
                                             results['home_before_cpp'])
    results['home_written'] = (home_diff.written(results['home_before_cpp'], results['home_after_cpp']),
                               home_diff.written(results['home_before_rust'], results['home_after_rust']))
    results['gpo_wire'] = list(box.wire)
    judge(results, steps)
    return results


def judge(results, steps):
    rows = []
    passed = True
    for step in steps:
        ref = results['cpp'].get(step.id, [])
        missing = [e for e in step.expect if e not in ref]
        # A phase left out by --phases is not judged.
        rust_state, rust_diff = compare(ref, results['rust'].get(step.id, [])) if 'rust' in results \
            else ('same', [])
        back_state, back_diff = compare(ref, results['putback'].get(step.id, [])) if 'putback' in results \
            else ('same', [])
        rows.append({'step': step, 'missing': missing, 'rust': (rust_state, rust_diff),
                     'putback': (back_state, back_diff), 'ref': ref})
        passed &= not missing and rust_state == 'same' and back_state == 'same'
    results['rows'] = rows
    files = results['files']
    results['file_checks'] = [('The C++ client wrote last night\'s rundown', results.get('night_rewritten', False))]
    if 'rust' in results:
        results['file_checks'] += [
            ('Rust saved the same bytes as C++ after the same show day', files.get('rust') == files.get('cpp')),
            ('Rust left the database schema as C++ had it',
             results['db_rust']['schema'] == results['db_night']['schema']),
            ('Rust kept the servers', results['db_rust']['devices'] == results['db_night']['devices']),
        ]
    if 'putback' in results:
        results['file_checks'] += [
            ('Put Back C++ saved the same bytes as C++', files.get('putback') == files.get('cpp')),
            ('Put Back C++ opened the database Rust left (schema unchanged)',
             results['db_putback']['schema'] == results['db_night']['schema']),
        ]
    # The Inspector edit is a step of show-day.txt only.
    edited = any(word == 'inspector-label' for step in steps for word, _ in step.actions)
    for phase, label in (('cpp', 'C++'), ('rust', 'Rust'), ('putback', 'Put Back C++')):
        if phase not in results or not edited:
            continue
        saved = os.path.join(results['out'], '%s-rundown.xml' % phase)
        with open(saved, encoding='utf-8', errors='replace') as f:
            results['file_checks'].append(('%s saved the Inspector edit' % label, INSPECTOR_EDIT in f.read()))
    results['file_checks'].append(('The Rust home after the show equals the C++ home (item 415)',
                                   not any(not f['excused'] for f in results.get('home_diff', []))))
    passed &= all(ok for _, ok in results['file_checks'])
    night, rust = results['db_night']['config'], results.get('db_rust', results['db_night'])['config']
    results['config_changes'] = sorted(
        (name, night.get(name), rust.get(name)) for name in set(night) | set(rust)
        if night.get(name) != rust.get(name) and name not in ('GpiSerialPort',))
    for phase_notes in results['notes'].values():
        if isinstance(phase_notes, dict):
            passed &= not any(phase_notes.values())
    results['pass'] = passed


# --------------------------------------------------------------------------

def write_report(args, steps, results):
    rust_rev = git('rev-parse', '--short=10', 'HEAD', cwd=ROOT)
    cpp_root = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(args.cpp))))
    cpp_rev = git('rev-parse', '--short=10', 'HEAD', cwd=cpp_root)
    mark = lambda ok: 'PASS' if ok else 'FAIL'
    lines = [
        '# Venue acceptance run',
        '',
        'Generated by `tools/acceptance/run.py` (work item 108). Do not edit by hand; run it again:',
        '',
        '```sh',
        'tools/acceptance/run.py --cpp <casparcg-client>/build/Shell/casparcg-client --rust target/debug/caspar-client',
        '```',
        '',
        'A show day, scripted in [`tools/acceptance/show-day.txt`](../tools/acceptance/show-day.txt): the C++ client',
        'is installed and saves last night\'s rundown; the C++ client runs the show day for reference; the Rust build',
        'is installed over the same home and database and runs the same show day; then the venue puts the C++ client',
        'back, which opens what the Rust client saved and runs the show day once more. Every client talks to the same',
        'fake server ([`fake_caspar.py`](../tools/acceptance/fake_caspar.py)), which records the AMCP it reads. GPI',
        'comes from a box on a pty and OSC over UDP. Each step\'s AMCP must be the same lines in the same order as the',
        'C++ client\'s.',
        '',
    ]
    if 'rows' not in results:
        lines += ['**Result: FAIL**: the run stopped before the show day.', '']
        for phase, notes in results.get('notes', {}).items():
            for note in (notes if isinstance(notes, list) else sum(notes.values(), [])):
                lines.append('- %s: %s' % (phase, note))
        write(args.report, lines)
        return
    lines += [
        '- Run: %s UTC' % datetime.datetime.now(datetime.timezone.utc).strftime('%Y-%m-%d %H:%M'),
        '- C++ client: `%s`' % (cpp_rev or 'unknown'),
        '- Rust client: `%s`' % (rust_rev or 'unknown'),
        '',
        '**Result: %s**' % mark(results['pass']),
        '',
        '## Steps',
        '',
        '| Step | What happens | C++ did what the script says | Rust = C++ | Put Back = C++ | Rust needs |',
        '|---|---|---|---|---|---|',
    ]
    for row in results['rows']:
        step = row['step']
        rust_ok = row['rust'][0] == 'same' and not results['notes'].get('rust', {}).get(step.id)
        lines.append('| `%s` | %s | %s | %s | %s | %s |' % (
            step.id, step.title,
            mark(not row['missing']),
            mark(rust_ok),
            mark(row['putback'][0] == 'same'),
            '' if rust_ok else WIRED_BY.get(step.id, '')))
    lines += ['', '## Files and database', '', '| Check | Result |', '|---|---|']
    for text, ok in results['file_checks']:
        lines.append('| %s | %s |' % (text, mark(ok)))
    changes = results.get('config_changes', [])
    lines += ['', 'Configuration rows the Rust client changed in the C++ database: %s' % ('none.' if not changes else '')]
    if changes:
        lines += ['', '| Name | C++ install | after Rust |', '|---|---|---|']
        lines += ['| `%s` | `%s` | `%s` |' % (n, a, b) for n, a, b in changes]
    notes = []
    for phase in ('night', 'cpp', 'rust', 'putback'):
        phase_notes = results['notes'].get(phase)
        if isinstance(phase_notes, dict):
            for step, texts in phase_notes.items():
                notes += ['- %s, `%s`: %s' % (phase, step, t) for t in texts]
        elif phase_notes:
            notes += ['- %s: %s' % (phase, t) for t in phase_notes]
    if 'home_diff' in results:
        lines += ['', '## Everything written to disk', '',
                  'The whole home folder of each client after the show day and the quit, compared by',
                  '[`home_diff.py`](../tools/acceptance/home_diff.py): database schema and rows, auto-save and',
                  'recovery files, as-run logs, settings, logs, file names and permissions. Clock values and the home',
                  'path are masked. Kept differences are listed in',
                  '[`home-differences.txt`](../tools/acceptance/home-differences.txt).', '']
        lines += home_diff.report(results['home_diff'], *results['home_written'])
    if notes:
        lines += ['', '## Harness notes', ''] + notes
    lines += ['', '## Differences', '']
    any_diff = False
    for row in results['rows']:
        for who in ('rust', 'putback'):
            state, diff = row[who]
            if state == 'same':
                continue
            any_diff = True
            label = 'Rust' if who == 'rust' else 'Put Back C++'
            lines += ['### `%s`: %s' % (row['step'].id, label), '', '```diff']
            lines += diff[:40] + (['... (%d more lines)' % (len(diff) - 40)] if len(diff) > 40 else [])
            lines += ['```', '']
        if row['missing']:
            any_diff = True
            lines += ['### `%s`: the C++ client did not send' % row['step'].id, '', '```']
            lines += row['missing'] + ['```', '']
    if not any_diff:
        lines.append('None.')
    lines += ['', '## The C++ reference stream', '',
              'What the C++ client sent in each step (the Rust client must send the same):', '']
    for row in results['rows']:
        lines += ['`%s`' % row['step'].id, '', '```'] + (row['ref'] or ['(nothing)']) + ['```', '']
    write(args.report, lines)


def write(path, lines):
    os.makedirs(os.path.dirname(os.path.abspath(path)), exist_ok=True)
    with open(path, 'w', encoding='utf-8') as f:
        f.write('\n'.join(lines).rstrip() + '\n')


if __name__ == '__main__':
    sys.exit(main())

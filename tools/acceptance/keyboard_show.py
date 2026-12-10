#!/usr/bin/env python3
"""A whole show by keyboard only, on the C++ client and on the Rust client.

Work item 358. The script (keyboard-show.txt) opens last night's rundown from
File > Open Recent Rundown, adds a row from the Library, edits it in the
Inspector, saves, plays through with the F keys, puts a row on a trigger bank
and fires the bank, tries the panic clear and quits from the File menu. No
mouse event is sent: keys go in with xdotool, and where a step needs the
keyboard focus somewhere (the Library, a field of the Inspector, the
rundown) it presses Tab until a screen reader would say the focus is there
(AT-SPI focus events, focus_watch.py).

Both clients start from the same C++ install (the night phase of the venue
acceptance run, run.py) and talk to the same fake server. The report
compares, step by step, the AMCP the Rust client sent with the C++ client's,
and the rundown files they saved.

    dbus-run-session -- tools/acceptance/keyboard_show.py \\
        --cpp /path/to/casparcg-client/build/Shell/casparcg-client \\
        --rust target/debug/caspar-client [--report docs/keyboard-show.md]

Needs what run.py needs plus at-spi2-core and python3-pyatspi (apt install
xvfb openbox xdotool wmctrl sqlite3 imagemagick libxkbcommon-x11-0
at-spi2-core python3-pyatspi dbus).
"""

import argparse
import datetime
import json
import os
import re
import shutil
import sqlite3
import subprocess
import sys
import threading
import time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)

import fake_caspar  # noqa: E402
import run  # noqa: E402

FOCUS_FILE = '/tmp/caspar-keyboard-show-focus.json'

# Where each focus target is, per client: (role, name pattern, x range in
# the main window). The C++ client's widgets have no accessible names (the
# original sets none), so its targets go by role and column; the Rust
# client names every control (docs/accessibility.md).
FOCUS = {
    'cpp': {
        'library': ('tree', r'^$', (0, 200)),
        'rundown': ('tree', r'^$', (200, 1180)),
        'label': ('text', r'^$', (1255, 1270)),
        'server': ('combo box', r'^$', (1260, 1275)),
    },
    'rust': {
        'library': ('tree', r'^Tools$', (0, 400)),
        'rundown': ('tree', r'^Rundown$', (0, 1460)),
        'label': ('entry', r'^Label$', (0, 1460)),
        'server': ('combo box', r'^Server$', (0, 1460)),
    },
}
MAX_TABS = 160


def read_script(path):
    steps = []
    with open(path, encoding='utf-8') as f:
        for number, raw in enumerate(f, 1):
            line = raw.strip()
            if not line or line.startswith('#'):
                continue
            word, _, rest = line.partition(' ')
            if word == 'step':
                ident, _, title = rest.partition(' ')
                steps.append(run.Step(ident, title.strip('"')))
            elif not steps:
                raise SystemExit('%s:%d: an action before the first step' % (path, number))
            elif word == 'expect':
                steps[-1].expect.append(rest)
            elif word in ('key', 'type', 'focus', 'rows', 'osc', 'wait', 'save', 'exit', 'title'):
                steps[-1].actions.append((word, rest))
            else:
                raise SystemExit('%s:%d: unknown action %r' % (path, number, word))
    return steps


def focused():
    try:
        with open(FOCUS_FILE, encoding='utf-8') as f:
            return json.load(f)
    except (OSError, ValueError):
        return {}


class KeyboardSession(run.Session):
    """A run.Session that never clicks: every step is keys, GPI or OSC."""

    def __init__(self, *args, **kwargs):
        super().__init__(*args, **kwargs)
        self.tabs = {}

    def start(self, args):
        env = dict(os.environ, HOME=self.home, XDG_CONFIG_HOME=os.path.join(self.home, '.config'),
                   QT_LINUX_ACCESSIBILITY_ALWAYS_ON='1')
        log = open(os.path.join(self.out, '%s-client.log' % self.phase), 'w')
        self.process = subprocess.Popen([self.binary, *args], env=env, stdout=log, stderr=subprocess.STDOUT,
                                        cwd=self.home, start_new_session=True)
        self.window = run.main_window()
        if self.window is None:
            return False
        time.sleep(1.0)
        for wid, name in run.other_windows(self.window):
            if name and not name.startswith(run.TITLE) and name not in ('openbox',):
                self.note('open', 'a window was up at start: %s' % name)
        self.focus()
        return True

    def keys(self, keys):
        for key in keys:
            run.x('key', key)
            time.sleep(0.2)

    def focus_on(self, step, target):
        role, pattern, (low, high) = FOCUS[self.kind][target]
        # Relative to the window: both windows are placed by the window manager.
        origin = run.x('getwindowgeometry', '--shell', self.window)
        left = int(re.search(r'X=(-?\d+)', origin).group(1)) if 'X=' in origin else 0
        for count in range(MAX_TABS + 1):
            now = focused()
            x = now.get('x', -1) - left
            if now.get('role') == role and re.search(pattern, now.get('name', '')) and low <= x <= high:
                self.tabs.setdefault(target, []).append(count)
                return True
            run.x('key', 'Tab')
            time.sleep(0.12)
        self.note(step, 'Tab never reached the %s (%d presses; last focus: %s %r)' % (
            target, MAX_TABS, focused().get('role'), focused().get('name')))
        return False

    def act(self, step, word, rest):
        if word == 'key':
            self.keys(rest.split())
        elif word == 'type':
            run.x('type', '--delay', '30', rest)
            time.sleep(0.3)
        elif word == 'focus':
            self.focus_on(step, rest)
        elif word == 'rows':
            if self.focus_on(step, 'rundown'):
                self.keys(['Home'] + ['Down'] * int(rest))
                time.sleep(0.2)
        elif word == 'title':
            name = run.x('getwindowname', self.window)
            if rest not in name:
                self.note(step, 'the window title is %r, not one with %r' % (name, rest))
        elif word == 'exit':
            try:
                self.process.wait(15)
            except subprocess.TimeoutExpired:
                boxes = [name for _, name in run.other_windows(self.window)]
                self.note(step, 'did not exit within 15 s (other windows: %s); closed by the harness' % (
                    ', '.join(boxes) or 'none'))
                self.quit(step)
        else:
            super().act(step, word, rest)

    def run(self, steps, args):
        self.server.record({'phase': self.phase, 'event': 'launch'})
        if steps:
            self.server.record({'step': steps[0].id})
        if not self.start(args):
            self.note(steps[0].id if steps else 'open', 'no main window within 40 s')
            return
        for index, step in enumerate(steps):
            if index:
                self.server.record({'step': step.id})
            for word, rest in step.actions:
                if self.process.poll() is not None and word != 'exit':
                    self.note(step.id, 'the client had exited')
                    break
                self.act(step.id, word, rest)
            if self.process.poll() is None:
                if not any(word == 'wait' for word, _ in step.actions):
                    time.sleep(run.SETTLE_MS / 1000.0)
                self.screenshot(step.id)
        if self.process.poll() is None:
            self.quit('quit')
        self.server.record({'step': '<end>'})


def prepare(home, rundown, box_path):
    """Open Recent lists this home's rundown only; the panic clear is on."""
    database = os.path.join(home, '.CasparCG', 'Client', 'Database.s3db')
    run.configure(database, box_path)
    db = sqlite3.connect(database)
    db.execute('DELETE FROM OpenRecent')
    db.execute('INSERT INTO OpenRecent (Value) VALUES (?)', (rundown,))
    for name, value in (('PanicDoubleEsc', 'true'),):
        if db.execute('SELECT 1 FROM Configuration WHERE Name = ?', (name,)).fetchone():
            db.execute('UPDATE Configuration SET Value = ? WHERE Name = ?', (value, name))
        else:
            db.execute('INSERT INTO Configuration (Name, Value) VALUES (?, ?)', (name, value))
    db.commit()
    db.close()


def start_accessibility():
    """The AT-SPI bus, announced as a screen reader (AccessKit builds its
    tree only then), and the focus watcher."""
    launcher = None
    for path in ('/usr/libexec/at-spi-bus-launcher', '/usr/lib/at-spi2-core/at-spi-bus-launcher'):
        if os.path.exists(path):
            launcher = subprocess.Popen([path, '--launch-immediately'], stdout=subprocess.DEVNULL,
                                        stderr=subprocess.DEVNULL)
            break
    if launcher is None:
        raise SystemExit('at-spi-bus-launcher not found: apt install at-spi2-core')
    time.sleep(2.0)
    for prop in ('IsEnabled', 'ScreenReaderEnabled'):
        subprocess.run(['busctl', '--user', 'set-property', 'org.a11y.Bus', '/org/a11y/bus', 'org.a11y.Status',
                        prop, 'b', 'true'], check=True)
    python = None
    for candidate in ('/usr/bin/python3.12', '/usr/bin/python3', sys.executable):
        if os.path.exists(candidate) and subprocess.run([candidate, '-c', 'import pyatspi'],
                                                        capture_output=True).returncode == 0:
            python = candidate
            break
    if python is None:
        raise SystemExit('no Python with pyatspi: apt install python3-pyatspi')
    if os.path.exists(FOCUS_FILE):
        os.remove(FOCUS_FILE)
    watcher = subprocess.Popen([python, '-I', os.path.join(HERE, 'focus_watch.py'), FOCUS_FILE],
                               stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    return [launcher, watcher]


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--cpp', required=True, help='the C++ casparcg-client binary')
    parser.add_argument('--rust', required=True, help='the Rust caspar-client binary')
    parser.add_argument('--script', default=os.path.join(HERE, 'keyboard-show.txt'))
    parser.add_argument('--out', default=os.path.join(run.ROOT, 'target', 'keyboard-show'))
    parser.add_argument('--report', default=os.path.join(run.ROOT, 'docs', 'keyboard-show.md'))
    parser.add_argument('--display', default=':94')
    parser.add_argument('--only', choices=('cpp', 'rust'), help='run one client (reuses the other\'s last log)')
    args = parser.parse_args()
    args.cpp, args.rust = os.path.abspath(args.cpp), os.path.abspath(args.rust)
    if not os.environ.get('DBUS_SESSION_BUS_ADDRESS'):
        raise SystemExit('run under dbus-run-session: dbus-run-session -- %s ...' % sys.argv[0])

    steps = read_script(args.script)
    os.makedirs(args.out, exist_ok=True)
    xvfb = subprocess.Popen(['Xvfb', args.display, '-screen', '0', '1600x1000x24', '-nolisten', 'tcp'],
                            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    os.environ['DISPLAY'] = args.display
    time.sleep(1.0)
    wm = subprocess.Popen(['openbox'], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    helpers = start_accessibility()
    server = fake_caspar.Server(5250, os.path.join(args.out, 'night-amcp.jsonl'))
    threading.Thread(target=server.serve_forever, daemon=True).start()
    box = run.GpiBox()
    try:
        results = run_phases(args, steps, server, box)
    finally:
        server.shutdown()
        for p in helpers + [wm, xvfb]:
            p.terminate()
    write_report(args, steps, results)
    print('report: %s' % os.path.relpath(args.report, os.getcwd()))
    return 0 if results.get('pass') else 1


def night(args, server, box):
    """run.py's night: the C++ client creates the install and saves the seed."""
    out = args.out
    home = os.path.join(out, 'home-night')
    if os.path.exists(home):
        shutil.rmtree(home)
    os.makedirs(os.path.join(home, 'Rundowns'))
    first = run.Session('night', 'cpp', args.cpp, home, None, server, box, out)
    first.run([], [])
    database = os.path.join(home, '.CasparCG', 'Client', 'Database.s3db')
    if not os.path.exists(database):
        raise SystemExit('the C++ client created no database: %s' % first.notes)
    run.add_venue_server(database)
    run.configure(database, box.path)
    rundown = os.path.join(home, 'Rundowns', 'last-night.xml')
    shutil.copy(os.path.join(HERE, 'last-night.seed.xml'), rundown)
    save = run.Step('save', 'save')
    save.actions = [('wait', '3000'), ('save', '')]
    run.Session('night', 'cpp', args.cpp, home, rundown, server, box, out).run([save], ['-r', rundown])
    return home


def run_phases(args, steps, server, box):
    out = args.out
    results = {'notes': {}, 'tabs': {}, 'out': out}
    home_night = night(args, server, box)
    phases = [args.only] if args.only else ['cpp', 'rust']
    for phase in phases:
        home = os.path.join(out, 'home-' + phase)
        if os.path.exists(home):
            shutil.rmtree(home)
        shutil.copytree(home_night, home, symlinks=True)
        rundown = os.path.join(home, 'Rundowns', 'last-night.xml')
        prepare(home, rundown, box.path)
        log = os.path.join(out, '%s-amcp.jsonl' % phase)
        if os.path.exists(log):
            os.remove(log)
        run.switch_log(server, log)
        binary = args.cpp if phase == 'cpp' else args.rust
        session = KeyboardSession(phase, phase, binary, home, rundown, server, box, out)
        session.run(steps, [])
        results['notes'][phase] = session.notes
        results['tabs'][phase] = session.tabs
        shutil.copy(rundown, os.path.join(out, '%s-rundown.xml' % phase))
    for phase in ('cpp', 'rust'):
        log = os.path.join(out, '%s-amcp.jsonl' % phase)
        results[phase] = run.by_step(log) if os.path.exists(log) else {}
        saved = os.path.join(out, '%s-rundown.xml' % phase)
        results['file_' + phase] = run.sha(saved)
    judge(results, steps)
    return results


def judge(results, steps):
    rows, passed = [], True
    for step in steps:
        ref = results['cpp'].get(step.id, [])
        missing = [e for e in step.expect if e not in ref]
        state, diff = run.compare(ref, results['rust'].get(step.id, []))
        rows.append({'step': step, 'missing': missing, 'rust': (state, diff), 'ref': ref})
        passed &= not missing and state == 'same' and not results['notes'].get('rust', {}).get(step.id)
    results['rows'] = rows
    out = results['out']
    saved = {}
    for phase in ('cpp', 'rust'):
        try:
            with open(os.path.join(out, '%s-rundown.xml' % phase), encoding='utf-8') as f:
                saved[phase] = f.read()
        except OSError:
            saved[phase] = ''
    results['file_checks'] = [
        ('Rust saved the same bytes as C++ (answered Yes when quitting)', results['file_rust'] == results['file_cpp']),
        ('C++ saved the new row', '<label>Second bumper</label>' in saved['cpp']),
        ('Rust saved the new row', '<label>Second bumper</label>' in saved['rust']),
    ]
    passed &= all(ok for _, ok in results['file_checks'])
    passed &= not any(results['notes'].get('cpp', {}).values())
    results['pass'] = passed


def write_report(args, steps, results):
    rust_rev = run.git('rev-parse', '--short=10', 'HEAD', cwd=run.ROOT)
    cpp_root = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(args.cpp))))
    cpp_rev = run.git('rev-parse', '--short=10', 'HEAD', cwd=cpp_root)
    mark = lambda ok: 'PASS' if ok else 'FAIL'
    lines = [
        '# A whole show by keyboard only',
        '',
        'Generated by `tools/acceptance/keyboard_show.py` (work item 358). Do not edit by hand; run it again:',
        '',
        '```sh',
        'dbus-run-session -- tools/acceptance/keyboard_show.py \\',
        '    --cpp <casparcg-client>/build/Shell/casparcg-client --rust target/debug/caspar-client',
        '```',
        '',
        'The show in [`tools/acceptance/keyboard-show.txt`](../tools/acceptance/keyboard-show.txt), played on',
        'the C++ client and then on the Rust client with no mouse event: keys only (xdotool), plus the GPI',
        'box and OSC where the C++ client has no key for a thing (firing a trigger bank). Where a step needs',
        'the focus in a panel, the harness presses Tab until AT-SPI reports the focus there. Both clients',
        'start from the same C++ install and talk to the same fake server; each step\'s AMCP must be the',
        'C++ client\'s, line for line, and the saved rundown the same bytes.',
        '',
        '- Run: %s UTC' % datetime.datetime.now(datetime.timezone.utc).strftime('%Y-%m-%d %H:%M'),
        '- C++ client: `%s`' % (cpp_rev or 'unknown'),
        '- Rust client: `%s`' % (rust_rev or 'unknown'),
        '',
        '**Result: %s**' % mark(results.get('pass')),
        '',
        '## Steps',
        '',
        '| Step | What happens | C++ did what the script says | Rust = C++ |',
        '|---|---|---|---|',
    ]
    for row in results.get('rows', []):
        step = row['step']
        rust_ok = row['rust'][0] == 'same' and not results['notes'].get('rust', {}).get(step.id)
        cpp_ok = not row['missing'] and not results['notes'].get('cpp', {}).get(step.id)
        lines.append('| `%s` | %s | %s | %s |' % (step.id, step.title, mark(cpp_ok), mark(rust_ok)))
    lines += ['', '## Saved rundown', '', '| Check | Result |', '|---|---|']
    lines += ['| %s | %s |' % (text, mark(ok)) for text, ok in results.get('file_checks', [])]
    lines += ['', '## Tab presses to reach each panel', '',
              'Not compared: the windows are laid out alike but not Tab stop for Tab stop (the Rust',
              'window has the panel tabs, ≡ buttons and splitters as Tab stops, see',
              '[accessibility.md](accessibility.md)). Each number is one time the script went there.', '',
              '| Target | C++ | Rust |', '|---|---|---|']
    tabs = results.get('tabs', {})
    for target in FOCUS['cpp']:
        lines.append('| %s | %s | %s |' % (target, ', '.join(map(str, tabs.get('cpp', {}).get(target, []))) or '-',
                                         ', '.join(map(str, tabs.get('rust', {}).get(target, []))) or '-'))
    notes = []
    for phase in ('cpp', 'rust'):
        for step, texts in results['notes'].get(phase, {}).items():
            notes += ['- %s, `%s`: %s' % ('C++' if phase == 'cpp' else 'Rust', step, t) for t in texts]
    if notes:
        lines += ['', '## Harness notes', ''] + notes
    lines += ['', '## Differences', '']
    any_diff = False
    for row in results.get('rows', []):
        state, diff = row['rust']
        if state != 'same':
            any_diff = True
            lines += ['### `%s`' % row['step'].id, '', '```diff'] + diff[:40] + ['```', '']
        if row['missing']:
            any_diff = True
            lines += ['### `%s`: the C++ client did not send' % row['step'].id, '', '```'] + row['missing'] + ['```', '']
    if not any_diff:
        lines.append('None.')
    lines += ['', '## The C++ reference stream', '']
    for row in results.get('rows', []):
        lines += ['`%s`' % row['step'].id, '', '```'] + (row['ref'] or ['(nothing)']) + ['```', '']
    run.write(args.report, lines)


if __name__ == '__main__':
    sys.exit(main())

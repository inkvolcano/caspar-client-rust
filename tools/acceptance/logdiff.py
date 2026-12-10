#!/usr/bin/env python3
"""The client log of a scripted show, C++ against Rust, line by line (item 414).

After tools/acceptance/run.py has run a show on both clients, each phase's
home holds the client's own log, ~/.CasparCG/Client/Logs/Client_<date>.log,
written by Shell/Main.cpp's messageHandler in the C++ client and by
caspar-log in the Rust one:

    [2026-12-10 14:02:03.004] [7f3a1c2b8740] [D] Sent message to 127.0.0.1:5250: CLS\\r\\n

This compares those files: the level letter, the text and the order, step by
step, ignoring only the time stamp and the thread id. The lines a phase wrote
are the ones stamped between its launch and its end in <phase>-amcp.jsonl
(the server log run.py keeps; each step marker carries the wall clock), so the
lines an earlier phase left in a copied home do not count.

A few things in a line differ between two runs of the same client and are
masked before comparing (see MASKS): the home folder, the GPI box's pty, the
OSC sender's ephemeral UDP port, millisecond timings and the date in the log
file's name.

Lines that Qt itself writes through the handler (qt.qpa.*, QFont, GStreamer,
PulseAudio...) are not the client's and cannot come from the Rust client, as
the lines winit and eframe write cannot come from the C++ one; they are listed
apart and do not fail the run. Lines one client writes and the other does not,
on purpose or because it cannot, each with the reason, are in
log-differences.txt beside this file; they are listed and do not fail the run
either.

    tools/acceptance/logdiff.py [--out target/acceptance] [--phases cpp,rust]
        [--report docs/acceptance-log.md]

Exit status 0 when every step's client lines are the same, 1 otherwise.
"""

import argparse
import datetime
import difflib
import glob
import json
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))

LINE = re.compile(r'^\[(\d{4}-\d\d-\d\d \d\d:\d\d:\d\d\.\d{3})\] \[([0-9a-fA-Fx]+)\] \[([DIWCF])\] ?(.*)$')

# (pattern, replacement): what differs between two runs of the same client.
MASKS = [
    # Each phase runs in its own copy of the home folder.
    (re.compile(r'[^\s:"\']*/home-(?:night|cpp|rust|putback)(?=/|\b)'), '<home>'),
    # The GPI box is a fresh pty each run.
    (re.compile(r'/dev/pts/\d+'), '/dev/pts/<n>'),
    # A WebSocket peer's source port.
    (re.compile(r'((?:over WebSocket from|Accepted connection from|Client) (?:127\.0\.0\.1|::1|localhost):)\d{4,5}\b'),
     r'\1<port>'),
    # The build: the C++ and the Rust client are built from different commits.
    (re.compile(r'^(Starting CasparCG Client \d+\.\d+\.\d+\.)[0-9a-f]+$'), r'\1<build>'),
    # Timings the client measures.
    (re.compile(r'\b\d+(\.\d+)? ?(ms|msec|milliseconds|s)\b'), r'<n> \2'),
    # Dates and times the client prints (as-run, auto-save names, log names).
    (re.compile(r'\d{4}-\d\d-\d\d[ T_]\d\d[:\-.]\d\d[:\-.]\d\d(?:[.,]\d{3})?'), '<time>'),
    (re.compile(r'\b\d{4}-\d\d-\d\d\b'), '<date>'),
    (re.compile(r'\b\d\d:\d\d:\d\d(?:[.,]\d{3})?\b'), '<time>'),
    # Process ids.
    (re.compile(r'\b(pid|PID|process) \d+\b'), r'\1 <pid>'),
]

# Lines Qt, its plugins or the libraries it loads write through the handler.
# The C++ client gets them for free; the Rust client has no Qt to write them.
QT_ONLY = re.compile(
    r'^(qt\.[\w.]+:|Q[A-Z]\w*(::\w+)?[:( ]|QFont|QSocketNotifier|QObject::|QWidget::|QWindowsWindow|'
    r'QSqlDatabase|QStandardPaths|QPainter|QPixmap|QXcb|QTextCursor|QLayout|QMetaObject|QGstreamer|'
    r'GStreamer|gst|libpng|Gtk-|Gdk-|Fontconfig|This plugin does not support|Could not find the Qt platform|'
    r'propagateSizeHints|Warning: Ignoring XDG_SESSION_TYPE|Qt WebEngine|js:|\[\d+:\d+:\d+/\d+\.\d+:|'
    # Qt Multimedia's PulseAudio backend, when no sound server runs: its
    # qWarning() << "Warning:" << pa_strerror(...) stream (libQt6Multimedia).
    r'PulseAudioService:|Warning: "Failed to connect: )')

# Lines winit, eframe, glutin or wgpu write through the log crate in the Rust
# client: the counterpart of QT_ONLY.
RUST_TOOLKIT = re.compile(
    r'^(error setting XSETTINGS|XRandR reported that the display\'s 0mm in size|'
    r'Failed to (open|load) (the )?(clipboard|cursor theme)|eframe|winit|glutin|wgpu|egui_glow|'
    r'Received an event for an unknown window|XIM|Ignoring device events)')


class Rule:
    """A regex, and the step ids it is limited to (None: every step)."""

    def __init__(self, pattern, steps=None):
        self.pattern = re.compile(pattern)
        self.steps = steps
        self.step = None

    def search(self, text):
        if self.steps is not None and self.step not in self.steps:
            return None
        return self.pattern.search(text)


def read_rules(path=os.path.join(HERE, 'log-differences.txt')):
    """{kind: [(regex, why)]} from log-differences.txt."""
    rules = {'cpp-only': [], 'rust-only': [], 'optional': [], 'moved': []}
    with open(path, encoding='utf-8') as f:
        for number, raw in enumerate(f, 1):
            line = raw.rstrip('\n')
            if not line.strip() or line.startswith('#'):
                continue
            parts = line.split('\t')
            if len(parts) not in (3, 4) or parts[0] not in rules:
                raise SystemExit('%s:%d: want <kind>\\t<regex>\\t<why>[\\t<steps>]' % (path, number))
            steps = set(parts[3].split(',')) if len(parts) == 4 else None
            rules[parts[0]].append((Rule(parts[1], steps), parts[2].strip()))
    return rules


def mask(text):
    for pattern, replacement in MASKS:
        text = pattern.sub(replacement, text)
    return text.rstrip()


def parse_log(paths):
    """[(datetime, level, text)] from Client_*.log files. A line without the
    prefix continues the one before it (a message with a newline in it)."""
    entries = []
    for path in sorted(paths):
        with open(path, encoding='utf-8', errors='replace') as f:
            for raw in f:
                raw = raw.rstrip('\n')
                m = LINE.match(raw)
                if m:
                    when = datetime.datetime.strptime(m.group(1), '%Y-%m-%d %H:%M:%S.%f')
                    entries.append([when, m.group(3), m.group(4)])
                elif entries:
                    entries[-1][2] += '\n' + raw
    return [tuple(e) for e in entries]


def step_times(amcp_log):
    """[(step id, start datetime)] and the phase's (launch, end) wall times
    from run.py's server log."""
    marks, launch, end = [], None, None
    with open(amcp_log, encoding='utf-8') as f:
        for raw in f:
            entry = json.loads(raw)
            if 'wall' not in entry:
                continue
            when = datetime.datetime.fromtimestamp(entry['wall'])
            if entry.get('event') == 'launch':
                launch = when
            elif entry.get('step') == '<end>':
                end = when
            elif 'step' in entry:
                marks.append((entry['step'], when))
    return marks, launch, end


# The rundown the Put Back phase opens is the one the Rust client saved, not
# last night's, so its hash is not the C++ phase's (the saved bytes themselves
# are compared by run.py).
HASH = re.compile(r'^Hash is [0-9a-f]{32}$')


# C++ known issue 2: after a one-line failure reply (404, 501...) the
# original reports the next reply from that server with the failed line in
# place of its own, so its log repeats the failure where the reply was. The
# port reports the reply. In both logs the reply that follows a one-line
# failure is compared as this text.
RECEIVED = re.compile(r'^(Received message from [^ ]+): (\d{3}) ')
AFTER_FAILURE = 'the reply after a one-line failure (C++ known issue 2)'


def after_failures(entries):
    """entries with each reply that follows a one-line failure from the same
    server masked (AFTER_FAILURE)."""
    failed, out = {}, []
    for when, level, text in entries:
        m = RECEIVED.match(text)
        if m:
            source, code = m.group(1), int(m.group(2))
            if failed.get(source):
                # The original's parser is reset after this one.
                text = '%s: <%s>' % (source, AFTER_FAILURE)
                failed[source] = False
            else:
                # 400 is two lines; the original goes deaf after it (known
                # issue 1), which no show here provokes.
                failed[source] = 400 < code < 600
        out.append((when, level, text))
    return out


def by_step(entries, marks, launch, end, mask_hash=False):
    """{step id: [(level, masked text)]} for the lines between launch and end.
    The step order is the script's; lines before the first marker go to it."""
    steps = {name: [] for name, _ in marks}
    # Time stamps in the log have millisecond precision; the markers microsecond.
    slack = datetime.timedelta(milliseconds=1)
    for when, level, text in entries:
        if launch and when + slack < launch:
            continue
        if end and when > end + datetime.timedelta(seconds=30):
            continue
        current = marks[0][0] if marks else '<all>'
        for name, start in marks:
            if when + slack >= start:
                current = name
        text = mask(text)
        if mask_hash and HASH.match(text):
            text = 'Hash is <md5>'
        steps.setdefault(current, []).append((level, text))
    return steps


def classify(line, rules, side):
    """What one (level, text) line is: 'client', 'toolkit', or (kind, why)
    for a line log-differences.txt allows. side is 'cpp' or 'rust'."""
    _, text = line
    if (QT_ONLY if side == 'cpp' else RUST_TOOLKIT).match(text):
        return 'toolkit'
    for kind in ('optional', side + '-only'):
        for pattern, why in rules[kind]:
            if pattern.search(text):
                return (kind, why)
    return 'client'


def compare_step(ref, other, rules, side='rust', step=None):
    """The client lines of a step compared, the rest set apart. ref is the
    C++ client's; side says which client wrote other; step is the step's id,
    for rules limited to some steps."""
    for kind in rules.values():
        for rule, _ in kind:
            rule.step = step
    sorted_ref = [(l, classify(l, rules, 'cpp')) for l in ref]
    sorted_other = [(l, classify(l, rules, side)) for l in other]
    a = [l for l, c in sorted_ref if c == 'client']
    b = [l for l, c in sorted_other if c == 'client']
    # Lines whose place in the step may differ: compared as a count apart.
    def moved(line):
        return any(p.search(line[1]) for p, _ in rules['moved'])
    a_moved, b_moved = sorted(l for l in a if moved(l)), sorted(l for l in b if moved(l))
    a_fixed, b_fixed = [l for l in a if not moved(l)], [l for l in b if not moved(l)]
    fmt = lambda l: '[%s] %s' % l
    same = a_fixed == b_fixed and a_moved == b_moved
    diff = [] if a_fixed == b_fixed else list(difflib.unified_diff(
        [fmt(l) for l in a_fixed], [fmt(l) for l in b_fixed], 'C++', 'Rust', lineterm='', n=1))[2:]
    if a_moved != b_moved:
        diff += ['(lines that may move, by count)'] + list(difflib.unified_diff(
            [fmt(l) for l in a_moved], [fmt(l) for l in b_moved], 'C++', 'Rust', lineterm='', n=0))[2:]
    # Same lines, other order: say so, since threads can interleave.
    reordered = not same and sorted(a) == sorted(b)
    # Listed when they did land elsewhere.
    placed = []
    if same and a != b:
        placed = [(l, 'moved', why, 'both') for l in a_moved for p, why in rules['moved'] if p.search(l[1])]
    return {'same': same, 'diff': diff, 'reordered': reordered,
            'toolkit_ref': [l for l, c in sorted_ref if c == 'toolkit'],
            'toolkit_other': [l for l, c in sorted_other if c == 'toolkit'],
            'allowed': [(l, c[0], c[1], 'C++') for l, c in sorted_ref if isinstance(c, tuple)]
            + [(l, c[0], c[1], 'Rust' if side == 'rust' else 'C++ (again)')
               for l, c in sorted_other if isinstance(c, tuple)] + placed,
            'ref': a, 'count': (len(a), len(b))}


def phase_lines(out, phase, mask_hash=False):
    home = os.path.join(out, 'home-' + phase)
    logs = glob.glob(os.path.join(home, '.CasparCG', 'Client', 'Logs', 'Client_*.log'))
    marks, launch, end = step_times(os.path.join(out, '%s-amcp.jsonl' % phase))
    return (by_step(after_failures(parse_log(logs)), marks, launch, end, mask_hash),
            [m for m, _ in marks], logs)


def run(out, phases, report):
    rules = read_rules()
    reference, order, ref_logs = phase_lines(out, phases[0])
    results = []
    for phase in phases[1:]:
        other, other_order, logs = phase_lines(out, phase, mask_hash=phase == 'putback')
        if phase == 'putback':
            reference, order, ref_logs = phase_lines(out, phases[0], mask_hash=True)
        names = order + [n for n in other_order if n not in order]
        for extra in list(reference) + list(other):
            if extra not in names:
                names.append(extra)
        side = 'rust' if phase == 'rust' else 'cpp'
        rows = [(name, compare_step(reference.get(name, []), other.get(name, []), rules, side, name)) for name in names]
        results.append((phase, rows, logs))
    passed = bool(ref_logs) and all(r[2] for r in results) and all(
        row['same'] for _, rows, _ in results for _, row in rows)
    write_report(report, phases, ref_logs, results, passed)
    return passed


def write_report(path, phases, ref_logs, results, passed):
    mark = lambda ok: 'PASS' if ok else 'FAIL'
    lines = [
        '# Client log of the scripted show: C++ vs Rust',
        '',
        'Generated by `tools/acceptance/logdiff.py` (work item 414) after `tools/acceptance/run.py`. Do not edit by',
        'hand; run both again. Each phase\'s `~/.CasparCG/Client/Logs/Client_<date>.log` is compared with the C++',
        'client\'s, step by step: level, text and order, ignoring only the time stamp and thread id (and the',
        'run-to-run values `logdiff.py` masks: home folder, pty, WebSocket source port, timings, dates, the build).',
        'A reply that follows a one-line failure from the same server is compared as `<%s>`:' % AFTER_FAILURE,
        'the original logs the failure again in its place, the port logs the reply.',
        '',
        '**Result: %s**' % mark(passed),
        '',
    ]
    if not ref_logs:
        lines += ['The %s phase left no log file.' % phases[0], '']
    for phase, rows, logs in results:
        if not logs:
            lines += ['The %s phase left no log file.' % phase, '']
        lines += ['## %s vs %s' % (phase, phases[0]), '',
                  '| Step | C++ client lines | %s lines | Same | Allowed differences | Toolkit lines (C++/%s) |'
                  % (phase, phase),
                  '|---|---:|---:|---|---:|---|']
        for name, row in rows:
            lines.append('| `%s` | %d | %d | %s | %d | %d/%d |' % (
                name, row['count'][0], row['count'][1],
                mark(row['same']) + (' (order only)' if row['reordered'] else ''),
                len(row['allowed']), len(row['toolkit_ref']), len(row['toolkit_other'])))
        lines += ['']
        diffs = [(n, r) for n, r in rows if not r['same']]
        if diffs:
            lines += ['### Differences', '']
            for name, row in diffs:
                lines += ['`%s`%s' % (name, ' (the same lines in another order)' if row['reordered'] else ''),
                          '', '```diff'] + row['diff'][:60]
                if len(row['diff']) > 60:
                    lines.append('... (%d more lines)' % (len(row['diff']) - 60))
                lines += ['```', '']
        allowed = sorted({(who, kind, l[1], why) for _, r in rows for l, kind, why, who in r['allowed']})
        if allowed:
            lines += ['### Allowed differences', '',
                      'Lines one client writes and the other does not, from',
                      '[`log-differences.txt`](../tools/acceptance/log-differences.txt).', '',
                      '| Written by | Kind | Line | Why |', '|---|---|---|---|']
            lines += ['| %s | %s | `%s` | %s |' % (who, kind, text.replace('|', '\\|').replace('\n', ' ')[:160], why)
                      for who, kind, text, why in allowed]
            lines += ['']
        for key, title, what in (
                ('toolkit_ref', 'Lines Qt wrote in the C++ client',
                 'Written by Qt or a library it loads, not by the client; the Rust client has no Qt.'),
                ('toolkit_other', 'Toolkit lines in the %s phase' % phase,
                 'Written by the window toolkit (winit/eframe for Rust, Qt for C++), not by the client.')):
            found = sorted({l[1] for _, r in rows for l in r[key]})
            if found:
                lines += ['### ' + title, '', what, '', '```'] + found + ['```', '']
    lines += ['## The C++ client\'s lines', '', 'Per step, masked, as the other clients must write them:', '']
    if results:
        for name, row in results[0][1]:
            lines += ['`%s`' % name, '', '```'] + (['[%s] %s' % l for l in row['ref']] or ['(nothing)']) + ['```', '']
    os.makedirs(os.path.dirname(os.path.abspath(path)), exist_ok=True)
    with open(path, 'w', encoding='utf-8') as f:
        f.write('\n'.join(lines).rstrip() + '\n')


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--out', default=os.path.join(ROOT, 'target', 'acceptance'))
    parser.add_argument('--phases', default='cpp,rust',
                        help='the reference phase first, then the phases compared with it')
    parser.add_argument('--report', default=os.path.join(ROOT, 'docs', 'acceptance-log.md'))
    args = parser.parse_args()
    phases = [p for p in args.phases.split(',') if p]
    ok = run(args.out, phases, args.report)
    print('report: %s (%s)' % (os.path.relpath(args.report, os.getcwd()), 'PASS' if ok else 'FAIL'))
    return 0 if ok else 1


if __name__ == '__main__':
    sys.exit(main())

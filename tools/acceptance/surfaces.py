"""What a client window shows in its status bar, title and tabs, read the way a
screen reader reads it (AT-SPI), so the C++ (Qt) and Rust (AccessKit) windows
are read by the same code (work item 412).

    surfaces = Surfaces(pid, window_id)
    surfaces.snapshot()   -> {'title': ..., 'status': ..., 'tabs': [...]}
    surfaces.status()     -> the status line now (fast: the nodes found once)
    surfaces.press('check box', 'Show last action in statusbar')
    surfaces.menu('Rundown', 'Lock Rundown')

The status line is given as the C++ StatusBarWidget shows it, without its
clock: `''` for a message with no text (the clock alone), `None` while the
line is cleared. Qt shows `HH:mm:ss␣␣message` in one rich-text label; the
Rust bar draws the time and the message as two labels beside its Expand
button.

`tabs` is every page tab of the main window (rundown tabs and dock tabs) in
tree order, so a 🔒 on a locked rundown's tab shows.

Needs pyatspi, which is built for the system Python (python3.12 on Ubuntu
24.04), an AT-SPI bus with a screen reader announced (AccessKit builds its
tree only then; `with_atspi.sh`) and, for Qt,
QT_LINUX_ACCESSIBILITY_ALWAYS_ON=1.
"""
import re
import subprocess
import time

try:
    import pyatspi
except ImportError:  # the report needs no bus; reading a window does
    pyatspi = None

CLOCK = re.compile(r'^(\d\d:\d\d:\d\d)(?:\s(.*))?$', re.S)
TITLE = 'CasparCG Client'
BUTTONS = ('push button', 'toggle button', 'check box')


def name_of(acc):
    try:
        return acc.name or ''
    except Exception:
        return ''


def text_of(acc):
    """The node's text: its accessible name, else its text interface."""
    name = name_of(acc)
    if name:
        return name
    try:
        t = acc.queryText()
        return t.getText(0, t.characterCount) or ''
    except Exception:
        return ''


def role_of(acc):
    try:
        return acc.getRoleName()
    except Exception:
        return ''


def children(acc):
    try:
        count = acc.childCount
    except Exception:
        return []
    out = []
    for i in range(count):
        try:
            child = acc.getChildAtIndex(i)
        except Exception:
            continue
        if child is not None:
            out.append(child)
    return out


def extents(acc):
    try:
        e = acc.queryComponent().getExtents(pyatspi.DESKTOP_COORDS)
        return e.x, e.y, e.width, e.height
    except Exception:
        return None


def showing(acc):
    try:
        return acc.getState().contains(pyatspi.STATE_SHOWING)
    except Exception:
        return True


def walk(acc, depth=0, limit=80):
    """Every node under acc, depth first, in tree order."""
    if acc is None or depth > limit:
        return
    yield acc
    for child in children(acc):
        yield from walk(child, depth + 1, limit)


class Surfaces:
    def __init__(self, pid, window_id, kind):
        self.pid, self.window_id, self.kind = pid, window_id, kind
        self.app = None
        self.line = None  # Qt: the status label. Rust: (parent, button)

    # -- finding things ---------------------------------------------------

    def application(self, timeout=30.0):
        end = time.monotonic() + timeout
        while time.monotonic() < end:
            desktop = pyatspi.Registry.getDesktop(0)
            for app in children(desktop):
                try:
                    if app.get_process_id() == self.pid:
                        self.app = app
                        return app
                except Exception:
                    continue
            time.sleep(0.5)
        raise RuntimeError('no AT-SPI application for pid %d' % self.pid)

    def frames(self):
        """The main window first, then any other top-level window."""
        app = self.app or self.application()
        tops = children(app)
        main = [w for w in tops if text_of(w).startswith(TITLE)] or tops[:1]
        rest = [w for w in tops if w not in main]
        return main + rest

    def main(self):
        return self.frames()[0]

    def find_line(self):
        """Locates the status bar once: its arrow button and that button's
        parent. Qt: the only unnamed 20x20 push button with a 20 px high
        label just before it. Rust: the button named Expand or Collapse."""
        for acc in walk(self.main()):
            if role_of(acc) != 'push button':
                continue
            if self.kind == 'rust':
                if name_of(acc) in ('Expand', 'Collapse'):
                    self.line = (acc.parent, acc)
                    return
                continue
            box = extents(acc)
            if name_of(acc) or box is None or box[2:] != (20, 20):
                continue
            index = acc.getIndexInParent()
            if index < 1:
                continue
            label = acc.parent.getChildAtIndex(index - 1)
            label_box = extents(label)
            if role_of(label) == 'label' and label_box and label_box[3] == 20 and label_box[1] == box[1]:
                self.line = (acc.parent, acc)
                return

    # -- reading ----------------------------------------------------------

    def line_texts(self):
        """The texts on the status line, left to right."""
        if self.line is None:
            self.find_line()
        if self.line is None:
            return None
        parent, button = self.line
        index = button.getIndexInParent()
        if self.kind == 'cpp':
            return [text_of(parent.getChildAtIndex(index - 1))]
        # egui: the time and the message labels come after the button, up to
        # the next panel.
        out = []
        for i in range(index + 1, min(index + 6, parent.childCount)):
            acc = parent.getChildAtIndex(i)
            if role_of(acc) != 'label':
                break
            out.append(text_of(acc))
        return out

    def status(self):
        """The line now: None (cleared), '' (the clock alone) or the message,
        or '?<texts>' when the line does not start with the clock."""
        texts = self.line_texts()
        if texts is None:
            return '?no status bar'
        text = '  '.join(texts) if self.kind == 'rust' else (texts[0] if texts else '')
        if not text.strip():
            return None
        m = CLOCK.match(text.strip('\n'))
        if m is None:
            return '?' + text
        return (m.group(2) or '').strip()

    def title(self):
        r = subprocess.run(['xdotool', 'getwindowname', self.window_id], capture_output=True, text=True)
        return r.stdout.rstrip('\n')

    def tabs(self):
        """Every tab title shown, sorted: page tabs (panel titles, the C++
        rundown tabs, channel tabs) and the Rust rundown tabs (toggle buttons
        followed by their Close Tab button). A Rust dock title tab over a
        panel that has none in C++ (the rundown, Audio Levels) comes as
        `[dock] <title>`."""
        out = []
        nodes = list(walk(self.main()))
        bare = self.untitled_panels(nodes) if self.kind == 'rust' else set()
        for acc in nodes:
            role = role_of(acc)
            if role == 'page tab' and self.on_screen(acc):
                name = text_of(acc)
                out.append('[dock] ' + name if self.is_dock_tab(acc) and name in bare else name)
            elif role == 'toggle button' and self.kind == 'rust' and self.in_tab_row(acc):
                out.append(rundown_tab_title(text_of(acc)))
        return sorted(out)

    @staticmethod
    def in_tab_row(acc):
        """A Rust rundown tab: a toggle button in the row that holds the
        tabs' Close Tab buttons (all the tabs first, then their close
        buttons, since the Qt-style tab row)."""
        try:
            return any(role_of(c) == 'push button' and name_of(c) == 'Close Tab'
                       for c in children(acc.parent))
        except Exception:
            return False

    def is_dock_tab(self, acc):
        """egui_dock's title tabs sit one level deeper than a panel's own."""
        try:
            return role_of(acc.parent) != 'frame' and role_of(acc.parent.parent) == 'frame'
        except Exception:
            return False

    @staticmethod
    def untitled_panels(nodes):
        """Names of the Rust panels whose C++ widgets have no title tab: the
        rundown (the panel holding the tree named Rundown) and Audio Levels."""
        out, current = set(), None
        for acc in nodes:
            role = role_of(acc)
            if role == 'panel':
                current = name_of(acc)
                if current == 'Audio Levels':
                    out.add(current)
            elif role == 'tree' and name_of(acc) == 'Rundown' and current:
                out.add(current)
        return out

    def on_screen(self, acc):
        box = extents(acc)
        return showing(acc) and box is not None and box[2] > 0 and box[0] >= 0 and box[1] >= 0

    def snapshot(self):
        return {'title': self.title(), 'status': self.status(), 'tabs': self.tabs()}

    # -- acting -----------------------------------------------------------

    def find(self, role, names, nth=1, roots=None):
        """The nth control of that role whose name is one of `names` (a
        name ending in `*` matches by its start), in tree order, open dialogs
        first; one on screen before one that is not (a page of Settings not
        shown)."""
        # `button`: any button; a checkable Qt QPushButton is a check box.
        # `a|b`: either role (the Settings sections are Qt list items, egui
        # toggle buttons).
        roles = tuple(r for one in role.split('|')
                      for r in (BUTTONS if one == 'button' else (one.replace('-', ' '),)))
        if isinstance(names, str):
            names = [names]

        def matches(text):
            return any(text.startswith(n[:-1]) if n.endswith('*') else text == n for n in names)

        found = [acc for root in roots or self.frames()[::-1] for acc in walk(root)
                 if role_of(acc) in roles and matches(text_of(acc))]
        visible = [acc for acc in found if self.on_screen(acc)]
        for group in (visible, found):
            if len(group) >= nth:
                return group[nth - 1]
        return None

    def press(self, role, name, nth=1):
        """Presses the control: a click on its middle, as an operator would;
        its first AT-SPI action only when it is not on screen. (Qt's Toggle
        action on a checkable button sets it checked without `clicked`, so
        the C++ lock button would not lock.) `name` may give alternatives,
        `A | B | C*`, where the clients name the control differently (the C++
        lock button shows 🔓, 🔒 or a frozen channel's !, the Rust one says
        `Venue channel 1: locked`): the first in tree order is pressed."""
        acc = self.find(role, [one.strip() for one in name.split(' | ')], nth)
        if acc is None:
            return False
        if self.on_screen(acc):
            return self.click(acc)
        try:
            action = acc.queryAction()
            if action.nActions:
                action.doAction(0)
                return True
        except Exception:
            pass
        return False

    def click(self, acc):
        box = extents(acc)
        if box is None:
            return False
        x, y = box[0] + box[2] // 2, box[1] + box[3] // 2
        subprocess.run(['xdotool', 'mousemove', str(x), str(y), 'click', '1'], capture_output=True)
        return True

    def menu(self, title, entry):
        """Opens a main menu by clicking its title, then clicks the entry."""
        # Qt: menu bar entries are menus, their entries (check) menu items.
        # egui: both are push buttons, an entry's name followed by its
        # shortcut ("Reload Rundown Ctrl+L").
        roles = ('menu', 'menu item', 'push button')
        top = None
        for acc in walk(self.main(), limit=6):
            if role_of(acc) in roles and text_of(acc) == title:
                top = acc
                break
        if top is None or not self.click(top):
            return False
        time.sleep(0.6)
        for _ in range(10):
            for root in self.frames()[::-1]:
                for acc in walk(root):
                    text = text_of(acc)
                    if role_of(acc) in ('menu item', 'check menu item', 'radio menu item', 'push button') \
                            and (text == entry or text.startswith(entry + ' ')) and acc != top \
                            and self.on_screen(acc):
                        return self.click(acc)
            time.sleep(0.3)
        return False


# --------------------------------------------------------------------------
# Sampling through a show, and the report


POLL_S = 0.1
# Two shown durations agree when they are this close (polling, start-up load).
TOLERANCE_S = 0.6


# What the Rust rundown tab's accessible name adds to its title for a screen
# reader (caspar-panel-rundown panel.rs, item 327); Qt's tab text has none.
RUNDOWN_TAB_SUFFIXES = (', remote triggering on',)


def rundown_tab_title(name):
    for suffix in RUNDOWN_TAB_SUFFIXES:
        if name.endswith(suffix):
            return name[:-len(suffix)]
    return name


def normalise_title(title, home):
    """The window title without what differs by design: the build number
    (the Rust client continues the C++ count), the Rust client's " - RUST"
    after it (`shell::RUST_TITLE_MARK`, difference ui/title-says-rust) and
    the client's home folder (each phase runs on its own copy)."""
    title = re.sub(r' build \d+', ' build N', title)
    title = title.replace(' build N - RUST', ' build N', 1)
    if home:
        title = title.replace(home, '~')
    return title


class Sampler:
    """Polls the status line and the window title every 100 ms on a thread
    and keeps every change, with the time since its step began; takes the
    tabs at the end of each step."""

    def __init__(self, surfaces, home=None):
        import threading
        self.surfaces, self.home = surfaces, home
        self.lock = threading.Lock()
        self.steps = []  # [{'id', 'start', 'status': [(t, v)], 'title': [(t, v)], 'tabs': [...]}]
        self.last = {'status': object(), 'title': object()}
        self.running = True
        self.thread = threading.Thread(target=self.run, daemon=True)
        self.started = False

    def step(self, ident):
        with self.lock:
            now = time.monotonic()
            self.steps.append({'id': ident, 'start': now, 'status': [], 'title': [], 'tabs': None})
            # Each step starts from what is shown when it begins.
            for kind in ('status', 'title'):
                value = self.last[kind]
                if isinstance(value, str) or value is None:
                    self.steps[-1][kind].append((0.0, value))
        if not self.started:
            self.started = True
            self.thread.start()

    def read(self):
        try:
            status = self.surfaces.status()
        except Exception as error:  # the bus can drop a node mid-read
            status = '?%s' % type(error).__name__
        title = normalise_title(self.surfaces.title(), self.home)
        return {'status': status, 'title': title}

    def run(self):
        while self.running:
            values = self.read()
            with self.lock:
                if self.steps:
                    current = self.steps[-1]
                    now = time.monotonic() - current['start']
                    for kind, value in values.items():
                        if value != self.last[kind]:
                            self.last[kind] = value
                            current[kind].append((round(now, 2), value))
            time.sleep(POLL_S)

    def end_of_step(self):
        tabs = self.surfaces.tabs()
        with self.lock:
            self.steps[-1]['tabs'] = tabs
            self.steps[-1]['end'] = round(time.monotonic() - self.steps[-1]['start'], 2)

    def stop(self):
        self.running = False
        if self.started:
            self.thread.join(2)

    def data(self):
        with self.lock:
            return [{k: v for k, v in step.items() if k != 'start'} for step in self.steps]

    def text(self):
        import json
        return json.dumps(self.data(), ensure_ascii=False, indent=1) + '\n'


def shown(changes, end):
    """[(value, seconds shown)] from [(t, value)]: one entry per value shown,
    the last one shown until the step ended (None: no length)."""
    out = []
    for i, (t, value) in enumerate(changes):
        until = changes[i + 1][0] if i + 1 < len(changes) else None
        out.append((value, None if until is None else until - t))
    # A value shown for less than one poll at the start of a step is the
    # previous step's, caught as it changed.
    return [(v, d) for i, (v, d) in enumerate(out) if not (i == 0 and d is not None and d < POLL_S / 2)]


# Status messages the C++ client shows and the Rust client does not, read as
# a cleared line on the C++ side only, and only when asked
# (--cpp-without-decided-fixes): the start of the message, and why.
EXCUSED_STATUS = {
    # C++ clears the clip's total time after every OSC update
    # (RundownMovieWidget::updateOscWidget), so FrozenRules' "not at its end"
    # never applies and a clip that ended holding its last frame alarms
    # three seconds later. Known issue 72; onair/finished-clip-is-not-frozen.
    # nick decided "fix both": a C++ build with the decided fixes
    # (oracle/decided_fixes/apply.py) shows no such line, so by default every
    # FROZEN line is compared like any other message, on both sides.
    'FROZEN: ': 'C++ known issue 72',
}


def excused(value):
    return isinstance(value, str) and any(value.startswith(p) for p in EXCUSED_STATUS)


def without_excused(entries):
    """entries with each excused message read as a cleared line (what the
    other client shows there); a value joined with one loses its length.
    Only for the C++ side of an unpatched build: a Rust FROZEN line is
    always compared."""
    out = []
    for value, seconds in entries:
        if excused(value):
            value, seconds = None, None
        if out and out[-1][0] == value:
            out[-1] = (value, None)
            continue
        out.append((value, seconds))
    return out


def compare_status(cs, rs, unpatched_cpp=False):
    """(same, excuses): the C++ and Rust status lines of one step. With
    unpatched_cpp, a C++ FROZEN line the Rust client does not show is read as
    cleared (known issue 72); the Rust side is never excused."""
    if not unpatched_cpp:
        return same_shown(cs, rs), []
    reasons = sorted({EXCUSED_STATUS[p] for v, _ in cs for p in EXCUSED_STATUS
                      if excused(v) and v.startswith(p)})
    return same_shown(without_excused(cs), rs), reasons


def same_shown(a, b):
    if [v for v, _ in a] != [v for v, _ in b]:
        return False
    return all(x is None or y is None or abs(x - y) <= TOLERANCE_S for (_, x), (_, y) in zip(a, b))


def describe(entries):
    parts = []
    for value, seconds in entries:
        text = 'cleared' if value is None else ('(clock only)' if value == '' else '"%s"' % value)
        if seconds is not None:
            text += ' %.1f s' % (round(seconds * 2) / 2)
        parts.append(text)
    return ' → '.join(parts) or '(nothing)'


# Differences the report shows but does not fail on: each is someone else's
# work or decided, with where it is tracked.
EXCUSED_TABS = {
    # The Rust dock draws a title tab over the rundown and Audio Levels
    # panels; their C++ widgets start with their own tab rows. Owned by
    # #398 (item 406).
    '[dock] ': '#398 (item 406)',
}


def write_report(args, steps, out):
    """docs/parity/status-show.md from <out>/{cpp,rust}-surfaces.txt; True
    when every step shows the same."""
    import json
    import os
    runs = {}
    for phase in ('cpp', 'rust'):
        path = os.path.join(out, '%s-surfaces.txt' % phase)
        if os.path.exists(path):
            with open(path, encoding='utf-8') as f:
                runs[phase] = {s['id']: s for s in json.load(f)}
    lines = [
        '# Status bar, window title and tabs through a show',
        '',
        'Generated by `tools/acceptance/run.py --surfaces` (work item 412). Do not edit by hand; run it again:',
        '',
        '```sh',
        'dbus-run-session -- tools/acceptance/with_atspi.sh /usr/bin/python3.12 tools/acceptance/run.py \\',
        '    --script tools/acceptance/status-show.txt --phases cpp,rust --surfaces \\',
        '    --cpp <casparcg-client>/build/Shell/casparcg-client --rust target/release/caspar-client',
        '```',
        '',
        'The show is [`tools/acceptance/status-show.txt`](../../tools/acceptance/status-show.txt). Both clients are',
        'read over AT-SPI ([`surfaces.py`](../../tools/acceptance/surfaces.py)) every 100 ms: the status line',
        'without its clock ("(clock only)" is a message with no text, "cleared" an empty line), with how long each',
        'message stayed (equal within %.1f s); the window title (build number and home folder replaced); and every' % TOLERANCE_S,
        'tab title on screen at the end of the step.',
        '',
    ]
    if set(runs) != {'cpp', 'rust'}:
        lines += ['**No result**: a client did not run (%s).' % ', '.join(sorted(runs) or ['none'])]
        _write(args.surfaces_report, lines)
        return False
    rows, details, all_same = [], [], True
    for step in steps:
        if step.id == 'quit':
            continue
        c, r = runs['cpp'].get(step.id), runs['rust'].get(step.id)
        if c is None or r is None:
            rows.append('| `%s` | %s | missing | missing | missing |' % (step.id, step.title))
            all_same = False
            continue
        cs, rs = shown(c['status'], c.get('end')), shown(r['status'], r.get('end'))
        ct = [v for _, v in c['title']]
        rt = [v for _, v in r['title']]
        ctabs, rtabs = c.get('tabs') or [], r.get('tabs') or []
        excused_tabs = [t for t in rtabs if any(t.startswith(p) for p in EXCUSED_TABS)]
        rtabs_cmp = [t for t in rtabs if t not in excused_tabs]
        ok_status, excused_status = compare_status(
            cs, rs, getattr(args, 'cpp_without_decided_fixes', False))
        ok_title, ok_tabs = ct == rt, ctabs == rtabs_cmp
        all_same &= ok_status and ok_title and ok_tabs
        mark = lambda ok: 'same' if ok else '**differs**'
        rows.append('| `%s` | %s | %s%s | %s | %s%s |' % (
            step.id, step.title, mark(ok_status),
            ' (but FROZEN: %s)' % ', '.join(excused_status) if excused_status else '',
            mark(ok_title), mark(ok_tabs),
            ' (Rust also: %s)' % ', '.join('%s, %s' % (t, next(v for p, v in EXCUSED_TABS.items()
                                                                  if t.startswith(p))) for t in excused_tabs)
            if excused_tabs else ''))
        details += ['### `%s`' % step.id, '',
                    '- Status, C++: %s' % describe(cs),
                    '- Status, Rust: same' if cs == rs else '- Status, Rust: %s' % describe(rs),
                    '- Title, C++: %s' % ' → '.join('`%s`' % t for t in ct)]
        if not ok_title:
            details.append('- Title, Rust: %s' % ' → '.join('`%s`' % t for t in rt))
        details.append('- Tabs, C++: %s' % ', '.join(ctabs))
        if not ok_tabs:
            details.append('- Tabs, Rust: %s' % ', '.join(rtabs))
        details.append('')
    import datetime
    import subprocess as sp

    def rev(where):
        try:
            return sp.run(['git', 'rev-parse', '--short=10', 'HEAD'], cwd=where, capture_output=True,
                          text=True).stdout.strip() or 'unknown'
        except OSError:
            return 'unknown'
    root = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
    cpp = getattr(args, 'cpp', None)
    cpp_root = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(cpp)))) if cpp else None
    lines += ['- Run: %s UTC' % datetime.datetime.now(datetime.timezone.utc).strftime('%Y-%m-%d %H:%M'),
              '- C++ client: `%s`' % (rev(cpp_root) if cpp_root else 'unknown'),
              '- Rust client: `%s`' % rev(root)]
    if getattr(args, 'cpp_without_decided_fixes', False):
        lines.append('- C++ built without the decided fixes: its FROZEN lines (known issue 72) are read as '
                     'cleared; the Rust lines are compared as they are')
    lines.append('')
    lines += ['**Result: %s**' % ('PASS' if all_same else 'FAIL'), '',
              '| Step | What happens | Status bar | Window title | Tabs |', '|---|---|---|---|---|']
    lines += rows + ['', '## What each client showed', ''] + details
    _write(args.surfaces_report, lines)
    return all_same


def _write(path, lines):
    import os
    os.makedirs(os.path.dirname(os.path.abspath(path)), exist_ok=True)
    with open(path, 'w', encoding='utf-8') as f:
        f.write('\n'.join(lines).rstrip() + '\n')

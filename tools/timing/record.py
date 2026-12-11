#!/usr/bin/env python3
"""Visible timing, C++ client vs Rust client, frame by frame (work item 388).

Each client runs under its own Xvfb + openbox. One scene script drives it
through XTest (python3-xlib) while ffmpeg records a region of the screen with
x11grab at 60 frames a second. x11grab stamps every frame with the wall clock,
the same clock the script stamps its events with, so the time from an event to
the first frame that shows its effect (a tooltip, a submenu, a blink) comes
straight out of the video. Frames are compared byte for byte (the cursor is not
recorded), so a change is any pixel that moved.

    python3 tools/timing/record.py --client cpp=<C++ casparcg-client> \\
        --client rust=target/release/caspar-client [--client rust-main=...] \\
        [--out target/timing] [--keep-video]

Writes <out>/timing.json and <out>/summary.md (one row per measurement, one
column per client, in milliseconds) and, with --keep-video, the .nut videos of
every scene for frame-by-frame viewing (ffplay -vf "drawtext=text=%{pts}").

Needs Xvfb, openbox, ffmpeg, sqlite3 and python3-xlib. Coordinates are those of
the default layout at 1600x1000 (the window maximised by openbox); the places
differ between the clients while the layout sweeps (items 376-383) are open, so
each scene has its own per client. A scene whose effect never shows fails
loudly rather than reporting a time.

docs/parity/visible-timing.md has the results and what each scene shows.
"""

import argparse
import hashlib
import importlib.util
import json
import os
import shutil
import signal
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))

_spec = importlib.util.spec_from_file_location('latency_run', os.path.join(ROOT, 'tools', 'latency', 'run.py'))
latency = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(latency)

FPS = 60
# Raw video is large (about 7 GB per client for the rundown scene): each
# scene's video goes once its frames are read, unless --keep-video.
KEEP_VIDEO = False
FRAME_MS = 1000.0 / FPS

# Places in the default layout, per client family ('cpp' or 'rust').
PLACES = {
    'cpp': {
        'neutral': (700, 520),
        'dot_a': (1389, 191),        # Server Status: AMCP Connection dot
        'dot_b': (1407, 191),        # Server Status: Media Data dot
        'rundown_title': (270, 44),  # menu bar: Rundown
        'mark_item': (300, 66),      # Rundown > Mark Item (a submenu)
        'find_field': (500, 73),     # Find in all rundowns
        'first_row': (700, 118),     # the rundown's first row
    },
    'rust': {
        'neutral': (800, 520),
        'dot_a': (1407, 201),
        'dot_b': (1425, 201),
        'rundown_title': (267, 44),
        'mark_item': (300, 66),
        'find_field': (600, 98),
        'first_row': (800, 150),
    },
}

# Regions recorded (x, y, w, h).
TIP_REGION = (1150, 150, 450, 160)
MENU_REGION = (0, 30, 820, 400)
RUNDOWN_REGION = (280, 60, 960, 900)


def family(kind):
    return 'cpp' if kind.startswith('cpp') else 'rust'


# --------------------------------------------------------------------------
# Input

class Input:
    """XTest on one display connection; each call returns the wall-clock time
    the event reached the X server."""

    def __init__(self):
        from Xlib import X, XK, display
        from Xlib.ext import xtest
        self.X, self.XK, self.xtest = X, XK, xtest
        self.display = display.Display()

    def _sync(self):
        self.display.sync()
        return time.time()

    def move(self, x, y):
        self.xtest.fake_input(self.display, self.X.MotionNotify, x=x, y=y)
        return self._sync()

    def button(self, pressed, number=1):
        self.xtest.fake_input(self.display, self.X.ButtonPress if pressed else self.X.ButtonRelease, number)
        return self._sync()

    def click(self, number=1):
        t = self.button(True, number)
        self.button(False, number)
        return t

    def key(self, name, pressed):
        code = self.display.keysym_to_keycode(self.XK.string_to_keysym(name))
        self.xtest.fake_input(self.display, self.X.KeyPress if pressed else self.X.KeyRelease, code)
        return self._sync()

    def tap(self, name):
        t = self.key(name, True)
        self.key(name, False)
        return t


# --------------------------------------------------------------------------
# Video

class Recording:
    """ffmpeg x11grab of one region; frames come back as (time, digest)."""

    def __init__(self, path, region):
        self.path, self.region = path, region
        x, y, w, h = region
        self.proc = subprocess.Popen(
            ['ffmpeg', '-loglevel', 'error', '-y', '-f', 'x11grab', '-framerate', str(FPS), '-draw_mouse', '0',
             '-video_size', '%dx%d' % (w, h), '-i', '%s+%d,%d' % (os.environ['DISPLAY'], x, y),
             '-copyts', '-c:v', 'rawvideo', '-f', 'nut', path],
            stdin=subprocess.PIPE, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
        time.sleep(0.8)

    def stop(self):
        time.sleep(0.3)
        try:
            self.proc.communicate(b'q', timeout=20)
        except subprocess.TimeoutExpired:
            self.proc.kill()
            self.proc.wait()
        found = frames(self.path, self.region)
        if not KEEP_VIDEO:
            os.remove(self.path)
        return found


def frames(path, region):
    _, _, w, h = region
    pts = subprocess.run(['ffprobe', '-loglevel', 'error', '-show_entries', 'packet=pts_time', '-of', 'csv=p=0', path],
                         capture_output=True, text=True, check=True).stdout.split()
    size = w * h * 4
    proc = subprocess.Popen(['ffmpeg', '-loglevel', 'error', '-i', path, '-f', 'rawvideo', '-pix_fmt', 'bgr0', '-'],
                            stdout=subprocess.PIPE)
    out = []
    for t in pts:
        data = proc.stdout.read(size)
        if len(data) < size:
            break
        out.append((float(t), hashlib.blake2b(data, digest_size=12).digest()))
    proc.stdout.close()
    proc.wait()
    return out


def changes(video, start, end):
    """Times of frames in (start, end] that differ from the frame before."""
    found = []
    for (_, a), (t, b) in zip(video, video[1:]):
        if start < t <= end and a != b:
            found.append(t)
    return found


def first_change(video, start, end, after_ms=0.0):
    found = [t for t in changes(video, start + after_ms / 1000.0, end)]
    return ms(found[0] - start) if found else None


def settle(video, start, end):
    """When the picture last changed in (start, end], from start: when the
    effect of the event was complete."""
    found = changes(video, start, end)
    return ms(found[-1] - start) if found else None


def ms(seconds):
    return round(seconds * 1000.0, 1)


# --------------------------------------------------------------------------
# Scenes. Each returns {measurement: ms or None} and raises Missing when the
# effect it waits for never shows.

class Missing(Exception):
    pass


def need(value, what):
    if value is None:
        raise Missing(what)
    return value


def scene_tooltips(inp, at, out):
    """Tooltip on a Server Status dot: first one, expiry, the next one while
    awake, the next one after resting (asleep)."""
    r = {}
    inp.move(*at['neutral'])
    time.sleep(3.0)
    rec = Recording(os.path.join(out, 'tooltips.nut'), TIP_REGION)
    t_a = inp.move(*at['dot_a'])
    time.sleep(1.5)
    video_a_end = t_a + 1.5
    # Rest on it through the expiry (10 s from the show).
    time.sleep(10.0)
    t_end_rest = time.time()
    # Show again (a move restarts the wake-up), then go to the other dot
    # half a second after it showed: awake.
    inp.move(at['dot_a'][0], at['dot_a'][1] + 1)
    time.sleep(0.9)
    t_b = inp.move(*at['dot_b'])
    time.sleep(1.0)
    # Rest 3 s on B, then back to A: asleep again.
    time.sleep(2.5)
    t_back = inp.move(*at['dot_a'])
    time.sleep(1.5)
    video = rec.stop()
    appear = need(settle(video, t_a, video_a_end), 'no tooltip on the first dot')
    r['tooltip: first one, after resting'] = appear
    hides = changes(video, t_a + appear / 1000.0 + 0.05, t_end_rest)
    r['tooltip: stays up at rest for'] = ms(hides[0] - t_a) - appear if hides else None
    r['tooltip: next widget within 2 s (awake)'] = need(settle(video, t_b, t_b + 1.0), 'no tooltip on dot B')
    r['tooltip: next widget, first change (awake)'] = first_change(video, t_b, t_b + 1.0)
    r['tooltip: next widget after 3 s rest (asleep)'] = need(settle(video, t_back, t_back + 1.5),
                                                            'no tooltip back on dot A')
    r['tooltip: old tip hides after leaving (asleep)'] = first_change(video, t_back, t_back + 1.5)
    return r


def scene_menus(inp, at, out):
    """A menu opening on a click and a submenu opening under the pointer."""
    r = {}
    inp.move(*at['neutral'])
    time.sleep(1.0)
    rec = Recording(os.path.join(out, 'menus.nut'), MENU_REGION)
    inp.move(*at['rundown_title'])
    time.sleep(0.5)
    t_open = inp.click()
    time.sleep(1.0)
    t_sub = inp.move(*at['mark_item'])
    time.sleep(1.2)
    t_close = inp.tap('Escape')
    inp.tap('Escape')
    time.sleep(0.8)
    video = rec.stop()
    r['menu: open after click, settled'] = need(settle(video, t_open, t_open + 0.9), 'no menu opened')
    r['submenu: entry lit'] = first_change(video, t_sub, t_sub + 1.1)
    r['submenu: open, settled'] = need(settle(video, t_sub, t_sub + 1.1), 'no submenu opened')
    r['menu: closed after Esc Esc, settled'] = settle(video, t_close, t_close + 0.7)
    return r


def scene_cursor(inp, at, out):
    """The text cursor in the Find field: on/off times while idle."""
    inp.move(*at['find_field'])
    inp.click()
    time.sleep(0.5)
    region = (at['find_field'][0] - 260, at['find_field'][1] - 12, 400, 24)
    rec = Recording(os.path.join(out, 'cursor.nut'), region)
    t0 = time.time()
    time.sleep(4.0)
    video = rec.stop()
    inp.tap('Escape')
    flips = changes(video, t0, t0 + 4.0)
    if len(flips) < 3:
        raise Missing('no blinking cursor')
    gaps = [ms(b - a) for a, b in zip(flips, flips[1:])]
    return {'cursor: blink half-periods (median)': sorted(gaps)[len(gaps) // 2],
            'cursor: flips in 4 s': len(flips)}


def scene_rundown_keys(inp, at, out):
    """Down in the rundown: one press at a time where the list scrolls (how
    long the row takes to come into view), then held (key repeat)."""
    r = {}
    inp.move(*at['first_row'])
    inp.click()
    time.sleep(0.5)
    rec = Recording(os.path.join(out, 'rundown-keys.nut'), RUNDOWN_REGION)
    presses = []
    for _ in range(60):
        presses.append(inp.tap('Down'))
        time.sleep(0.45)
    t_hold = inp.key('Down', True)
    time.sleep(2.0)
    t_up = inp.key('Down', False)
    time.sleep(0.6)
    video = rec.stop()
    settles = [settle(video, t, t + 0.44) for t in presses]
    settles = [s for s in settles if s is not None]
    if not settles:
        raise Missing('the rundown never changed on Down')
    # The presses that scrolled are the slow ones in an animated list; report
    # the worst and the median of the last 20 (all past the first screen).
    late = sorted(settles[-20:])
    r['rundown Down: settled (median, rows past the view)'] = late[len(late) // 2]
    r['rundown Down: settled (worst)'] = max(settles)
    held = changes(video, t_hold, t_up + 0.3)
    r['rundown held Down: first move'] = ms(held[0] - t_hold) if held else None
    r['rundown held Down: changes in 2 s'] = len(held)
    return r


SCENES = [scene_tooltips, scene_menus, scene_cursor, scene_rundown_keys]


# --------------------------------------------------------------------------
# Running a client

def rundown_file(out, rows=120):
    items = []
    for i in range(rows):
        items.append(
            '<item><type>MOVIE</type><devicename>Venue</devicename><label>Clip %d</label><name>CLIP%03d</name>'
            '<channel>1</channel><videolayer>10</videolayer><delay>0</delay><duration>0</duration>'
            '<allowgpi>false</allowgpi><allowremotetriggering>false</allowremotetriggering>'
            '<remotetriggerid></remotetriggerid><storyid></storyid><triggerbank>0</triggerbank>'
            '<transition>CUT</transition><transitionDuration>0</transitionDuration><tween>Linear</tween>'
            '<direction>RIGHT</direction><seek>0</seek><length>0</length><loop>false</loop>'
            '<freezeonload>false</freezeonload><triggeronnext>false</triggeronnext><autoplay>false</autoplay>'
            '<autoloop>false</autoloop><autoloopdelay>5</autoloopdelay><color>Transparent</color>'
            '<timecode></timecode></item>' % (i, i))
    path = os.path.join(out, 'timing-rundown.xml')
    with open(path, 'w', encoding='utf-8') as f:
        f.write('<?xml version="1.0" encoding="UTF-8"?>\n<items>' + ''.join(items) + '</items>\n')
    return path


def run_client(kind, binary, out, rundown, only):
    home = os.path.join(out, 'home-' + kind)
    latency.prepare_home(kind, binary, home, out, 0)
    log = open(os.path.join(out, '%s-client.log' % kind), 'w')
    proc = subprocess.Popen([binary, '-r', rundown], env=latency.client_env(home), stdout=log,
                            stderr=subprocess.STDOUT, start_new_session=True)
    results = {}
    try:
        window = latency.main_window()
        if window is None:
            raise SystemExit('%s: no main window within 60 s (see %s)' % (kind, log.name))
        time.sleep(4.0)
        latency.xdotool('windowactivate', '--sync', window)
        time.sleep(0.5)
        inp = Input()
        at = PLACES[family(kind)]
        scene_dir = os.path.join(out, kind)
        os.makedirs(scene_dir, exist_ok=True)
        for scene in SCENES:
            name = scene.__name__[len('scene_'):]
            if only and name not in only:
                continue
            try:
                results.update(scene(inp, at, scene_dir))
            except Missing as e:
                results['%s: FAILED' % name] = str(e)
            latency.xdotool('windowactivate', '--sync', window)
            print('%s %s done' % (kind, name), flush=True)
    finally:
        latency.stop(proc)
    return results


def report(results, path):
    kinds = list(results)
    rows = []
    for r in results.values():
        for k in r:
            if k not in rows:
                rows.append(k)
    lines = ['| Measurement (ms) | ' + ' | '.join(kinds) + ' |', '|---|' + '---|' * len(kinds)]
    for row in rows:
        cells = []
        for kind in kinds:
            v = results[kind].get(row)
            cells.append('-' if v is None else str(v))
        lines.append('| %s | %s |' % (row, ' | '.join(cells)))
    text = '\n'.join(lines) + '\n'
    with open(path, 'w', encoding='utf-8') as f:
        f.write(text)
    print(text)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--client', action='append', required=True, help='kind=binary (kind starts cpp or rust)')
    parser.add_argument('--out', default=os.path.join(ROOT, 'target', 'timing'))
    parser.add_argument('--display', default=':88')
    parser.add_argument('--scene', action='append', help='only these scenes (tooltips, menus, cursor, rundown_keys)')
    parser.add_argument('--keep-video', action='store_true')
    args = parser.parse_args()
    global KEEP_VIDEO
    KEEP_VIDEO = args.keep_video
    clients = [c.split('=', 1) for c in args.client]
    if os.path.exists(args.out):
        shutil.rmtree(args.out)
    os.makedirs(args.out)
    rundown = rundown_file(args.out)
    xvfb = subprocess.Popen(['Xvfb', args.display, '-screen', '0', '1600x1000x24', '-nolisten', 'tcp'],
                            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    os.environ['DISPLAY'] = args.display
    time.sleep(1.0)
    wm = subprocess.Popen(['openbox'], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    time.sleep(0.5)
    results = {}
    try:
        for kind, binary in clients:
            results[kind] = run_client(kind, os.path.abspath(binary), args.out, rundown, args.scene)
    finally:
        wm.terminate()
        xvfb.send_signal(signal.SIGTERM)
    with open(os.path.join(args.out, 'timing.json'), 'w', encoding='utf-8') as f:
        json.dump(results, f, indent=1)
    report(results, os.path.join(args.out, 'summary.md'))
    failed = [k for r in results.values() for k in r if k.endswith('FAILED')]
    return 1 if failed else 0


if __name__ == '__main__':
    sys.exit(main())

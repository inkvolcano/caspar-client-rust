"""Read the window chrome a client gives the X server, layout by layout
(item 383): the title, WM_CLASS, the minimum size it asks for, and the icon
sizes in _NET_WM_ICON.

    chrome_probe.py CLIENT_BINARY [LAYOUT ...]

Uses capture.py's data (the smoke server and rundown, a fresh home and
database). DISPLAY must be an Xvfb screen of at least 1600x1000. LAYOUT names
are the keys of LAYOUTS below (all of them by default), "only:<Panel>" for
one panel alone in a column beside the rundown, or "rows:Name=Value;..."
for any configuration rows. Prints one JSON line
per layout; compare the C++ and the Rust lines with chrome_compare.py, or
paste the C++ ones into crates/caspar-ui/tests/golden/window_chrome.json.
"""
import json
import os
import shutil
import signal
import subprocess
import sys
import tempfile
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import capture  # noqa: E402

from Xlib import display  # noqa: E402

# Configuration rows per layout. The default is the schema's.
LAYOUTS = {
    "default": {},
    "one-column": {"LayoutColumnOrder": "mainwindow"},
    "rundown-left": {"LayoutColumnOrder": "mainwindow,panel1,panel2"},
    "three-side": {
        "LayoutColumnOrder": "panel1,mainwindow,panel2,panel3",
        "LayoutPanel3": "Clock,ServerStatus",
    },
    "simple-mode": {"SimpleMode": "true"},
    "panel1-only": {"LayoutColumnOrder": "panel1,mainwindow"},
    "panel2-only": {"LayoutColumnOrder": "mainwindow,panel2"},
}


def properties(win):
    d = display.Display()
    w = d.create_resource_object("window", int(win))

    def prop(name):
        p = w.get_full_property(d.intern_atom(name), 0)
        return p.value if p else None

    hints = w.get_wm_normal_hints()
    icon = list(prop("_NET_WM_ICON") or [])
    sizes, i = [], 0
    while i + 1 < len(icon):
        sizes.append([icon[i], icon[i + 1]])
        i += 2 + icon[i] * icon[i + 1]
    wm_class = w.get_wm_class()
    name = prop("_NET_WM_NAME")
    return {
        "title": name.decode() if isinstance(name, bytes) else name,
        "wm_class": list(wm_class) if wm_class else None,
        "min_size": [hints.min_width, hints.min_height] if hints else None,
        "icon_sizes": sizes,
    }


def main():
    binary = sys.argv[1]
    names = sys.argv[2:] or list(LAYOUTS)
    work = tempfile.mkdtemp(prefix="caspar-chrome-")
    home = os.path.join(work, "home")
    os.makedirs(home)
    db_path = os.path.join(work, "Database.s3db")
    port = capture.free_port()
    env = dict(os.environ, HOME=home, QT_QPA_PLATFORM="xcb", LANG="C.UTF-8", LC_ALL="C.UTF-8",
               TZ="UTC", QT_SCALE_FACTOR="1", QT_AUTO_SCREEN_SCALE_FACTOR="0",
               WINIT_X11_SCALE_FACTOR="1")
    env.pop("WAYLAND_DISPLAY", None)
    first = subprocess.Popen([binary, "--sqlitepath", db_path], env=env,
                             stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    capture.window_id()
    time.sleep(3)
    first.send_signal(signal.SIGTERM)
    first.wait(30)
    try:
        for name in names:
            for marker in ("starting.marker", "running.marker"):
                path = os.path.join(home, ".CasparCG", "Client", marker)
                if os.path.exists(path):
                    os.remove(path)
            rows = {"HideWhatsNew": "true", "StartFullscreen": "false",
                    "LayoutColumnOrder": "panel1,mainwindow,panel2", "LayoutPanel3": "",
                    "SimpleMode": "false"}
            if name.startswith("only:"):
                # One panel alone in a column beside the rundown.
                rows.update({"LayoutColumnOrder": "mainwindow,panel2", "LayoutPanel2": name[5:]})
            elif name.startswith("rows:"):
                # rows:Name=Value,Name=Value (values without commas).
                rows.update(dict(kv.split("=", 1) for kv in name[5:].split(";")))
            else:
                rows.update(LAYOUTS[name])
            capture.set_rows(db_path, rows, port)
            client = subprocess.Popen([binary, "--sqlitepath", db_path], env=env,
                                      stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            try:
                win = capture.window_id()
                time.sleep(float(os.environ.get("SETTLE", "6")))
                print(json.dumps(dict(layout=name, **properties(win))), flush=True)
            finally:
                client.send_signal(signal.SIGTERM)
                try:
                    client.wait(15)
                except subprocess.TimeoutExpired:
                    client.kill()
                    client.wait()
    finally:
        shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    main()

#!/usr/bin/env python3
"""Widget geometry of the main window, C++ vs Rust (item 407).

    run.py CPP_BINARY RUST_BINARY OUT_DIR [SCENE ...]

Each scene in scenes.txt (`name theme scale [Key=Value ...]`) starts both
clients on the same database (the smoke server and rundown of
tests/visual/window-chrome/capture.py), at the original form's 1460x950
times the scale, and keeps what each says its widgets are:

* C++: probe.cpp preloaded (GEOMETRY_OUT, GEOMETRY_MS), every visible widget
  of the QMainWindow with class, objectName, text and rect;
* Rust: CASPAR_GEOMETRY_DUMP (crates/caspar-ui/src/geometry_dump.rs), every
  AccessKit node with role, text and rect.

Writes OUT_DIR/{cpp,rust}/<scene>.json; compare.py reads them. Needs DISPLAY
(an Xvfb screen of at least 3650x2375 for 250 %, run.sh starts one), g++ and
the Qt 6 development package for the probe.
"""
import os
import shutil
import signal
import subprocess
import sys
import tempfile
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", "..", ".."))
sys.path.insert(0, os.path.join(ROOT, "tests", "visual", "window-chrome"))
import capture  # noqa: E402  (free_port, window_id, set_rows, paths)

WIDTH, HEIGHT = 1460, 950
SETTLE = float(os.environ.get("SETTLE", "8"))


def read_scenes(path):
    scenes = []
    with open(path, encoding="utf-8") as f:
        for raw in f:
            line = raw.split("#", 1)[0].strip()
            if not line:
                continue
            words = line.split()
            rows = dict(w.partition("=")[::2] for w in words[3:])
            scenes.append({"name": words[0], "theme": words[1], "scale": float(words[2]), "rows": rows})
    return scenes


def build_probe(out_dir):
    lib = os.path.join(out_dir, "libgeometry.so")
    flags = subprocess.run(["pkg-config", "--cflags", "--libs", "Qt6Widgets"],
                           capture_output=True, text=True, check=True).stdout.split()
    subprocess.run(["g++", "-shared", "-fPIC", "-O1", "-o", lib, os.path.join(HERE, "probe.cpp")] + flags,
                   check=True)
    return lib


def run_one(kind, binary, scene, work, db_template, rundown, out, probe, amcp_port):
    home = os.path.join(work, kind + "-home")
    shutil.rmtree(home, ignore_errors=True)
    shutil.copytree(os.path.join(work, "home"), home)
    db = os.path.join(work, kind + ".s3db")
    shutil.copy(db_template, db)
    capture.set_rows(db, dict({"HideWhatsNew": "true", "StartFullscreen": "false"},
                              Theme=scene["theme"], **scene["rows"]), amcp_port)
    scale = scene["scale"]
    env = dict(os.environ, HOME=home, QT_QPA_PLATFORM="xcb", LANG="C.UTF-8", LC_ALL="C.UTF-8", TZ="UTC",
               QT_SCALE_FACTOR=str(scale), QT_AUTO_SCREEN_SCALE_FACTOR="0",
               WINIT_X11_SCALE_FACTOR=str(scale))
    dump = os.path.join(work, kind + ".json")
    if os.path.exists(dump):
        os.remove(dump)
    if kind == "cpp":
        env.update(LD_PRELOAD=probe, GEOMETRY_OUT=dump, GEOMETRY_MS=str(int((SETTLE + 6) * 1000)))
    else:
        env.update(CASPAR_GEOMETRY_DUMP=dump)
    client = subprocess.Popen([binary, "--sqlitepath", db, "--rundown", rundown], env=env,
                              stdout=open(out + ".log", "w"), stderr=subprocess.STDOUT)
    try:
        win = capture.window_id()
        subprocess.run(["xdotool", "windowmove", win, "0", "0"], check=False)
        subprocess.run(["xdotool", "windowsize", win, str(round(WIDTH * scale)), str(round(HEIGHT * scale))],
                       check=False)
        # Pointer on the empty part of the rundown: no hover anywhere.
        subprocess.run(["xdotool", "mousemove", str(round(740 * scale)), str(round(700 * scale))], check=False)
        deadline = time.time() + SETTLE + 20
        time.sleep(SETTLE)
        while not os.path.exists(dump) and time.time() < deadline:
            time.sleep(0.5)
        if kind == "rust":
            # Rewritten whenever a widget moves: take it once it stays put.
            time.sleep(1.5)
        shutil.copy(dump, out + ".json")
    finally:
        client.send_signal(signal.SIGTERM)
        try:
            client.wait(15)
        except subprocess.TimeoutExpired:
            client.kill()
            client.wait()


def main():
    cpp, rust, out_dir = sys.argv[1:4]
    only = set(sys.argv[4:])
    out_dir = os.path.abspath(out_dir)
    for kind in ("cpp", "rust"):
        os.makedirs(os.path.join(out_dir, kind), exist_ok=True)
    probe = build_probe(out_dir)
    work = tempfile.mkdtemp(prefix="caspar-geometry-")
    os.makedirs(os.path.join(work, "home"))
    db_template = os.path.join(work, "Database.s3db")
    rundown = os.path.join(work, "smoke.xml")
    shutil.copy(os.path.join(capture.FIXTURES, "smoke.xml"), rundown)
    amcp_port = capture.free_port()
    server = subprocess.Popen([sys.executable, os.path.join(capture.SMOKE, "fake_server.py"), str(amcp_port),
                               os.path.join(work, "server.log")], stdout=subprocess.PIPE, text=True)
    server.stdout.readline()
    try:
        # The C++ client makes the database both start from.
        env = dict(os.environ, HOME=os.path.join(work, "home"), QT_QPA_PLATFORM="xcb")
        first = subprocess.Popen([cpp, "--sqlitepath", db_template], env=env,
                                 stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        capture.window_id()
        time.sleep(3)
        first.send_signal(signal.SIGTERM)
        first.wait(30)
        for marker in ("starting.marker", "running.marker"):
            path = os.path.join(work, "home", ".CasparCG", "Client", marker)
            if os.path.exists(path):
                os.remove(path)
        for scene in read_scenes(os.environ.get("SCENES", os.path.join(HERE, "scenes.txt"))):
            if only and scene["name"] not in only:
                continue
            for kind, binary in (("cpp", cpp), ("rust", rust)):
                run_one(kind, binary, scene, work, db_template, rundown,
                        os.path.join(out_dir, kind, scene["name"]), probe, amcp_port)
            print(scene["name"], flush=True)
    finally:
        server.kill()
        shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    main()

#!/usr/bin/env python3
"""Measures the packaged client window in the C++ client's PERFORMANCE.md
scenarios (work item 119): idle CPU, frame time, memory and startup to the
first frame.

    cargo build --release -p caspar-client -p caspar-perf
    target/release/perf-fixtures /tmp/perf-fixtures
    python3 tools/perf/shell-scenario.py [--seconds 20] [--client target/release/casparcg-client]

Linux only (it reads /proc). It starts its own Xvfb unless DISPLAY is set and
--no-xvfb is given, and runs the client in a throwaway HOME, so nothing of the
user's own client is touched.

Scenarios, each after a warm-up:
  empty     a fresh database, no server, nothing open
  loaded    a 2,000-item rundown open (--rundown) and one server whose CLS
            lists 10,000 clips, connected; nothing moving
  osc       as loaded, with the server's OSC at 50 Hz: two channels, two
            playing layers each, file time/frame/name and the eight-channel
            audio volume per channel in every bundle

Per scenario it reports CPU (% of one core, user + system, from
/proc/<pid>/stat), frames a second, the window's own time per frame
(median / p95 / max, from CASPARCG_FRAME_STATS), eframe's CPU per frame
(ui + tessellation + paint), resident memory at the end and its peak, and
the startup line the client logs. The window's frame watchdog
(CASPARCG_FRAME_WATCHDOG_FILE, caspar-log watchdog) is on in every scenario;
each frame over 50 ms after the warm-up is counted and printed with the part
of the frame that ran long. --fail-on-long-frames N exits 1 when a scenario
has more than N of them.
"""

import argparse
import os
import shutil
import signal
import socket
import sqlite3
import statistics
import struct
import subprocess
import sys
import tempfile
import threading
import time

TICKS = os.sysconf("SC_CLK_TCK")
AMCP_PORT = 15250
OSC_PORT = 6250  # the client's default OscMonitorPort


# --- a CasparCG server, just enough of it -----------------------------------

def fake_server(cls_reply: bytes, stop: threading.Event):
    listener = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    listener.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    listener.bind(("127.0.0.1", AMCP_PORT))
    listener.listen(4)
    listener.settimeout(0.2)
    replies = {
        "VERSION SERVER": b"201 VERSION OK\r\n2.4.0 Stable\r\n",
        "INFO": b"200 INFO OK\r\n1 1080i5000 PLAYING\r\n2 1080i5000 PLAYING\r\n\r\n",
        "CLS": cls_reply,
        "TLS": b"200 TLS OK\r\n\r\n",
        "DATA LIST": b"200 DATA LIST OK\r\n\r\n",
        "THUMBNAIL LIST": b"200 THUMBNAIL LIST OK\r\n\r\n",
    }

    def serve(conn):
        buf = b""
        conn.settimeout(0.2)
        while not stop.is_set():
            try:
                chunk = conn.recv(65536)
            except socket.timeout:
                continue
            except OSError:
                return
            if not chunk:
                return
            buf += chunk
            while b"\r\n" in buf:
                line, buf = buf.split(b"\r\n", 1)
                text = line.decode("utf-8", "replace").strip()
                reply = replies.get(text)
                if reply is None:
                    reply = b"202 OK\r\n" if text else b""
                try:
                    conn.sendall(reply)
                except OSError:
                    return

    while not stop.is_set():
        try:
            conn, _ = listener.accept()
        except socket.timeout:
            continue
        threading.Thread(target=serve, args=(conn,), daemon=True).start()
    listener.close()


# --- OSC ---------------------------------------------------------------------

def osc_string(s: str) -> bytes:
    b = s.encode() + b"\0"
    return b + b"\0" * (-len(b) % 4)


def osc_message(address: str, *args) -> bytes:
    tags = ","
    data = b""
    for a in args:
        if isinstance(a, float):
            tags += "f"
            data += struct.pack(">f", a)
        elif isinstance(a, int):
            tags += "i"
            data += struct.pack(">i", a)
        else:
            tags += "s"
            data += osc_string(a)
    return osc_string(address) + osc_string(tags) + data


def osc_bundle(messages) -> bytes:
    out = b"#bundle\0" + struct.pack(">Q", 1)
    for m in messages:
        out += struct.pack(">i", len(m)) + m
    return out


def osc_sender(stop: threading.Event, rate_hz: float = 50.0):
    sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    frame = 0
    period = 1.0 / rate_hz
    next_at = time.monotonic()
    while not stop.is_set():
        messages = []
        for channel in (1, 2):
            for layer in (10, 20):
                base = f"/channel/{channel}/stage/layer/{layer}/foreground"
                messages.append(osc_message(f"{base}/file/time", frame / 50.0, 600.0))
                messages.append(osc_message(f"{base}/file/frame", frame, 30000))
                messages.append(osc_message(f"{base}/file/name", f"SHOW/CLIP {layer}"))
                messages.append(osc_message(f"{base}/paused", "false"))
            levels = [int((2 ** 31 - 1) * 10 ** ((-30.0 + 2.0 * ((frame + a) % 10)) / 20.0))
                      for a in range(8)]
            messages.append(osc_message(f"/channel/{channel}/mixer/audio/volume", *levels))
        try:
            sock.sendto(osc_bundle(messages), ("127.0.0.1", OSC_PORT))
        except OSError:
            pass
        frame += 1
        next_at += period
        delay = next_at - time.monotonic()
        if delay > 0:
            time.sleep(delay)


# --- the client --------------------------------------------------------------

def proc_cpu_ticks(pid: int) -> int:
    with open(f"/proc/{pid}/stat") as f:
        fields = f.read().rsplit(")", 1)[1].split()
    return int(fields[11]) + int(fields[12])  # utime + stime


def proc_memory(pid: int):
    rss = hwm = 0
    with open(f"/proc/{pid}/status") as f:
        for line in f:
            if line.startswith("VmRSS:"):
                rss = int(line.split()[1])
            elif line.startswith("VmHWM:"):
                hwm = int(line.split()[1])
    return rss / 1024.0, hwm / 1024.0


def read_frames(path: str):
    frames = []
    try:
        with open(path) as f:
            for line in f:
                parts = line.split()
                if len(parts) >= 3:
                    frames.append((int(parts[0]), int(parts[1]), int(parts[2]),
                                   parts[3] if len(parts) > 3 else "",
                                   parts[4] if len(parts) > 4 else "-"))
    except FileNotFoundError:
        pass
    return frames


def read_lines(path: str):
    try:
        with open(path, encoding="utf-8", errors="replace") as f:
            return f.read().splitlines()
    except OSError:
        return []


def startup_line(home: str):
    logs = os.path.join(home, ".CasparCG", "Client", "Logs")
    if not os.path.isdir(logs):
        return None
    found = None  # the last start's: the database was made by an earlier one
    for name in sorted(os.listdir(logs)):
        with open(os.path.join(logs, name), errors="replace") as f:
            for line in f:
                if "Starting the client took" in line:
                    found = line.split("] ", 3)[-1].strip()
    return found


def percentile(values, p):
    if not values:
        return 0.0
    ordered = sorted(values)
    k = min(len(ordered) - 1, max(0, int(round(p / 100.0 * (len(ordered) - 1)))))
    return ordered[k]


def run_client(args, home, db, rundown, warmup, seconds, env_extra=None):
    stats = os.path.join(home, "frames.txt")
    watchdog = os.path.join(home, "frame-watchdog.txt")
    env = dict(os.environ, HOME=home, CASPARCG_FRAME_STATS=stats,
               CASPARCG_FRAME_WATCHDOG_FILE=watchdog)
    env.update(env_extra or {})
    cmd = [args.client, "--sqlitepath", db]
    if rundown:
        cmd += ["--rundown", rundown]
    proc = subprocess.Popen(cmd, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    started = time.monotonic()
    first_frame = None
    while time.monotonic() - started < 60:
        frames = read_frames(stats)
        if frames:
            first_frame = frames[0][0]
            break
        if proc.poll() is not None:
            raise SystemExit(f"the client exited with {proc.returncode}")
        time.sleep(0.1)
    time.sleep(max(0.0, warmup - (time.monotonic() - started)))
    t0 = time.monotonic()
    c0 = proc_cpu_ticks(proc.pid)
    n0 = len(read_frames(stats))
    w0 = len(read_lines(watchdog))
    time.sleep(seconds)
    t1 = time.monotonic()
    c1 = proc_cpu_ticks(proc.pid)
    rss, hwm = proc_memory(proc.pid)
    proc.send_signal(signal.SIGTERM)
    try:
        proc.wait(10)
    except subprocess.TimeoutExpired:
        proc.kill()
        proc.wait()
    frames = read_frames(stats)[n0:]
    watched = read_lines(watchdog)[w0:]
    try:
        with sqlite3.connect(db) as conn:
            clips = conn.execute("SELECT COUNT(*) FROM Library").fetchone()[0]
    except sqlite3.Error:
        clips = -1
    window = [f[1] / 1000.0 for f in frames]
    cpu = [f[2] / 1000.0 for f in frames if f[2] > 0]
    causes = {}
    for f in frames:
        for cause in f[3].split(";"):
            if cause:
                causes[cause] = causes.get(cause, 0) + 1
    panels = {}
    for f in frames:
        if f[4] == "-":
            continue
        for entry in f[4].split(","):
            name, _, us = entry.rpartition("=")
            panels.setdefault(name, []).append(int(us) / 1000.0)
    return {
        "panels": sorted(((n, statistics.median(v)) for n, v in panels.items()),
                         key=lambda kv: -kv[1])[:12],
        "causes": sorted(causes.items(), key=lambda kv: -kv[1])[:12],
        "cpu_pct": 100.0 * (c1 - c0) / TICKS / (t1 - t0),
        "fps": len(frames) / (t1 - t0),
        "ui_med": statistics.median(window) if window else 0.0,
        "ui_p95": percentile(window, 95),
        "ui_max": max(window) if window else 0.0,
        "frame_med": statistics.median(cpu) if cpu else 0.0,
        "frame_p95": percentile(cpu, 95),
        "rss": rss,
        "hwm": hwm,
        "first_frame_ms": first_frame,
        "clips": clips,
        "startup": startup_line(home),
        "long_frames": [l for l in watched if l.startswith("long frame:")],
        "stalls": [l for l in watched if l.startswith("stalled frame:")],
    }


def prepare_database(args, home, db):
    """A database the client made itself, with one server added."""
    env = dict(os.environ, HOME=home)
    proc = subprocess.Popen([args.client, "--sqlitepath", db], env=env,
                            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    deadline = time.monotonic() + 30
    while time.monotonic() < deadline:
        time.sleep(0.5)
        try:
            with sqlite3.connect(db) as conn:
                conn.execute("SELECT COUNT(*) FROM Device").fetchone()
            break
        except sqlite3.Error:
            continue
    time.sleep(2)
    proc.send_signal(signal.SIGTERM)
    try:
        proc.wait(10)
    except subprocess.TimeoutExpired:
        proc.kill()
        proc.wait()


def hide_whats_new(db):
    """What's New opens ten seconds into a first start (a fresh HOME always
    is one) and costs ~4.6 ms a frame while up; an operator closes it, so the
    scenarios start with its tick off."""
    with sqlite3.connect(db) as conn:
        conn.execute("DELETE FROM Configuration WHERE Name = 'HideWhatsNew'")
        conn.execute("INSERT INTO Configuration (Name, Value) VALUES ('HideWhatsNew', 'true')")


def add_server(db):
    with sqlite3.connect(db) as conn:
        conn.execute(
            "INSERT INTO Device (Name, Address, Port, Username, Password, Description, Version, "
            "Shadow, Channels, ChannelFormats, PreviewChannel, LockedChannel, TemplatePath, "
            "MediaPath, ServerPath) VALUES ('Server A', '127.0.0.1', ?, '', '', '', '', 'No', 2, "
            "'1080i5000,1080i5000', 0, 0, '', '', '')", (AMCP_PORT,))


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--client", default="target/release/casparcg-client")
    parser.add_argument("--fixtures", default="/tmp/perf-fixtures")
    parser.add_argument("--seconds", type=float, default=20.0)
    parser.add_argument("--warmup", type=float, default=10.0)
    parser.add_argument("--only", nargs="*", default=["empty", "loaded", "osc"])
    parser.add_argument("--no-xvfb", action="store_true")
    parser.add_argument("--label", default="")
    parser.add_argument("--fail-on-long-frames", type=int, default=None,
                        help="exit 1 when a scenario has more frames over 50 ms")
    parser.add_argument("--causes", action="store_true",
                        help="list what asked for the frames (egui's repaint causes)")
    args = parser.parse_args()
    args.client = os.path.abspath(args.client)

    xvfb = None
    if not args.no_xvfb:
        xvfb = subprocess.Popen(["Xvfb", ":97", "-screen", "0", "1920x1080x24"],
                                stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        os.environ["DISPLAY"] = ":97"
        os.environ.pop("WAYLAND_DISPLAY", None)
        time.sleep(1)

    cls_reply = open(os.path.join(args.fixtures, "cls_library.bin"), "rb").read()
    rundown = os.path.abspath(os.path.join(args.fixtures, "rundown.xml"))
    results = {}
    try:
        for scenario in args.only:
            home = tempfile.mkdtemp(prefix=f"shell-{scenario}-")
            db = os.path.join(home, "client.s3db")
            prepare_database(args, home, db)
            hide_whats_new(db)
            stop = threading.Event()
            threads = []
            if scenario in ("loaded", "osc"):
                add_server(db)
                threads.append(threading.Thread(target=fake_server, args=(cls_reply, stop), daemon=True))
            if scenario == "osc":
                threads.append(threading.Thread(target=osc_sender, args=(stop,), daemon=True))
            for t in threads:
                t.start()
            try:
                results[scenario] = run_client(
                    args, home, db, rundown if scenario != "empty" else None,
                    args.warmup, args.seconds)
            finally:
                stop.set()
                for t in threads:
                    t.join(2)
            shutil.rmtree(home, ignore_errors=True)
            time.sleep(1)
    finally:
        if xvfb:
            xvfb.terminate()

    label = f" ({args.label})" if args.label else ""
    print(f"| Scenario{label} | CPU | Frames/s | Window ms/frame (med / p95 / max) "
          f"| Frame CPU ms (med / p95) | RSS MB (end / peak) | First frame | Frames > 50 ms |")
    print("|---|---:|---:|---:|---:|---:|---:|---:|")
    for name, r in results.items():
        print(f"| {name} | {r['cpu_pct']:.1f} % | {r['fps']:.1f} "
              f"| {r['ui_med']:.2f} / {r['ui_p95']:.2f} / {r['ui_max']:.1f} "
              f"| {r['frame_med']:.2f} / {r['frame_p95']:.2f} "
              f"| {r['rss']:.0f} / {r['hwm']:.0f} | {r['first_frame_ms']} ms "
              f"| {len(r['long_frames'])} |")
    for name, r in results.items():
        print(f"{name}: {r['startup']}; {r['clips']} clips in the Library")
        if args.causes:
            for cause, count in r["causes"]:
                print(f"    {count:6d}  {cause}")
            for panel, ms in r["panels"]:
                print(f"    {ms:6.2f} ms  {panel} (median per frame)")
        for line in (r["stalls"] + r["long_frames"])[:20]:
            print(f"    {line}")
    if args.fail_on_long_frames is not None:
        worst = max((len(r["long_frames"]) for r in results.values()), default=0)
        if worst > args.fail_on_long_frames:
            print(f"more than {args.fail_on_long_frames} frames over 50 ms in a scenario")
            sys.exit(1)


if __name__ == "__main__":
    sys.exit(main())

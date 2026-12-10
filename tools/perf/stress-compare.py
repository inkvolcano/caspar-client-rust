#!/usr/bin/env python3
"""The large-show stress (work item 149) on the C++ client and the Rust
client, measured the same way from outside the process.

    cargo build --release -p caspar-ui --example stress_show
    python3 tools/perf/stress-compare.py --cpp <build>/Shell/casparcg-client \
        [--rust target/release/examples/stress_show] [--seconds 20]

Linux only: it starts Xvfb and openbox, reads /proc and talks to the X server
through libX11 (ctypes). Needs xdotool.

`stress_show --serve` runs the show for both clients: eight fake CasparCG
servers on 127.0.0.2-9 listing 50,000 clips between them and sending OSC at
50 Hz, a database with the servers in it, and ten 2,000-item rundown files.
The C++ client opens nine of the files as tabs with Ctrl+O (it keeps at
most ten tabs and starts with an empty one); the
Rust window (`stress_show --hold`) builds the same ten rundowns in memory,
since its tab bar is not wired yet, and shows one.

Each client, after it settles:
  osc     nothing touched, OSC from all servers: CPU, memory, threads
  keys    a Down arrow in the rundown every 250 ms: the time from the key
          (XTest) to the first change on screen in the rundown's rows
          (polled with XGetImage), so both clients are timed to pixels.

Prints a markdown table.
"""

import argparse
import ctypes
import ctypes.util
import os
import shutil
import signal
import statistics
import subprocess
import sys
import tempfile
import time
import zlib

TICKS = os.sysconf("SC_CLK_TCK")
DISPLAY = ":98"


# --- X --------------------------------------------------------------------------

class X:
    """Just enough libX11: grab a region of the root window."""

    def __init__(self):
        lib = ctypes.util.find_library("X11")
        if not lib:
            raise SystemExit("libX11 not found")
        x = ctypes.cdll.LoadLibrary(lib)
        x.XOpenDisplay.restype = ctypes.c_void_p
        x.XOpenDisplay.argtypes = [ctypes.c_char_p]
        x.XDefaultRootWindow.restype = ctypes.c_ulong
        x.XDefaultRootWindow.argtypes = [ctypes.c_void_p]
        x.XGetImage.restype = ctypes.c_void_p
        x.XGetImage.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.c_int, ctypes.c_int,
                                ctypes.c_uint, ctypes.c_uint, ctypes.c_ulong, ctypes.c_int]
        x.XDestroyImage = None
        x.XFree.argtypes = [ctypes.c_void_p]
        self.x = x
        self.display = x.XOpenDisplay(DISPLAY.encode())
        if not self.display:
            raise SystemExit(f"cannot open {DISPLAY}")
        self.root = x.XDefaultRootWindow(self.display)

    def grab(self, rect):
        """A checksum of the pixels in (x, y, w, h)."""
        x, y, w, h = rect
        image = self.x.XGetImage(self.display, self.root, x, y, w, h, 0xFFFFFFFF, 2)  # ZPixmap
        if not image:
            return 0
        # XImage: width, height, xoffset, format, data*, ... bytes_per_line at a
        # fixed offset; read data and bytes_per_line from the struct.
        class XImage(ctypes.Structure):
            _fields_ = [("width", ctypes.c_int), ("height", ctypes.c_int),
                        ("xoffset", ctypes.c_int), ("format", ctypes.c_int),
                        ("data", ctypes.c_void_p), ("byte_order", ctypes.c_int),
                        ("bitmap_unit", ctypes.c_int), ("bitmap_bit_order", ctypes.c_int),
                        ("bitmap_pad", ctypes.c_int), ("depth", ctypes.c_int),
                        ("bytes_per_line", ctypes.c_int), ("bits_per_pixel", ctypes.c_int)]
        img = XImage.from_address(image)
        data = ctypes.string_at(img.data, img.bytes_per_line * img.height)
        crc = zlib.crc32(data)
        # XDestroyImage is a macro: free the data, then the struct.
        self.x.XFree(img.data)
        self.x.XFree(image)
        return crc


def xdotool(*args):
    subprocess.run(["xdotool", *args], check=False,
                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def find_window(pid, timeout=180):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        out = subprocess.run(["xdotool", "search", "--onlyvisible", "--pid", str(pid)],
                             capture_output=True, text=True).stdout.split()
        if out:
            return out[-1]
        time.sleep(0.3)
    return None


def main_window(pid):
    """The client's biggest visible window (not a dialog)."""
    best, area = None, -1
    out = subprocess.run(["xdotool", "search", "--onlyvisible", "--pid", str(pid)],
                         capture_output=True, text=True).stdout.split()
    for window in out:
        try:
            _, _, w, h = window_geometry(window)
        except (KeyError, ValueError):
            continue
        if w * h > area:
            best, area = window, w * h
    return best


def window_geometry(window):
    out = subprocess.run(["xdotool", "getwindowgeometry", "--shell", window],
                         capture_output=True, text=True).stdout
    values = dict(line.split("=", 1) for line in out.split() if "=" in line)
    return int(values["X"]), int(values["Y"]), int(values["WIDTH"]), int(values["HEIGHT"])


# --- the process ----------------------------------------------------------------

def proc_cpu_ticks(pid):
    with open(f"/proc/{pid}/stat") as f:
        fields = f.read().rsplit(")", 1)[1].split()
    return int(fields[11]) + int(fields[12])


def proc_status(pid):
    out = {}
    with open(f"/proc/{pid}/status") as f:
        for line in f:
            key, _, value = line.partition(":")
            out[key] = value.strip()
    return out


def mb(field):
    return int(field.split()[0]) / 1024.0


def settle(pid, quiet_pct=None, longest=90):
    """Waits until a 2-second window of CPU use is within 15 % of the one
    before (the client has done its start-up work)."""
    start = time.monotonic()
    last = None
    while time.monotonic() - start < longest:
        c0 = proc_cpu_ticks(pid)
        time.sleep(2)
        pct = 100.0 * (proc_cpu_ticks(pid) - c0) / TICKS / 2
        if last is not None and abs(pct - last) < max(15.0, 0.15 * last):
            return time.monotonic() - start
        last = pct
    return time.monotonic() - start


def measure_idle(pid, seconds):
    c0, t0 = proc_cpu_ticks(pid), time.monotonic()
    time.sleep(seconds)
    c1, t1 = proc_cpu_ticks(pid), time.monotonic()
    st = proc_status(pid)
    return {
        "cpu": 100.0 * (c1 - c0) / TICKS / (t1 - t0),
        "rss": mb(st["VmRSS"]),
        "hwm": mb(st["VmHWM"]),
        "threads": int(st["Threads"]),
    }


def measure_keys(x, pid, region, count, every):
    latencies = []
    misses = 0
    c0, t0 = proc_cpu_ticks(pid), time.monotonic()
    for _ in range(count):
        before = x.grab(region)
        sent = time.monotonic()
        xdotool("key", "Down")
        changed = None
        while time.monotonic() - sent < 1.0:
            if x.grab(region) != before:
                changed = time.monotonic()
                break
        if changed is None:
            misses += 1
        else:
            latencies.append((changed - sent) * 1000.0)
        rest = every - (time.monotonic() - sent)
        if rest > 0:
            time.sleep(rest)
    c1, t1 = proc_cpu_ticks(pid), time.monotonic()
    return latencies, misses, 100.0 * (c1 - c0) / TICKS / (t1 - t0)


def wait_for_window(title, timeout):
    deadline = time.monotonic() + timeout
    while True:
        out = subprocess.run(["xdotool", "search", "--onlyvisible", "--name", title],
                             capture_output=True, text=True).stdout.split()
        if out:
            return out[-1]
        if time.monotonic() >= deadline:
            return None
        time.sleep(0.2)


def log_lines(home, text):
    logs = os.path.join(home, ".CasparCG", "Client", "Logs")
    out = []
    if os.path.isdir(logs):
        for name in sorted(os.listdir(logs)):
            with open(os.path.join(logs, name), errors="replace") as f:
                out.extend(line for line in f if text in line)
    return out


def building_lines(home):
    """The original's "Building N rundown items took M ms" lines so far: M
    for each rundown opened."""
    logs = os.path.join(home, ".CasparCG", "Client", "Logs")
    out = []
    if os.path.isdir(logs):
        for name in sorted(os.listdir(logs)):
            with open(os.path.join(logs, name), errors="replace") as f:
                for line in f:
                    if "rundown items took" in line:
                        out.append(int(line.rsplit("took", 1)[1].split()[0]))
    return out


def pct(values, p):
    if not values:
        return float("nan")
    v = sorted(values)
    return v[min(len(v) - 1, int(round(p / 100.0 * (len(v) - 1))))]


# --- the run --------------------------------------------------------------------

def run_client(name, cmd, env, x, args, serve_dir, open_tabs):
    proc = subprocess.Popen(cmd, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    started = time.monotonic()
    try:
        window = find_window(proc.pid)
        if window is None:
            raise SystemExit(f"{name}: no window")
        xdotool("windowactivate", "--sync", window)
        xdotool("windowsize", "--sync", window, "1460", "950")
        xdotool("windowmove", "--sync", window, "0", "0")
        time.sleep(2)
        open_seconds = None
        build_ms = []
        if open_tabs:
            # The window is up before the client has started: wait for its
            # startup line, then open the rundowns one by one with Ctrl+O.
            deadline = time.monotonic() + 120
            while not log_lines(env["HOME"], "Starting the client took") and time.monotonic() < deadline:
                time.sleep(0.5)
            settle(proc.pid)
            t = time.monotonic()
            for tab in range(open_tabs):
                if mb(proc_status(proc.pid)["VmRSS"]) > args.max_rss_mb:
                    print(f"{name}: stopped opening tabs at {tab} tabs, "
                          f"{mb(proc_status(proc.pid)['VmRSS']):.0f} MB", file=sys.stderr)
                    break
                seen = len(building_lines(env["HOME"]))
                xdotool("windowactivate", "--sync", window)
                xdotool("key", "ctrl+o")
                if not wait_for_window("Open Rundown", 20):
                    print(f"{name}: no Open Rundown dialog", file=sys.stderr)
                    break
                xdotool("type", "--delay", "5", os.path.join(serve_dir, f"tab-{tab}.xml"))
                time.sleep(0.5)
                xdotool("key", "Return")
                time.sleep(1)
                if wait_for_window("Open Rundown", 0.5):
                    # The completer took the first Return.
                    xdotool("key", "Return")
                deadline = time.monotonic() + 300
                while len(building_lines(env["HOME"])) <= seen and time.monotonic() < deadline:
                    time.sleep(0.5)
                print(f"{name}: tab {tab + 1} open, {mb(proc_status(proc.pid)['VmRSS']):.0f} MB",
                      file=sys.stderr)
            open_seconds = time.monotonic() - t
            build_ms = building_lines(env["HOME"])
        settled = settle(proc.pid)
        idle = measure_idle(proc.pid, args.seconds)
        print(f"{name}: {idle}", file=sys.stderr)
        window = main_window(proc.pid) or window
        xdotool("windowactivate", "--sync", window)
        wx, wy, ww, wh = window_geometry(window)
        # Focus the rundown: click its first row, then take a strip of the
        # rows (badge and label columns) as the region that changes when
        # the selection moves.
        rx, ry = wx + args.row_x, wy + args.row_y[name]
        xdotool("mousemove", "--sync", str(rx), str(ry))
        xdotool("click", "1")
        time.sleep(1)
        region = (wx + args.row_x - 60, ry - 10, 200, min(500, wh - (ry - wy) - 60))
        latencies, misses, keys_cpu = measure_keys(x, proc.pid, region, args.keys, 0.25)
        print(f"{name}: keys {sorted(latencies)} misses {misses} cpu {keys_cpu:.0f}", file=sys.stderr)
        subprocess.run(["import", "-window", "root", os.path.join(args.shots, f"stress-{name}.png")],
                       check=False, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        return {
            "start_to_settled": time.monotonic() - started - args.seconds - args.keys * 0.25 - 1,
            "open_tabs": open_seconds,
            "build_ms": build_ms,
            "tabs": len(build_ms) if open_tabs else 10,
            "settled_after": settled,
            **idle,
            "keys_cpu": keys_cpu,
            "lat": latencies,
            "misses": misses,
        }
    finally:
        proc.send_signal(signal.SIGTERM)
        try:
            proc.wait(10)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait()


def main():
    p = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    p.add_argument("--cpp", required=True, help="the C++ client binary")
    p.add_argument("--rust", default="target/release/examples/stress_show")
    p.add_argument("--seconds", type=float, default=20.0)
    p.add_argument("--keys", type=int, default=60)
    p.add_argument("--row-x", type=int, default=420,
                   help="x of a point on the rundown's rows, in the window")
    p.add_argument("--shots", default=tempfile.gettempdir())
    p.add_argument("--only", nargs="*", default=["cpp", "rust"])
    p.add_argument("--cpp-tabs", type=int, default=9,
                   help="rundowns the C++ client opens (it holds at most nine beside its empty tab)")
    p.add_argument("--max-rss-mb", type=float, default=11000,
                   help="stop opening tabs past this (the machine's memory)")
    args = p.parse_args()
    # Where the first rundown row is in each window (from the screenshots).
    args.row_y = {"cpp": 120, "rust": 140}
    args.rust = os.path.abspath(args.rust)
    args.cpp = os.path.abspath(args.cpp)

    xvfb = subprocess.Popen(["Xvfb", DISPLAY, "-screen", "0", "1920x1080x24", "-noreset"],
                            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    os.environ["DISPLAY"] = DISPLAY
    os.environ.pop("WAYLAND_DISPLAY", None)
    time.sleep(1)
    wm = subprocess.Popen(["openbox"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    time.sleep(1)
    x = X()
    results = {}
    try:
        for name in args.only:
            serve_dir = tempfile.mkdtemp(prefix=f"stress-{name}-")
            home = os.path.join(serve_dir, "home")
            os.makedirs(home)
            server = subprocess.Popen([args.rust, "--serve", serve_dir], stdin=subprocess.PIPE,
                                      stdout=subprocess.PIPE, text=True,
                                      env=dict(os.environ, HOME=home))
            ready = server.stdout.readline().split()
            if not ready or ready[0] != "READY":
                raise SystemExit(f"servers did not start: {ready}")
            db = ready[1]
            env = dict(os.environ, HOME=home)
            try:
                if name == "cpp":
                    # Nine rundowns: the original keeps at most ten tabs
                    # (Rundown::MAX_NUMBER_OF_RUNDONWS) and starts with an
                    # empty one.
                    cmd = [args.cpp, "--sqlitepath", db]
                    results[name] = run_client(name, cmd, env, x, args, serve_dir, args.cpp_tabs)
                else:
                    # The Rust window runs its own servers; stop these first.
                    server.stdin.close()
                    server.wait(10)
                    cmd = [args.rust, "--hold"]
                    results[name] = run_client(name, cmd, env, x, args, serve_dir, 0)
            finally:
                if server.poll() is None:
                    server.stdin.close()
                    server.wait(10)
            shutil.rmtree(serve_dir, ignore_errors=True)
    finally:
        wm.terminate()
        xvfb.terminate()

    print("| Client | CPU, OSC only | CPU, keys | RSS (peak) | Threads "
          "| Key to pixels ms (med / p95 / max) | Missed keys | Tabs open | Opening a 2,000-item tab |")
    print("|---|---:|---:|---:|---:|---:|---:|---:|---:|")
    for name, r in results.items():
        lat = r["lat"]
        tabs = (f"{statistics.median(r['build_ms']) / 1000:.1f} s (median of {len(r['build_ms'])})"
                if r["build_ms"] else "-")
        print(f"| {name} | {r['cpu']:.0f} % | {r['keys_cpu']:.0f} % "
              f"| {r['rss']:.0f} MB ({r['hwm']:.0f}) | {r['threads']} "
              f"| {statistics.median(lat) if lat else float('nan'):.1f} / {pct(lat, 95):.1f} / "
              f"{max(lat) if lat else float('nan'):.1f} | {r['misses']} of {len(lat) + r['misses']} "
              f"| {r['tabs']} | {tabs} |")


if __name__ == "__main__":
    sys.exit(main())

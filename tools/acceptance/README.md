# Venue acceptance run

A show day, scripted, run on the real C++ client and on the Rust client
against the same fake CasparCG server (work item 108, extending item 75).
`run.py` writes the pass/fail report to `docs/acceptance.md`.

| File | What |
|---|---|
| `run.py` | The driver: phases, GPI box, OSC, X input, comparison, report |
| `show-day.txt` | The show day: steps, actions and the AMCP the C++ client must send |
| `fake_caspar.py` | The AMCP server: canned VERSION/INFO/CLS/TLS, `202` for the rest, layer OSC while a movie plays, every line logged |
| `make_seed.py` | Writes `last-night.seed.xml`, the rundown the venue ran last night |
| `logdiff.py` | The client logs of the run, C++ against Rust, line by line (item 414) |
| `log-differences.txt` | The lines the two logs may differ by, each with why |

## Phases

1. **night**: the C++ client starts on an empty home and creates
   `~/.CasparCG/Client/Database.s3db`. The harness adds the server `Venue`
   (127.0.0.1:5250), points `GpiSerialPort` at the GPI box's pty and sets
   `HideWhatsNew`. The C++ client then opens the seed rundown and saves it, so
   the show day starts from a file the C++ client wrote.
2. **cpp**: the C++ client runs the show day on a copy of that home. This is
   the reference.
3. **rust**: the Rust client runs the show day on another copy of the same
   home: installed over the C++ client, same database, same rundown.
4. **putback**: the C++ client runs the show day on the home the Rust client
   left, opening the rundown the Rust client saved.

For every step, the AMCP lines the Rust client and the Put Back C++ client
sent must equal the C++ client's, in order. The C++ client must also send each
`expect` line, which checks the script itself. After the run, the saved
rundowns must be byte for byte the C++ client's, the Inspector edit must be in
them, and the database schema and servers must be unchanged.

## Running it

Build the C++ client on Linux (one time, about 10 minutes on 4 cores):

```sh
apt-get install cmake g++ qt6-base-dev qt6-5compat-dev qt6-multimedia-dev qt6-websockets-dev \
    libqt6sql6-sqlite libboost-dev libboost-thread-dev libboost-chrono-dev libvlc-dev
git clone --recurse-submodules https://github.com/inkvolcano/casparcg-client
cd casparcg-client && mkdir build && cd build
cmake ../src -DCMAKE_BUILD_TYPE=Release -DLIBVLCCORE_LIBRARY=/usr/lib/x86_64-linux-gnu/libvlccore.so.9
make -j4 shell
```

Then, from this repository:

```sh
apt-get install xvfb openbox xdotool wmctrl sqlite3 imagemagick libxkbcommon-x11-0 \
    gstreamer1.0-plugins-base gstreamer1.0-plugins-good
CARGO_PROFILE_DEV_DEBUG=0 cargo build -p caspar-client
tools/acceptance/run.py --cpp ../casparcg-client/build/Shell/casparcg-client --rust target/debug/caspar-client
```

It takes about two and a half minutes and needs ports 5250, 3250 and 6250.
Screenshots after every step, the client logs, the AMCP logs (JSON lines),
the saved rundowns and the homes are in `target/acceptance/`.

## The client log

After the phases, `run.py` hands the run to `logdiff.py`, which compares each
phase's own `~/.CasparCG/Client/Logs/Client_<date>.log` with the C++
client's, step by step: level, text and order, ignoring the time stamp and
the thread id. A line belongs to the step whose marker in
`<phase>-amcp.jsonl` comes before it (the fake server writes the wall clock
with each marker), so lines an earlier phase left in a copied home do not
count. The report is `acceptance-log.md` beside the AMCP report
(`docs/acceptance-log.md` for the show day). It can also be run on its own
after a run:

```sh
tools/acceptance/logdiff.py --out target/acceptance --phases cpp,rust,putback
```

Values that change from run to run are masked first (`MASKS`: the home
folder, the GPI pty, a WebSocket peer's port, timings, dates, the build id).
Lines Qt writes in the C++ client (`QT_ONLY`: `QStandardPaths`, PulseAudio,
`qt.*`...) and lines winit writes in the Rust one (`RUST_TOOLKIT`) are listed
apart. Every other difference fails the run unless `log-differences.txt`
allows it: a line one client cannot or on purpose does not write
(`cpp-only`, `rust-only`, with the DIFFERENCES.md id where nick decided it),
a line written only when something is slow (`optional`), or a line that
lands a few lines away in the same step (`moved`). A rule can be limited to
some steps. Add a rule only with the reason; fix the Rust client otherwise.

## Clicks

The keyboard, GPI and OSC reach both clients the same way. Two things need a
click, at a place that differs per client: focusing the rundown (an empty
area below the rows) and the Inspector's Label field. They are in `PROFILES`
at the top of `run.py`, relative to the main window at the default size.

Both clients size the right column's panels the same way (a Qt box layout:
fixed panels, size hints, the Activity and Inspector panels sharing the rest,
the Server Status and Activity panels growing with their rows), so the Inspector's Label
field is on screen in both without moving anything. The Rust profile's Label
point is lower than the C++ one by the dock's tab bar over each panel. Check
`target/acceptance/rust-inspector.png` if the layout changes; the panel
heights the C++ client uses come from `tools/layout-probe/`.

## Facts the C++ client showed

- Without the GStreamer base and good plugins the C++ client crashes at start
  (`QGstreamerMediaPlayer` in `PreviewWidget`), before its window shows; the
  run then reports "no main window within 40 s" for the night phase.

- A fresh database has no servers (the `Localhost` row is only seeded on
  Windows), so the harness adds one.
- What's New is modal at every start until `HideWhatsNew` is `true`.
- Keys only reach the window with a window manager running (openbox) and
  `xdotool windowactivate`.
- Auto Play from a movie to the next top-level item needs the next item to
  have Auto Play too; for a still, also a duration. The move happens when the
  movie's OSC `file/time` comes within two frames of the end, and `file/clip`
  is `[in point, length]`.

# Venue acceptance run

A show day, scripted, run on the real C++ client and on the Rust client
against the same fake CasparCG server (work item 108, extending item 75).
`run.py` writes the pass/fail report to `docs/acceptance.md`.

| File | What |
|---|---|
| `run.py` | The driver: phases, GPI box, OSC, X input, comparison, report |
| `show-day.txt` | The show day: steps, actions and the AMCP the C++ client must send |
| `fake_caspar.py` | The AMCP server: canned VERSION/INFO/CLS/TLS, `202` for the rest, layer OSC while a movie plays, every line logged |
| `home_diff.py`, `home-differences.txt` | The two homes compared after the show (item 415) and the differences kept |
| `make_seed.py` | Writes `last-night.seed.xml`, the rundown the venue ran last night |
| `status-show.txt` | The status bar show (item 412): see below |
| `surfaces.py` | Reads the status line, window title and tabs over AT-SPI; the status show's report |
| `with_atspi.sh` | Starts an AT-SPI bus with a screen reader announced (AccessKit builds its tree only then) |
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

## Everything written to disk (item 415)

After the `cpp` and `rust` phases, each client's Template Push is started on
the same home, Identify is pressed (that saves its settings; closing does not)
and it is closed. Then `home_diff.py` compares the two homes whole: every file
and folder name (clock values in names masked), permissions, symlinks,
database schema, pragmas and every table's rows (clock columns masked), and
every text file line by line with the home path and clock values masked, plus
BOM, line endings and final newline. Each client's temp and runtime folders
(`TMPDIR`, `XDG_RUNTIME_DIR`) are inside its home, so temp files left behind
show up too. A difference kept on purpose is listed in `home-differences.txt`
with its `DIFFERENCES.md` id; anything else fails the run.

`home_diff.py <C++ home> <Rust home> [--base <home both started from>]` also
runs on its own, for example on `target/acceptance/home-cpp` and
`home-rust`. Its tests are in `tools/tests/test_home_diff.py`.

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

## The status bar show (item 412)

`status-show.txt` is a second script for the same driver: load, play, an
Auto Play chain, a channel lock and a refused play, Lock Rundown, a play the
server refuses (`fault PLAY 404`), save, a Settings change (Show last action
in statusbar), PVW and STEP toggles, reload and a new rundown. With
`--surfaces` the driver reads each client over AT-SPI (`surfaces.py`): the
status line every 100 ms with how long each message stays, the window title,
and every tab title on screen at the end of each step. It writes
`docs/parity/status-show.md`, which must say PASS:

```sh
apt-get install at-spi2-core dbus python3-pyatspi   # besides the list above
dbus-run-session -- tools/acceptance/with_atspi.sh /usr/bin/python3.12 tools/acceptance/run.py \
    --script tools/acceptance/status-show.txt --phases cpp,rust --surfaces \
    --cpp ../casparcg-client/build/Shell/casparcg-client --rust target/release/caspar-client
```

Build the C++ client with nick's decided fixes (`oracle/decided_fixes/apply.py`,
or the shared `cpp-decided-fixes` copy) first: every status line is then
compared as it is, FROZEN alarms included. For a C++ build without them, add
`--cpp-without-decided-fixes`: the C++ client's FROZEN lines (known issue 72,
an alarm on a clip that ended) are then read as cleared, on the C++ side
only, so a Rust FROZEN line is always compared.

About four minutes. `--phases cpp,rust` leaves out Put Back; the AMCP report
for a script other than `show-day.txt` goes to `<out>/acceptance.md`, not
`docs/acceptance.md`. pyatspi is built for the system Python (3.12 on Ubuntu
24.04), hence `/usr/bin/python3.12`.

The extra actions: `fault <COMMAND> <code>|off` (the fake server refuses a
command), `press <role> <name>` (clicks a control found over AT-SPI; `A | B`
for names that differ between the clients, `A*` for a name's start) and
`menu <title> <entry>`. Things learnt writing them:

- Qt's AT-SPI Toggle action on a checkable `QPushButton` (the Server Status
  lock buttons are check boxes to AT-SPI) changes its checked state without
  `clicked`, so nothing locks: `press` clicks the control's middle instead.
- The C++ lock button's name is its text: 🔓, 🔒, or `!` while the channel
  is frozen. The Rust one is `Venue channel 1: <state>`.
- The C++ Settings sections are list items, the Rust ones toggle buttons; the
  Rust menu bar and menu entries are push buttons, an entry's name followed
  by its shortcut (`Reload Rundown Ctrl+L`).
- The C++ status line is one rich-text label (`HH:mm:ss␣␣message`, read as
  plain text); the Rust one is two labels after the button named Expand.
- A Rust dock title tab over the rundown and Audio Levels panels (none in
  C++) is reported as `[dock] <title>` and excused for #398 (item 406).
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

## A whole show by keyboard only

`keyboard_show.py` (work item 358) plays
[`keyboard-show.txt`](keyboard-show.txt) on the C++ client and then on the
Rust client with keys alone: open from Open Recent, add a row from the
Library with the Menu key, edit it in the Inspector, save, play with the
F-keys, fill and fire a trigger bank, panic, quit. It writes
[`docs/keyboard-show.md`](../../docs/keyboard-show.md).

```sh
apt-get install at-spi2-core python3-pyatspi dbus-x11 xvfb xdotool
dbus-run-session -- python3 tools/acceptance/keyboard_show.py \
    --cpp <casparcg-client>/build/Shell/casparcg-client --rust target/debug/caspar-client
```

- A `focus <target>` step presses Tab until AT-SPI says the focus is there
  (`focus_watch.py`, run with `/usr/bin/python3.12`, where pyatspi imports).
  The tool switches the session's accessibility on (`IsEnabled`,
  `ScreenReaderEnabled`; AccessKit builds its tree only then) and starts Qt
  with `QT_LINUX_ACCESSIBILITY_ALWAYS_ON=1`. The C++ widgets have no
  accessible names, so the targets are matched by role and x position in
  the window; the Rust ones by name.
- Facts the C++ client showed: Alt alone lights File (titles have no `&`
  letters); the Library toolbox page buttons are `Qt::NoFocus`, so only the
  Tools page is reachable by keys; the Shotbox has no keyboard path at all;
  trigger banks fire only by OSC (`/control/bank<N>/play`); Esc, Esc with
  the panic clear on does nothing, because the search bar is always there
  (decision Q1); the Quit box has no default button, so Return does
  nothing and Y answers Yes.

# Every command in every state (item 387)

Runs every main-menu command and every hotkey that has no menu entry
(`commands.txt`, 76 entries) in six states of the window, in the original
C++ client, and writes what each one did. The Rust test
`crates/caspar-client/tests/e2e/command_states.rs` does the same in the Rust
window and compares, cell by cell. The table and the findings are in
`docs/parity/commands.md`.

| State | How the window gets there (both clients) |
|---|---|
| `none` | the smoke rundown open, a click under the last row: nothing selected, the current row kept |
| `one` | a click on row 1 |
| `many` | a click on row 1, Shift+click on row 3 |
| `onair` | a click on row 0, F2 (the fake server answers), 0.8 s |
| `locked` | Rundown > Lock Rundown, then a click on row 1 |
| `noservers` | no server in the database, a click on row 1 |

What a cell records (format in `transcript.py`): whether the menu entry is
greyed out, its tick, message boxes and dialogs that opened (closed again
with Esc), windows that opened, status bar messages, AMCP sent to the
server, the tabs, each tab's rundown XML, used and compact rows, the
selection, database rows, where the keyboard focus ends up, the window
title, full screen and quitting.

## Running it

```sh
# C++ (about 40 minutes with 3 workers on 4 cores)
apt-get install qt6-base-dev qt6-5compat-dev libqt6sql6-sqlite libqt6websockets6-dev \
    libboost-dev ninja-build xvfb openbox    # plus what oracle/smoke/build.sh lists
BUILD=/tmp/cppbuild WORKERS=3 oracle/command_states/build.sh /path/to/casparcg-client

# Rust (about 10 minutes a state; the states run in parallel)
cargo test -p caspar-client --release --test e2e command_states -- --ignored
COMMAND_STATES=onair:7,one COMMAND_STATES_OUT=/tmp/rust.txt cargo test ...   # some cells
python3 oracle/command_states/report.py \
    crates/caspar-client/tests/fixtures/command_states.transcript /tmp/rust.txt
```

`build.sh` builds the client's `shell` target, compiles `harness.cpp` (which
includes `Shell/Main.cpp` with `main` renamed) with Main.cpp's own compile
line and links it in place of `Main.cpp.o`. `run.py` gives each cell a fresh
home folder, a copy of a database the client wrote on its first start
(`Server` on this worker's `fake_server.py`, or no server), and the smoke
rundown; the harness waits for the window, sets the state, runs the
command, closes what it opened and writes what it saw.

- `RESUME=1` reuses the raw results in `build/raw/` (one file a cell) and
  runs only the missing cells; `RAW_ONLY=1` rebuilds the transcript from
  them, for a change to `transcript.py`.
- `run.py ... STATE:N` runs single cells and prints their blocks.

## Things the harness has to do as the user would

- Menus are triggered as `QAction`s, after `aboutToShow` on every menu on the
  path and `hover()` on submenus: Open Recent fills itself on hover, the
  Other menu reads the sheet cache state on `aboutToShow`.
- Modal boxes are closed with Esc (then `reject()`), after recording their
  title and text.
- The title's build number is written as `N`: Rust builds continue from 322
  (approved). The Rust side also drops the approved ` - RUST`.

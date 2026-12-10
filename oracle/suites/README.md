# The original's own test suites, run as a reference

`run.py` builds and runs every test suite of the original C++ client on Linux
against Qt 6, unchanged, so each port thread can see what the original does
before writing the Rust test that says the same thing:

- the 56 `tools/test-*.cpp` suites that `tools/check-all.py` runs on Windows,
- the two Python suites that drive `install-update.cmd` (Windows job only),
- `src/Tests`, the QtTest binary built by the client's own CMake (15 test classes).

Nothing is ported and nothing from here is linked into a crate.

```
sudo apt install g++ cmake pkg-config php-cli qt6-base-dev qt6-base-dev-tools \
  qt6-5compat-dev libqt6sql6-sqlite qt6-multimedia-dev qt6-websockets-dev \
  libgl1-mesa-dev libboost-thread-dev libboost-chrono-dev libasio-dev \
  libvlc-dev libvlccore-dev
git clone --recurse-submodules https://github.com/inkvolcano/casparcg-client /tmp/casparcg-client

oracle/suites/build.sh /tmp/casparcg-client                     # everything (~15 min, most of it src/Tests)
oracle/suites/build.sh /tmp/casparcg-client --no-qttest         # only tools/ (~1.5 min on 4 cores)
oracle/suites/build.sh /tmp/casparcg-client test-asrun test-meter   # just these
oracle/suites/build.sh /tmp/casparcg-client --list              # how each would be built
```

Output goes to `oracle/suites/build/` (ignored): `summary.md`, `results.json`
(per suite: status, passed, failed, the `FAIL` lines, timings, and the
original's commit) and `logs/<suite>.log` with the exact build command and the
suite's full output. A suite's log is the reference to diff a Rust port against.

CI: `.github/workflows/oracle.yml` runs it on pull requests that touch this
folder, on `main`, weekly, and by hand (with any ref of the original). The
results are uploaded as the `oracle-suites-linux` and `oracle-suites-windows`
artifacts and shown on the run's summary page. If the original's repository is
private, add a read token for it as the `ORACLE_SOURCE_TOKEN` secret.

## How a suite is built

Each `tools/test-<name>.bat` is read as the specification of its own build: the
sources, `/I` folders, `/D` defines, `moc` steps, generated files (`Version.h`),
Qt libraries and working directory it names become a `g++` command. A suite
added or changed in the original is picked up with no change here.
`-ffunction-sections -Wl,--gc-sections` stands in for MSVC's `/Gy /OPT:REF`,
which several suites rely on to drop code that reaches parts of the client they
do not build. `QT_QPA_PLATFORM=offscreen` lets the widget suites run headless.

## Where Linux differs, and why

Every exception is in `run.py`, by suite and with its reason:

| Suite | What | Why |
|---|---|---|
| `test-server`, `test-push` | link `stubs/live-run-sheet.cpp` | `SheetCacheServer` calls `LiveRunSheet` since original commit ce061586, but neither `.bat` was given it: in the original these two suites no longer link on any platform. The stub reports the live run sheet as off, its default. |
| `test-install` | 4 assertions expected to fail | they check that a backslash is a path separator, which `QDir` only does on Windows |
| `test-serverprocess` | 2 assertions expected to fail | they check Windows path comparison (case-insensitive, either slash) |
| `test-updater`, `test-bootstrap` | run by the Windows job | they run `install-update.cmd` with `cmd.exe` |
| `test-mediaprobe` | not run | a manual probe that takes media files, not a suite; `check-all.py` does not run it either |

The expected failures are matched by their exact wording. A run is green when
those, and only those, fail: a new failure is reported, and so is one of them
starting to pass. These assertions still say what the original does on
Windows, which is where venues run it; the port thread for each suite decides
which behaviour the Rust code follows on each platform.

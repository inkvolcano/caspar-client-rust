# Developer guide

How the Rust client is put together, where each part of the C++ client went,
and how to port the next piece so that it behaves exactly as the original.

[PORTING.md](../PORTING.md) holds the rules and the module map; this guide is
the working manual around them. [coverage.md](coverage.md) says, file by file,
what is ported and what is not, and is the place to look before starting
anything.

- [Architecture](#architecture)
- [Crate map](#crate-map)
- [How to port the next thing](#how-to-port-the-next-thing)
- [Oracles: proving "the same as the original"](#oracles)
- [Differences and known issues](#differences-and-known-issues)
- [Documentation](#documentation)
- [Before you push](#before-you-push)

## Architecture

The C++ client is a Qt application in which widgets, signals and business
rules are woven together: a rundown item widget decides what AMCP to send, a
`QTimer` on the same widget drives autoplay, and a `QSqlQuery` deep inside a
dialog reads a setting. The port separates those threads so that almost
everything can be tested without a window, a socket or a clock.

```
                         caspar-client (bin)        caspar-push (bin)
                                 |
                caspar-ui  +  caspar-panel-*   (egui + egui_dock; draw only)
                                 |
                  caspar-core  (event bus, managers: device, library, OSC, GPI)
                  /         |            \
   caspar-rundown     caspar-playout     caspar-commands
   (autoplay, groups) (what items send)  (45 command types, rundown XML)
          \                 |                /
   caspar-amcp  caspar-osc  caspar-gpi  caspar-ndi  caspar-web  caspar-db
   (protocols and storage: sans-IO core + a thin tokio or thread driver)
                                 |
                          caspar-common  (src/Common: the testable rules)
                                 |
                              qtcompat   (Qt's formatting quirks that reach the wire)
```

Arrows point down: a crate depends only on crates below it. Some of the boxes
above are still being ported (see the [crate map](#crate-map)); the layering
is the plan they are written against.

### Principles that shape every crate

- **Sans-IO first.** Protocol crates split the decision from the I/O. In
  `caspar-amcp` the `parser` turns bytes into replies and `commands` builds
  command text, both pure; `connection` is the only part with a socket.
  `caspar-gpi` has `engine` (state machine, no I/O) under `serial`.
  `caspar-playout` returns a list of `Effect`s instead of calling a device.
  This is what lets the oracle feed the same input to the C++ and the Rust and
  compare.
- **Qt signals become events.** Where the original emits a signal, the port
  sends a value on a channel (a `tokio::sync` channel or `std::sync::mpsc`),
  for example `caspar_amcp::DeviceEvent` or `caspar_ndi::ReceiverEvent`.
  `caspar-core`'s event bus replaces `EventManager`.
- **The UI only draws.** Everything that decides something in the window
  (layout spans, header colours, menus, the panic double-Esc) lives in plain
  modules of `caspar-ui` with tests; `app.rs` and the panels draw what those
  decide. A panel's view model comes from `caspar-core`, not from the widget.
- **Same bytes, same files.** Wire text and on-disk formats are the
  original's, character for character. Anything Qt does differently from Rust
  (`QString::arg(double)` is `%g` with six digits; `qChecksum` is
  CRC-16/X-25; `QString::compare` orders by UTF-16 code unit) goes through
  `qtcompat`, never through `format!`.
- **A panel's panic is not a crash.** The window draws each panel under
  `caspar_ui::panel_guard`; a panic there is logged and shown in the panel
  while playout and the server connections, which run on tokio, carry on.
  Every profile keeps `panic = "unwind"` for this. See
  [panics.md](panics.md).
- **Runtime choices.** tokio for network I/O, rusqlite for the database
  (same schema and the 55 change scripts as text), egui + egui_dock for the
  window, `libloading` for the NDI runtime (loaded at run time as the original
  does), cpal for audio out.

### Names

A Rust module keeps the name of the C++ file it ports, in snake case
(`RundownTimingRules.h` -> `caspar_common::rundown_timing`), and its doc
comment names the source file. A reader should be able to hold the two side by
side. Functions keep their C++ names in snake case unless that would mislead.

## Crate map

Status as of 2026-12-10. [coverage.md](coverage.md) is regenerated after each
merge wave and wins where the two disagree.

| Crate | Ports (C++ `src/`) | Status | Notes |
|---|---|---|---|
| `qtcompat` | Qt formatting used on the wire | main | `fmt_g`, CRC-16, UTF-16 compare, `toLongLong`. Shared: changes go through its owner. |
| `caspar-common` | `Common/` rules headers | main (batches A, B), batch C in progress | One module per header. Number formatting is `qtcompat::fmt_f`/`fmt_g` (Qt's ties away from zero). |
| `caspar-amcp` | `Caspar/` (AmcpDevice, CasparDevice, Models) | main | Sans-IO parser, command builders, tokio connection with the five-second reconnect. |
| `caspar-db` | `Core/Sql`, `DatabaseManager`, `Core/Models` | main | Owns the model types. Opens and upgrades a C++ database unchanged. |
| `caspar-gpi` | `Gpi/` | main | Serial GPI/GPO boxes; `GpiManager` glue is `caspar-core`'s. |
| `caspar-ndi` | `Ndi/`, `lib/ndi` | main | Runtime-loaded SDK; audio playback behind the `playback` feature (needs `libasound2-dev` on Linux). |
| `caspar-playout` | what `Widgets/Rundown/Rundown*Widget.cpp` send | main | `media` (item 13) and `control` (item 14). Pure: returns `Effect`s. |
| `caspar-ui` | `Shell/`, `MainWindow`, stylesheets, `AppearanceSettings` | main | egui shell, docking layout, theme. Panels are placeholders until wired (item 29). |
| `caspar-client` | `Shell/Main.cpp` | main | The binary. Command line, window, fullscreen. |
| `caspar-osc` | `Osc/`, `lib/oscpack` | PR | OSC 1.0 codec, UDP and WebSocket listeners. |
| `caspar-web`, `caspar-repository` | `Web/`, `Repository/` | in progress | HTTP actions; rundown repository and RRUP device. |
| `caspar-commands` | `Core/Commands` | in progress | 45 command types and their XML. |
| `caspar-core` | `Core/` managers and events | in progress | Event bus; replaces `deps.rs` stand-ins with the real crates (item 27). |
| `caspar-rundown` | logic in `Widgets/Rundown` | in progress | Autoplay, nested groups, timing, undo, without widgets. |
| `caspar-onair` | `Widgets/Utils/ItemScheduler`, `AutoLoopController`, the widgets' device calls | in progress | Plays rundown items on the servers: `Player` (no clock, no sockets) and `OnAir` (tokio, real devices). Timers fire in Qt's order; see its DIFFERENCES.md. |
| `caspar-panel-*` | `Widgets/<panel>` | in progress | One crate per panel: inspector, library, rundown, status, settings. |
| `caspar-preview`, `caspar-sheets`, `caspar-ops`, `caspar-updater` | Live/Preview, Sheets, Simple Mode, updates | in progress | |
| `caspar-rundown-io` | file handling in `Widgets/Rundown`, `MainWindow::offerAutoSaveRecovery` | PR | Open, save, save as, recent files, auto-save recovery copies, the recovery offer and the unsaved-changes prompts, without widgets. |
| `caspar-push` | `Push/` | in progress | The push/assignments tool, a second binary. |
| `caspar-docs` | `tools/check-changelog.py`, `tools/release-notes.py` | this guide's PR | Checks that keep `docs/` honest; the `release-notes` tool. |

`oracle/` is not a crate: it is C++ that compiles the original. See
[Oracles](#oracles).

## How to port the next thing

1. **Pick it from the list.** Work items are numbered in the project's work
   item lists; [coverage.md](coverage.md) maps every C++ file to one. Take one
   crate, or one clearly bounded area of a crate, per branch.
2. **Read the original first, all of it.** Every public method of the class,
   every caller, and the tests: `tools/test-*.cpp` and `src/Tests/*Test.cpp`.
   `oracle/suites` builds and runs those suites on Linux, so you can see what
   the original reports today before writing the Rust test that says the same.
3. **Create the crate.** `crates/<name>/` with `Cargo.toml` using
   `edition.workspace = true` and `license.workspace = true`. The workspace
   picks crates up by glob: do not edit the root `Cargo.toml`. Start
   `src/lib.rs` with a doc comment that names the C++ files it ports and what
   is not in the crate yet.
4. **Split decisions from I/O.** Write the logic as plain functions or a state
   machine first (see [Architecture](#architecture)); add the tokio or thread
   driver last and keep it thin.
5. **Port the tests with the code.** Every check in the matching C++ suite
   becomes a Rust test with the same wording, so the two can be compared line
   by line. Name the source file at the top of each test module. Then run
   `python3 tools/test-port-audit.py <casparcg-client> > docs/test-coverage.md`:
   it lists every check of every suite against the Rust literal or `fn` that
   ports it, and exits 1 while any check is unmatched. A check that is
   deliberately not ported goes in its `WAIVED` table with the reason.
6. **Prove fidelity with an oracle** wherever the output is text on a wire or
   on disk, or a rule whose answer matters on air. See [Oracles](#oracles).
7. **Need something shared?** Do not edit `qtcompat` or `caspar-common` from a
   port branch. Put a private copy in your crate (`src/qt.rs`, or a module
   named `pending_<crate>.rs`) and say so in the PR; it is moved when merged.
   Do the same for a type another in-flight crate will own, and leave a note
   at the top of the stand-in saying who will replace it.
8. **Record what you changed on purpose** in `crates/<name>/DIFFERENCES.md`,
   and add a reproduction for each bug the original has to
   [known-issues-in-cpp-client.md](known-issues-in-cpp-client.md). See
   [Differences and known issues](#differences-and-known-issues).
9. **Document the public API** and, once it stops moving, add
   `#![deny(missing_docs)]`. See [Documentation](#documentation).
10. **Open the PR against `main`.** Merge `origin/main` into your branch first;
    if `Cargo.lock` conflicts, take `main`'s and run `cargo build`.

When the C++ client changes after the port, follow
[porting-changes.md](porting-changes.md) instead: `tools/cpp-diff-to-rust.py`
maps a C++ commit range to the Rust crates, files and oracles to update.

### Patterns that recur

- **Qt `arg()` chains.** `QString("%1 %2").arg(a).arg(b)` re-substitutes
  `%N` found inside `a`. The port does not (a deliberate difference that
  applies everywhere); format all arguments in one pass.
- **Numbers on the wire.** Floats go through `qtcompat::fmt_g` (or
  `caspar-common`'s Qt-rounding `fmt_f`/`fmt_g` until they move), never `{}`.
- **Text from a server.** Decode as Qt's `QTextDecoder` does: one U+FFFD per
  byte of a truncated sequence, a leading BOM stripped (`caspar-amcp`'s
  `LineDecoder`).
- **Null pointers and out-of-range indexes.** Where the original would crash,
  the port does nothing (or skips the line) and the DIFFERENCES file says so.
- **Odd but relied on.** If a show could depend on it (for example a still
  item never sends `AUTO`), keep it, comment it where it is implemented, and
  test it.

## Oracles

An oracle is a small C++ program that compiles the original client's own
source, unmodified, against Qt 6 on Linux, feeds it a list of cases and prints
what it does. The output is committed as a golden file; a Rust test feeds the
port the same cases and compares. "The same as the original" is then checked
on every `cargo test`, not remembered.

### Layout

```
oracle/<name>/build.sh       builds the oracle and regenerates its golden file(s)
oracle/<name>/<name>_oracle.cpp
oracle/<name>/cases.txt      inputs (or under crates/<crate>/tests/golden/)
crates/<crate>/tests/golden/ golden output + ORIGINAL_COMMIT
crates/<crate>/tests/<name>.rs  replays the golden file against the port
```

`oracle/build.sh <client checkout>` runs every `oracle/*/build.sh`, so a new
oracle never needs that file edited. (`amcp_oracle.cpp`, `db_oracle.cpp` and
`ndi_layout_oracle.cpp` sit at the top level from before that rule.)

### Writing one

1. Copy the closest existing oracle: `oracle/playout/build.sh` for code that
   needs `moc` and several C++ sources, `oracle/common_rules/run.sh` for
   header-only rules, `oracle/gpi/run.sh` for Boost-only code with a scripted
   device on a pty.
2. `build.sh` takes the path of a casparcg-client checkout, compiles with
   `-std=c++17` and the include paths and `-D*_LIBRARY` defines the other
   oracles use, runs `moc` on every header with `Q_OBJECT`, and writes the
   golden file plus `ORIGINAL_COMMIT` (`git -C "$CLIENT" rev-parse HEAD`).
3. The only liberty allowed with the original is `#define private public`
   around its headers, so private state can be driven without a socket or a
   widget. Do not patch the C++; if something cannot be reached, stub what it
   calls (`oracle/suites/stubs` has examples).
4. Make the output line based and escape it so a diff is readable: one case
   per line, inputs, `=>`, outputs, tab-separated, with `\\ \t \n \r \u{HEX}`
   escapes. Print doubles with `%.17g` and compare them as numbers.
5. Cover the edges: empty, `%` signs, non-ASCII and emoji, negative zero,
   values past the end of a list, malformed server replies. The bugs the port
   has found so far were all at the edges.
6. Where the port deliberately differs, keep the original's answer in the
   golden file and list the case in a `*.divergent` file beside it, with the
   port's answer and a pointer to the DIFFERENCES entry. The Rust test checks
   both.

### Running them

```
sudo apt-get update
sudo apt install g++ pkg-config qt6-base-dev qt6-5compat-dev
git clone https://github.com/inkvolcano/casparcg-client /tmp/casparcg-client
oracle/build.sh /tmp/casparcg-client
```

Per-oracle extra packages:

| Oracle | Extra packages |
|---|---|
| `db_oracle.sh` | `libqt6sql6-sqlite` |
| `gpi/` | `libboost-dev libboost-thread-dev libboost-chrono-dev` (no Qt) |
| `osc/` | `CLIENT=` and `OSCPACK=` (CasparCG/oscpack at the client's submodule pin) |
| `playout/`, `playout-control/` | `libboost-dev` |
| `suites/` | see [oracle/suites/README.md](../oracle/suites/README.md) |

A changed golden file is a change in the original's behaviour (or in the
cases): read the diff before committing it, and commit it with the change that
needed it.

The oracles run on Linux; the golden files they write are committed, so the
Rust tests run on every platform in CI without Qt.

## Differences and known issues

Three places, each with its own reader:

- **`crates/<name>/DIFFERENCES.md`**: every place the port deliberately
  behaves differently from the original, and every odd behaviour kept on
  purpose, with the reason. For the next developer. (The list in PORTING.md
  holds the cross-cutting ones and those from before per-crate files.)
- **[known-issues-in-cpp-client.md](known-issues-in-cpp-client.md)**: each
  bug found in the original, with a reproduction against the C++ build and its
  severity, so nick can decide whether to patch the client still in
  production. No change is made to the C++ repository.
- **The "The Rust Client" section of `docs/user/CHANGES.md` and
  `CHANGES.html`**: what an operator would notice. Add a line there when a fix
  changes what someone sees on screen or on air, in both files.

## Documentation

`docs/` is laid out as:

| Path | What |
|---|---|
| `docs/user/MANUAL.html` | The user manual, carried over from the C++ client with notes where the Rust client differs |
| `docs/user/CHANGES.md`, `CHANGES.html` | The changelog; the HTML is what the What's New dialog shows (`include_str!` it) |
| `docs/user/migrating.md` | Operator guide to moving from the C++ client and back; its known-gaps list is checked on release day, and a new operator-visible difference in a `DIFFERENCES.md` belongs here too |
| `docs/testing/windows.md`, `macos.md`, `linux.md` | Manual test plans run by hand before a release, one per platform; only what CI and the acceptance run cannot check. Keep the three in step when a step changes |
| `docs/user/ORIGINAL_COMMIT` | The C++ commit the user docs were carried over from |
| `docs/developer-guide.md` | This guide |
| `docs/coverage.md` | Port coverage, generated by `tools/coverage-audit.py` |
| `docs/porting-changes.md` | The playbook for porting a later C++ change: `tools/cpp-diff-to-rust.py`, oracle, golden files, port, DIFFERENCES.md |
| `docs/method-parity.md` | Every public method and signal of src/Caspar, Osc, Gpi, Repository, Web, Ndi, Core and Common mapped to Rust, generated by `tools/method-parity-audit.py` (reasons for the rest under "Method parity" in each crate's DIFFERENCES.md; the oracle workflow runs it with `--check`) |
| `docs/test-coverage.md` | Every C++ test check and the Rust test that ports it, generated by `tools/test-port-audit.py` |
| `docs/acceptance.md` | The venue acceptance run: a scripted show day on the C++ client, the Rust client over the same install, and the C++ client put back, generated by `tools/acceptance/run.py` (see `tools/acceptance/README.md`) |
| `docs/known-issues-in-cpp-client.md` | Bugs in the C++ client found while porting |

### User docs

The manual and changelog describe one client. When a feature lands in the C++
client after `docs/user/ORIGINAL_COMMIT`, carry its sections over (newest
section at the top of the changelog, as the original does) and update
`ORIGINAL_COMMIT`. When the Rust client changes something a user sees, write
it in the manual where the feature is described, in both changelog files, and
in plain words: what the operator gets, not how it was done.

`cargo test -p caspar-docs` runs the port of `tools/check-changelog.py`: every
feature the fork added must be described in both `CHANGES.md` and
`CHANGES.html`. Add an entry to its list when a change gives somebody
something they could notice.

`cargo run -p caspar-docs --bin release-notes -- --since-build 321` prints
what `CHANGES.md` gained since a build, for a release's notes (the port of
`tools/release-notes.py`). The build number is `DEV_BUILD_ID` in
`crates/caspar-ui/src/shell.rs`; `--version-file` points it elsewhere.

### Rustdoc

Every public item gets a doc comment that says what it is in the client's
terms and which C++ it ports, for example

```rust
/// `CasparDevice::playMovie`: `PLAY 1-10 "AMB" ...`, as the original sends it.
pub fn play_movie(...) -> String
```

A crate whose public API has stopped moving adds `#![deny(missing_docs)]` to
its `lib.rs`, and is added to `STABLE` in
`crates/caspar-docs/tests/missing_docs.rs`, which fails if a listed crate
loses the attribute and lists the crates that do not have it yet. Crates still
being ported (or that several branches are editing at once) wait, so that the
attribute does not make every parallel PR fail.

Build the docs locally with

```
cargo doc --workspace --no-deps --open
```

## Dependencies

Versions shared by several crates live in `[workspace.dependencies]`; see
[dependencies.md](dependencies.md) for the rules, the feature flags and how
test-only code is kept out of release builds.
## Releases

Version numbers, the build number (which continues the C++ client's) and the
release feature set are in [releasing.md](releasing.md).

## Before you push

```
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

CI runs the same on Linux, Windows and macOS. If you touched an oracle, run
its `build.sh` and commit the regenerated golden file with the change.

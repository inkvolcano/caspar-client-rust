# Bus differential oracle (work item 350)

Random sequences of bus events and server replies, through the original's
managers and through caspar-core's, compared step by step.

    oracle/bus_differential/build.sh <casparcg-client> [extra live cases]

builds `build/bus_oracle` with the original's own CMake (`hook.cmake` adds the
target), writes the committed cases (fixed seed) with
`crates/caspar-core/tests/bus_differential.rs`, runs each through the oracle
and commits the C++ transcripts to
`crates/caspar-core/tests/golden/bus_differential.{cases,transcript}.gz`.
`cargo test -p caspar-core --test bus_differential` then needs no Qt.

Fresh seeds against the C++:

    BUS_DIFF_ORACLE=$PWD/oracle/bus_differential/build/bus_oracle \
    BUS_DIFF_CASES=2000 [BUS_DIFF_SEED=<hex>] [BUS_DIFF_DUMP=/tmp/dump] \
    cargo test -p caspar-core --test bus_differential live_random_cases

`BUS_DIFF_DUMP` keeps `<case>.cpp` and `<case>.rust` for every case that
differs. One case alone: `bus_oracle <cases file> <case name>`.

## The C++ side

`bus_oracle.cpp` links the unchanged `core`, `caspar`, `common` libraries.
`EventManager`, `DeviceManager` and `LibraryManager` are the real singletons
(one process per case), the database is the real `DatabaseManager` on a
fresh file, and every server connection is the real `CasparDevice` on a real
loopback socket. The servers live in the process (`QTcpServer` on
127.0.0.1-6, ports `base + n`, printed as `n`). The clock is
`oracle/autoplay`'s: `clock_gettime` and `ppoll` are defined in the
executable, the clock stands still while anything is ready and jumps to the
next timer when the loop would wait, and coarse timers are made precise. One
addition: a very coarse timer (Qt makes every coarse timer of 20 s or more
one, like the refresh timer at its 60 s default) keeps its interval in whole
seconds, which is turned back into milliseconds (without it the timer fired
every 60 ms). The only liberty: `#define private public` around
`LibraryManager.h`/`DeviceManager.h` to read the refresh timer, the workers
and the locks for the state lines.

## The Rust side

The same managers over `caspar_db::Database` on a fresh file. The server
connection is a stand-in for `CasparDevice` that behaves towards the managers
as `AmcpDevice` does (connects at once or is refused in silence, retries
5 s after a connect or a dropped connection, says "down" on every
disconnect, is closed in silence when destroyed) and reads its replies through
caspar-amcp's `LineDecoder`, `ReplyParser` and `interpret`. Time is tokio's
paused clock, stepped from timer to timer (1 ms at a time while a timed lock
runs).

## Cases

    case <name>
    names<TAB><server names the lock lines look at>...
    <step><TAB><field>...      fields escaped: \\ \t \n \r
    end

| Step | Does |
|---|---|
| `config K V` | `updateConfiguration` |
| `server ADDR N` | a server on ADDR:base+N, listening |
| `content S KIND LINES` | what server S answers: `media` (CLS), `templates` (TLS), `data` (DATA LIST), `thumbs` (THUMBNAIL LIST), `info` (INFO), `version` (VERSION SERVER); lines `\n`-separated |
| `add NAME ADDR N SHADOW`, `edit ...`, `shadow NAME SHADOW`, `remove NAME` | Settings rows (`insertDevice`, `updateDevice`, `deleteDevice`) |
| `start` | `EventManager`, `LibraryManager`, `DeviceManager` `initialize()`, Main.cpp's order |
| `refresh DELAY`, `auto ON INTERVAL` | `RefreshLibraryEvent`, `AutoRefreshLibraryEvent` |
| `lock NAME CH`, `glock CH`, `timed NAME CH SECS` | `toggleChannelLock`, `toggleGlobalChannelLock`, `setTimedChannelLock` |
| `up S`, `down S`, `drop S` | server listens again; stops listening and closes its connections; closes its connections |
| `wait MS` | time passes |

After every step the transcript has: `io S ...` what each server saw
(`accept`, `> COMMAND`, `closed`), `dm ...` the device manager's signals in
order (sorted after a `wait`: timers of different owners due at one moment),
`ev ...` the bus events the managers fire (sorted), `st ...` what the
managers hold, and `db ...` the Device and Library rows (or `db same`).

The generator keeps one Settings row per address: two connections writing
the library rows of one address race each other in the original, and which
reply is handled first is not the managers' doing. `Timecode` and
`ChannelFormats` are compared with NULL read as `''` (`ChannelFormats` is the
kept difference `core/kept-channel-formats-null-when-no-channels`; `Timecode`
now stores NULL as the original does, so reading it as `''` only keeps older
goldens comparable).

## Findings

- Port fix: `LibraryManager` fired due timers in a fixed order (single shots,
  refresh timer, workers); Qt fires them by deadline, then start order
  (`core/fixed-library-timers-due-at-once-fire-in-qt-order`).
- Kept: an empty INFO stores NULL channel formats in the original, `''` in
  the port.
- Oracle: `oracle/autoplay`'s clock has the same very-coarse-timer slip; it
  has no timer of 20 s or more today.

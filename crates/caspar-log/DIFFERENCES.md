# caspar-log: differences from the original

What the original did is `messageHandler` in `src/Shell/Main.cpp`, the
`Application::notify` exception catch in `src/Shell/Application.cpp`, Windows
Error Reporting, and `tools/read-crash-dump.ps1`. The log file itself is the
same byte for byte (oracle/log, three runs: no retention yet, 30 days, and a
fatal line).

## Kept

- Line format `[yyyy-MM-dd hh:mm:ss.zzz] [<thread id, hex>] [D|I|W|C|F] message`,
  local time, the message written as is (line breaks included), one file a
  day, `~/.CasparCG/Client/Logs/Client_<yyyy-MM-dd>.log`, appended to, flushed
  after every line, every line also on stderr. <!-- difference: log/line-format-yyyy-mm-dd-hh -->
- Retention: nothing is pruned until the `LogDays` setting is known
  (`caspar_log::set_keep_days`, 0 or less meaning 30); then at once and at the
  first line of each new day. Only `Client_<real date>.log` names go. <!-- difference: log/retention-nothing-pruned-until-logdays-setting -->
- `qFatal` (`caspar_log::fatal`) writes an `[F]` line and aborts. <!-- difference: log/qfatal-caspar-log-fatal-writes-f -->
- The thread id is `pthread_self()` on Unix and the Windows thread id on
  Windows, as `QThread::currentThreadId()` gives. <!-- difference: log/thread-id-pthread-self-unix-windows -->

## Different

- **Levels come from the `log` facade.** `error!` is `qCritical`, `warn!`
  `qWarning`, `info!` `qInfo`, `debug!` `qDebug`; `trace!` is not written.
  `tracing` events reach the same file (tracing's `log` feature) while no
  tracing subscriber is installed. <!-- difference: log/levels-come-from-log-facade -->
- **Library chatter is held back.** The client's own crates (`caspar*`,
  `qtcompat`) are written from `debug!` up; other crates (HTTP, TLS, wgpu,
  winit) only from `warn!` up. The original's file had Qt's own warnings and
  nothing at debug level from libraries; without this a Rust client's log
  would fill with GPU and HTTP debug lines. <!-- difference: log/library-chatter-held-back -->
- **A panic is written to the log.** The original could not log a crash; the
  port writes an `[F]` entry with the thread, place, message and a backtrace
  (continuation lines, so Help > Show Log keeps them with the entry). This
  replaces `Application::notify`'s `qCritical("Exception thrown: %s")`: a Rust
  panic is what a C++ exception escaping an event handler was. <!-- difference: log/panic-written-log -->
- **A panic does not end the client by itself.** The panicking thread unwinds
  as Rust does by default: a panic in a background task ends that task. On
  the main thread the window catches it (`crash::catch`, used by
  `caspar_ui::panel_guard`): a panic in a panel stops that panel, which shows
  the error, and a panic elsewhere in a frame skips the frame; the on-air
  engine and the server connections carry on. A caught panic is a `[C]`
  entry ending `Caught in the <name> panel; the client keeps running.`, as
  the original's `Application::notify` wrote `[C] Exception thrown` and went
  on. A panic nothing catches ends the process (exit code 101), which the
  startup guard then reports as a session that did not close normally. See
  `docs/panics.md`. <!-- difference: log/panic-does-not-end-client-itself -->
- **A place that panics again is written short.** The first panic at a place
  is written in full with its backtrace (and a dump on Windows); after that
  only its 2nd, 4th, 8th... time, as one line ending `again (<n> times)`, so a
  panel that fails on every frame does not fill the log. <!-- difference: log/place-panics-again-written-short -->
- **The client writes its own crash dumps on Windows.** The original left
  dumps to WER's LocalDumps, which a machine only has when someone set it up.
  The port writes `%LOCALAPPDATA%\CrashDumps\casparcg-client.exe.<pid>.dmp`
  itself, for an unhandled exception (from its unhandled-exception filter,
  which then lets WER record the crash as before) and for a panic (which WER
  never sees). At most three a run; a second one in the same run is
  `...<pid>.2.dmp`. The name always says `casparcg-client.exe`, whatever the
  executable is called, so the bug report's `isClientDump` finds it. No dumps
  on macOS or Linux, as before. <!-- difference: log/client-writes-own-crash-dumps-windows -->
- **`tools/read-crash-dump.ps1` is the `read-crash-dump` binary**
  (`cargo run -p caspar-log --bin read-crash-dump -- --dump x.dmp --build 293`).
  Same steps (cdb, `gh release download` of the symbols and client zips into
  `%TEMP%\casparcg-dumps\<tag>`, the same cdb commands and output filter). It
  unpacks with `tar` instead of `Expand-Archive`, and accepts the Rust
  client's `casparcg_client.pdb` / `caspar_client.pdb` as well as
  `casparcg-client.pdb`. A Rust release needs to publish its `.pdb` as
  `casparcg-client-<tag>-symbols.zip` for this to name functions.
  `cargo xtask symbolicate` is the cross-platform successor: it reads a log,
  a dump or a whole bug report on any OS, with the symbols every release now
  keeps for Windows, macOS and Linux (docs/crash-reports.md). <!-- difference: log/tools-read-crash-dump-ps1-read -->
- **A panic's report ends with its frames as `module+offset`** (the
  `frames for cargo xtask symbolicate` block, `caspar_log::frames`), and an
  unhandled exception's line on Windows carries the same block. A release
  build keeps no line tables of its own, so Rust's backtrace in the log names
  no file or line (on Linux, where the packages strip the symbol table, not
  even the function); the offsets let `symbolicate` find them in the
  release's symbols. <!-- difference: log/panic-s-report-ends-frames-module -->

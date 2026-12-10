# caspar-ops: deliberate differences from the original

Port of SimpleModeWidget, ShotboxPanelWidget, TriggerBanksPanelWidget,
TimeTriggers, WatchFolders, FindReplaceDialog, ReadinessDialog,
RundownVersionsDialog, SafeStart, KeepAwake, AsRunLogWriter,
MediaInfoClient and TemplateInstaller (work item 22).

## Behaviour

- **Template installer, backslashes.** A pushed path with `\` is treated as
  a folder separator on every platform. The original does this only on
  Windows; on Linux it writes a file literally named `css\deep\a.css`
  (4 of the 41 checks in the original `tools/test-install.cpp` fail on
  Linux for this reason). The port passes the whole test on every platform. <!-- difference: ops/template-installer-backslashes -->
- **Template installer, listings.** Pack files and digests are listed in
  sorted order. The original uses filesystem order, which differs between
  platforms. Hidden files are skipped, as QDir does by default. <!-- difference: ops/template-installer-listings -->
- **Template push lockout table is bounded.** Wrong tokens were counted per
  address with no limit on addresses, so one wrong token from each of very
  many addresses (easy over IPv6) grew the table for ever. The port keeps at
  most 4,096 addresses, forgetting those not blocked first; a blocked
  address stays blocked. <!-- difference: ops/token-lockout-table-bounded -->
- **I/O error texts.** Error messages that carry an OS error come from
  `std::io::Error`, not `QFile::errorString()`, so the wording differs. <!-- difference: ops/i-o-error-texts -->
- **Time trigger badges and watch-folder "gone" state** are keyed by
  (rundown index, item id) instead of by widget pointer. <!-- difference: ops/time-trigger-badges-watch-folder-gone -->
- **Simple Mode draws one grid.** In the window-chrome pictures (item 188)
  the C++ client shows a second, small 4x3 grid and the "No items flagged"
  hint over the top-left cells of the real grid: what looks like the grid
  as first built, before the panel had its size, still on screen after the
  rebuild at full size (`clearGrid` only `deleteLater`s the old cells). It
  is a painting fault with nothing relying on it, so the port draws only the
  current grid. Both put the grid at the top left of a scroll area that
  fills the panel, scroll bars at the panel's edges. <!-- difference: ops/simple-mode-draws-one-grid (no test: a C++ painting artefact, nothing to call) -->
- **Simple mode icon picker** is a text field. The original's
  `SimpleIconDialog` is ported (`caspar_panel_settings::info_dialogs`, item
  19), but Simple Mode's Set Icon... does not open it yet. <!-- difference: ops/simple-mode-icon-picker -->
- **Channel badge colours** use the default HSL parameters; the configurable
  ones belong to caspar-common batch C. <!-- difference: ops/channel-badge-colours -->
- **KeepAwake** calls `SetThreadExecutionState` on Windows and does nothing
  elsewhere, like the original. `pretty_product_name` (as-run header) is an
  approximation on Windows and macOS. <!-- difference: ops/keepawake -->

## Stand-ins

Removed (item 77): servers are `caspar_db::DeviceModel`, template fields
`caspar_db::KeyValueModel`, actions `caspar_common::playout::PlayoutType`,
`ConfigStore` is implemented for `caspar_db::Database`, and channel badge
colours come from the configurable `caspar_common::global::channel_color`
through `channel_badge::hsl_f_name` (Qt's rounding). Since the window's
rundown holds `caspar_commands::Command`, `ItemData` is read from the row's
command and written back to it (`caspar-ui/src/host/ops.rs`), the Shotbox
builds its copies with `CommandFactory`, and `MissingMedia` is the
rundown's own scan (`ReadinessScan`). The `Rundown`,
`Devices`, `TriggerBankSource`, `MissingMedia` and `Sheets` traits stay as
the narrow views these features need; caspar-ui implements them in
`host/ops.rs`.

Still open:

- `Sheets` is off in the shell (`NoSheets`: the readiness check skips the
  sheet rows) until Sheets is hosted for caspar-ops. <!-- difference: ops/missingmedia-sheets-off-shell-readiness-check -->
- `src/rules/qt.rs` (mostly re-exports of qtcompat; `mid16`, `first_section`
  and `last_part` are still local). <!-- difference: ops/src-rules-qt-rs-mostly-re -->
- `as_run_writer::home()` uses `std::env::home_dir()`. Switch to
  `caspar_settings::paths::home_path` (the `QDir::homePath()` port, now on
  main) so the AsRun, Logs and AutoSave folders resolve through one function. <!-- difference: ops/run-writer-home-uses-std-env -->

## Done by item 306

- **Media info goes through caspar-web.** `media_info_client::fetch` was a
  blocking std HTTP GET on a thread per request. It is now async on
  `caspar_web::Client`, the `QNetworkAccessManager` port, run on the core's
  Tokio runtime: the request bytes Qt sends (Keep-Alive, `gzip, deflate`,
  Accept-Language, `Mozilla/5.0`), kept-alive connections and Qt's six
  channels per host, redirects and gzip/deflate answers, and
  `setTransferTimeout(3000)` (a scanner that accepts and never answers ends
  after 3 s with "did not answer"; one that sent its head keeps the status,
  so the line says "no details"). A cancelled or timed-out fetch frees its
  channel. `tests/media_info_fetch.rs` runs it against fake scanners. <!-- difference: ops/media-info-fetch-shared-http-client -->

## In the shell (item 77)

- Items fired by Simple Mode, the Shotbox and the time triggers are queued
  (`OpsHost::take_playout`) and played by
  `HostedPanels::ops_playout` through the window's on-air engine. <!-- difference: ops/items-fired-simple-mode-shotbox-time -->
- The as-run writer hears every command through
  `CasparDevice::subscribe_written` (the untrimmed `messageWritten` text). <!-- difference: ops/run-writer-hears-every-command-through -->
- `MediaInfoClient::forget` runs on every `RefreshLibraryEvent` on the bus,
  as `MediaInfoClient.cpp` connects it; `AutoRefreshLibraryEvent` does not
  clear it, as in the original. <!-- difference: ops/mediainfoclient-forget-runs-every-refreshlibraryevent-bus -->
- Watch folders are not polled yet: they need the media listing (`CLS`)
  per server delivered to `WatchFolders::apply`. <!-- difference: ops/watch-folders-not-polled-yet-they (no test: wiring not done yet, nothing runs to assert on) -->

## Daylight saving (item 146)

The time triggers compare real instants, as `QDateTime` does; before item
146 the port compared wall-clock (naive) times. `oracle/locale_time` checks
them against Qt in seven zones; what is left differs only where Qt's answer
comes from glibc's `mktime` rather than from Qt:

- A "Fire at" time inside the repeated autumn hour happens twice and fires at
  each. On Linux the original does the same for every second of that hour
  but the first (02:00:00 in Amsterdam fired only once in the oracle run), and
  its countdown in that hour jumps between the two moments; here it always
  counts to the next one still to come. Windows' C runtime answers
  differently again, so there is no one original behaviour to copy. <!-- difference: ops/fire-time-inside-repeated-autumn-hour -->
- Kept as the original does it: a time inside the skipped spring hour is no
  time that day and waits for tomorrow (it does not fire at 03:00). The one
  exception, also the original's, is a change at midnight (São Paulo until
  2019), where `addDays` moves a 00:30 trigger to 01:30 and it fires there. <!-- difference: ops/kept-original-does-time-inside-skipped -->

Item 172 added `oracle/dst_triggers` and `tests/dst_differential.rs`: 150
random (seeded) cases in Europe/Amsterdam and four southern zones (Sydney,
Santiago with its midnight change, Auckland, Lord Howe's half hour), around
both 2026 changes. The trigger cases drive `TimeTriggers` itself with a timer
that runs late, ticks twice, sleeps for minutes and sees the clock stepped
back; every badge and fire matches the original byte for byte except where
Qt asks glibc (the repeated hour, above). There the original fired the first
repeated second (02:00:00, Santiago's 23:00:00, Lord Howe's 01:30:00) only
once in all 16 runs that crossed it, and every later second twice, as the
port does. The as-run writer (file per day, lines across the change) and
rundown version names (read back, newest first, which a save removes) match
too; version names in the skipped hour are versions here and not in the
original (caspar-common DIFFERENCES). The C++ behaviour is in
`docs/known-issues-in-cpp-client.md` #45-#47.

Fixed in the port, not differences: a 03:00:00 trigger never fired on the
spring night (the one-hour look was past the one-minute catch-up), and every
trigger in the repeated autumn hour fired twice even when Qt fired it once.
The ops host also turned local wall-clock times into epoch milliseconds as if
they were UTC (Readiness stamps, Activity panel ages); it now passes
`DateTime<Local>`.

## Differential (item 175)

`tests/differential.rs` replays 4,800 random (seeded) cases from
`oracle/ops_differential/gen_cases.py` through the original's rules under
Qt 6.4 (`oracle/ops_differential/build.sh`, `TZ=UTC`) and through the port:
find and replace, the readiness check, rundown versions, Shotbox rules and
its stored document, time triggers, the as-run rules and CSV line, watch
folders and the template installer's path rules and `installFile`. Inputs
lean on Unicode case folding and full case mapping, UTF-16 order, Unicode
spaces, non-ASCII digits, controls and XML/CSV/AMCP specials.

Fixed in the port, not differences:

- The Shotbox's stored document wrote `<items></items>` for an empty
  Shotbox and kept control characters (U+0001..U+001F other than tab and
  line breaks, U+FFFE, U+FFFF) in values, which made a document no XML
  reader opens. It now writes `<items/>` (and `<item/>`) and leaves those
  characters out, as `QXmlStreamWriter` does. <!-- difference: ops/shotbox-s-stored-document-wrote-items -->
- `template_installer::clean_path` turned `/../a` into `/a` and an empty path
  into `.`; Qt 6.4's `QDir::cleanPath` keeps both. It is now qtcompat's
  `clean_path`. Install answers never depended on it (pushed paths can't hold
  `..`), and every `installFile` answer and written file already matched. <!-- difference: ops/template-installer-clean-path-turned-into -->

Left as differences:

- **Readiness, `%N` in names.** The locked-channel line is built with
  `.arg(label).arg(channel).arg(device)`, so a label holding `%1`..`%99` is
  filled again by the next call (`'%1' on channel 2` reads `'2' goes to
  channel Main on %3`). The port writes names as typed. The test checks the
  original's line is exactly what chained calls make.
  `docs/known-issues-in-cpp-client.md` #50. <!-- difference: ops/readiness-n-names -->
- **Cut surrogate pairs.** Find and replace's excerpt can cut a character
  outside the BMP in half; Qt keeps the lone half, a Rust string can't, so
  the port shows U+FFFD there (the golden reader maps lone halves the same). <!-- difference: ops/cut-surrogate-pairs -->

## Oracle

`oracle/ops/build.sh <casparcg-client checkout>` builds the original
TemplateInstaller and rules against Qt 6.4 (`qt6-base-dev`) and rewrites
`tests/golden/ops_oracle.txt`, `ORIGINAL_COMMIT` and `QT_VERSION`.

## Trigger Banks contrast (item 121)

- The unlit B1-B9 labels were grey on grey (100 on 60), invisible on the
  Light theme. They are light grey now, or white or black where that would
  fall under WCAG AA on the panel's background. <!-- difference: ops/unlit-b1-b9-labels-grey-grey -->

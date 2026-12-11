# Locale, time zone and daylight saving (item 146)

Every `QLocale`, `QDateTime`, `QDate`, `QTime` and `QTimeZone` use in the
original client (`src/`, at the commit in
`crates/caspar-ui/tests/golden/locale_time/ORIGINAL_COMMIT`), what it depends on,
and where the Rust client stands.

## How it is checked

`oracle/locale_time/build.sh <casparcg-client>` compiles the original's
`Common/*.h` rules against Qt 6.4 and replays `oracle/locale_time/cases.txt`
(written by `gen_cases.py`) once per zone with `TZ=<zone>`, under `C.UTF-8`,
`de_DE`, `fr_FR`, `ar_EG`, `fa_IR`, `hi_IN`, `th_TH` and `ja_JP`. It refuses to
write the golden file unless every locale prints the same bytes.
`crates/caspar-ui/tests/locale_time.rs` replays the same cases through the
Rust code with `chrono_tz` zones.

Zones: Europe/Amsterdam, Europe/London, America/New_York (one-hour changes at
different local hours), Australia/Lord_Howe (half-hour change),
America/Sao_Paulo 2018-19 (change at midnight, so a whole day starts in the
gap), Asia/Kolkata (half-hour offset, no DST) and UTC. Each change gets three
hours of once-a-second time-trigger looks (and a late timer, every 7 s),
eleven instants for every written stamp, and stamps read back at wall times
in the skipped and repeated hours.

## Locale

The original never formats or reads a date or number through the system
locale: `QDate/QDateTime/QTime::toString(format)` use English names in Qt 6,
`QString::number`/`arg` are the C locale, and the one explicit `QLocale` is
`QLocale::c()` for the cache server's HTTP date. The oracle proves it for the
eight locales above (including Arabic, Persian, Hindi and Thai digits). Rust's
`chrono` formats and `format!` are locale-free too, so there is nothing to
match; `tests/locale_time.rs` checks the outputs byte for byte.

## Where local time is used

| Original | What | Rust | Status |
|---|---|---|---|
| `TimeTriggers.cpp`, `Common/TimeTriggerRules.h` | Fire-at items: due, countdown, badge | `caspar_common::time_trigger_rules`, `caspar_ops::time_triggers` | **Fixed**: compared naive wall times, so a 03:00 trigger never fired on the spring night and the repeated hour fired twice. Now zone-aware; see `crates/caspar-ops/DIFFERENCES.md` |
| `AsRunLogWriter.cpp`, `Common/AsRunLog.h` | As-run date/time fields, daily file | `caspar_common::as_run_log`, `caspar_ops::as_run_writer` | Matches (local wall time, as written) |
| `RundownVersions*.cpp/.h` | Version file names, dialog times | `caspar_common::rundown_versions`, `caspar_ops::rundown_versions` | Matches; a stamp in the skipped hour is kept (caspar-common DIFFERENCES) |
| `BugReport.cpp`, `Common/BugReportRules.h` | Folder name, today's/yesterday's logs, dump age in days | `caspar_common::bug_report_rules`, `caspar_updater::bug_report` | Matches |
| `ServerDownloadDialog.cpp`, `ServerConfigDialog.cpp`, `Common/ServerReleases.h` | Config backup names; GitHub dates shown in local time | `caspar_common::server_releases`, `caspar_updater::server_download` | Matches |
| `Shell/Main.cpp`, `Common/LogRetention.h`, `Common/StartupGuard.h` | Log line stamps, daily log file, retention, start marker | `caspar_log`, `caspar_common::{log_retention, startup_guard}` | Matches |
| `RunSheet.cpp`, `LiveRunSheet.cpp` | "ddd d MMM yyyy, HH:mm" header, live clock | `caspar_sheets::{run_sheet, live_run_sheet}` | Matches |
| `LogViewerDialog.cpp` | Day picker labels | `caspar_panel_status::log_viewer::day_label` | Matches |
| `ClockWidget.cpp` | Two clocks in any zone, GMT offset label | `caspar_panel_status::clock` (`chrono_tz`) | Matches, offset follows DST |
| `RundownTimingBar.cpp`, `GatewayCommand.cpp` | Seconds since local midnight; time-of-day gateway condition | `caspar_ui::rundown_vm`, `caspar_ui::rundown_host` | Matches (wall clock, as the original) |
| `MediaListing.h` | Server media date tooltip | `caspar_common::media_listing` | Matches; a stamp in the skipped hour is kept |
| `SheetCacheServer.cpp` | `Last-Modified` (C locale, GMT), `X-Sheet-Cached-At` (UTC ISO) | `caspar_sheets::cache_server` (`DateTime<Utc>`) | Matches |
| `SheetDataResolver.cpp`, `RelayClient.cpp`, `PushWindow.cpp`, `InspectorTemplateWidget.cpp`, `ServerStatusPanelWidget.cpp` | "Nm ago" ages, cached-at | epoch ms or `DateTime<Utc/Local>` | Matches (real seconds) |
| `StatusBarWidget.cpp`, `HttpResponsePanelWidget.cpp`, `SheetsPanelWidget.cpp` | "HH:mm:ss" stamps | `Local::now()` | Matches |
| `ReadinessDialog.cpp`, `ActivityPanelWidget.cpp` (through the ops host) | epoch ms | `caspar_ui::host::ops` | **Fixed**: the host read local wall time as UTC, off by the zone's offset |
| `SettingsDialog.cpp` | Time zone list with current offsets | `caspar_panel_settings::session::time_zone_choices` | Matches |
| `CasparDevice`, `LoudnessMonitor`, `AudioMeterWidget`, `MediaInfoClient`, `FrozenRules`, `TemplateInstaller`, `ServerConfigFile`, `OscTimeWidget` | `currentMSecsSinceEpoch` only | epoch ms / `Instant` | Not zone dependent |

## Behaviour across a change (both clients)

- A "Fire at" time in the skipped spring hour does not fire that night; it
  waits for the next day. Only a change at midnight moves it to the first
  moment after the gap.
- A "Fire at" time in the repeated autumn hour fires at each of its two
  moments.
- As-run lines, logs, version and backup names are local wall time and repeat
  in the autumn hour, as in the original (names carry no offset).
- The clocks and their GMT labels follow the change at the instant it happens.

## Random cases across the change (item 172)

`oracle/dst_triggers/build.sh <casparcg-client>` replays 150 seeded random
cases (`gen_cases.py`) through the original's rules with `TZ=` set, and
`crates/caspar-ops/tests/dst_differential.rs` replays them through the port:

- Europe/Amsterdam, Australia/Sydney, America/Santiago (change at midnight),
  Pacific/Auckland and Australia/Lord_Howe (half hour), both 2026 changes.
- Time triggers: twelve "Fire at" times per case, most in or at the edges of
  the skipped or repeated stretch, both spellings (`H:mm:ss`, `HH:mm`);
  `TimeTriggers` armed and ticked for three hours by a timer that is late,
  ticks twice, sleeps past the one-minute catch-up and sees the clock stepped
  back. Every badge countdown and fire is compared.
- As-run: 40 commands across the change through `AsRunWriter`: the file each
  goes to and the line written.
- Rundown versions: names around the change, ones in the skipped and repeated
  stretches and the same name twice: read back, newest first, and Keep N.
- Auto-save copies are named after the rundown only and their timer counts
  real minutes, so a change does not reach them.

Everything matches except where Qt asks glibc which of two moments a repeated
wall time is (`crates/caspar-ops/DIFFERENCES.md`). What the C++ client gets
wrong on those nights is `docs/known-issues-in-cpp-client.md` #45-#47.

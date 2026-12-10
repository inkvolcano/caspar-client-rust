# Clocks: wall time and monotonic time (work item 296)

A clock jump (an NTP correction, an operator setting the time, a machine
waking with its clock fixed) moves the wall clock (`QDateTime`, `QTime`,
`chrono::Local`) but not the monotonic one (`QElapsedTimer`, the clock
`QTimer` runs on, `std::time::Instant`, tokio's timers). Each timer of the C++
client is listed with the clock it reads, and the Rust code that does the
same job with the clock it reads. They agree everywhere; the three rows marked
**fixed** were on the wall clock in Rust until this item, and the row marked
**differs** is a C++ bug the port does not repeat.

Daylight saving changes are `docs/locale-time.md`; sleep and resume are
`docs/network-environment.md`.

| What | C++ client | Clock | Rust | Clock |
|---|---|---|---|---|
| Time triggers ("Fire at") | `TimeTriggers::tick`, a 1 s `QTimer`; `TimeTriggerRules::due(lastLook, now)` on `QDateTime::currentDateTime()` | wall (looked at once a second on a monotonic timer) | `caspar_ops::TimeTriggers::tick`, called once per wall-clock second by `host/ops.rs`; the same `due` rule | wall |
| Time trigger countdown badges | `TimeTriggerRules::countdown(at, now)` | wall | `rules::countdown` | wall |
| Rundown timing bar: Ends, over/under | `RundownTimingBar::refreshClock`, `QTime::currentTime()` | wall | `rundown_vm.rs`, `chrono::Local::now().time()` | wall |
| Gateway conditions (time of day) | `GatewayCommand::getEffectiveExitLabel`, `QTime::currentTime()` | wall | `rundown_host.rs`, `chrono::Local::now().time()` | wall |
| As-run log timestamps and daily file | `AsRunLogWriter`, `QDateTime::currentDateTime()`, `QDate::currentDate()` | wall | `caspar_ops::AsRunWriter` (`DateTime<Local>`) | wall |
| Log line timestamps, daily log file | `Main.cpp` message handler | wall | `caspar-log` | wall |
| Status bar message timeouts | `StatusBarWidget`, single-shot `QTimer` | monotonic | `caspar_panel_status::StatusBar`, fed `HostedPanels::mono` | monotonic (**fixed**: was wall) |
| Duration (iNews) countdown | `DurationWidget`, `QElapsedTimer` | monotonic | `caspar_panel_status::Duration`, fed `HostedPanels::mono` | monotonic (**fixed**: was wall, twice: when it started and when drawn) |
| Timed channel locks | `DeviceManager`, `QElapsedTimer` + 1 s `QTimer` | monotonic | `caspar_core::DeviceManager`, tokio `Instant` + interval | monotonic |
| Item Delay / Duration / Auto Play timers | the item widgets' `QTimer`s | monotonic | `caspar-onair` timers (`OnAirHost::now_ms`, `Instant`) | monotonic |
| Frozen-clip alarm | `RundownMovieWidget::checkFrozen`: monotonic `QTimer`, but compares `QDateTime::currentMSecsSinceEpoch()` with the wall time of the last change | wall difference | `caspar-onair` engine: both times on its monotonic clock | monotonic (**differs**: a clock set back hid the alarm in C++, known issue 57) |
| Clip time display (OSC time widget) | `OscTimeWidget`, `currentMSecsSinceEpoch()` | wall | `caspar_panel_status::OscTime`, `now_ms` from the wall clock | wall |
| Activity panel ages, live run sheet | `ActivityPanelWidget`, `LiveRunSheet`, `currentMSecsSinceEpoch()` | wall | `hosted.rs` `now_ms` | wall |
| Auto-save interval | `RundownWidget::autoSaveTimer`, `QTimer` | monotonic | `host/rundown_file.rs`, `Instant` | monotonic |
| AMCP reconnect (5 s) | `AmcpDevice::reconnectTimer`, `QTimer` | monotonic | `caspar-amcp` connection, tokio `Instant` | monotonic |
| Failed name lookups kept 30 s | `CasparDevice::resolveIpAddress`, `currentMSecsSinceEpoch()` | wall | `caspar_amcp::resolve`, `Instant` | monotonic (a clock set back kept a failed lookup for as long as the jump in C++; harmless either way) |
| Server release watcher (1 min, then daily) | `ServerReleaseWatcher`, `QTimer` | monotonic | `caspar_updater::release_watcher`, `tokio::time::sleep` | monotonic |
| What's New after start (10 s) | `QTimer::singleShot` | monotonic | `app.rs` `WHATS_NEW_AFTER`, `Instant` | monotonic |
| Sheets cache ages, relay report age | `SheetDataResolver`, `RelayClient`, wall ms | wall | `caspar-sheets`, `chrono::Utc` | wall |
| Media info cache (scanner) | `MediaInfoClient`, `currentMSecsSinceEpoch()` | wall | `caspar_ops::MediaInfoClient`, wall `now_ms` | wall |
| Template installer lockout | `TemplateInstaller`, `currentMSecsSinceEpoch()` | wall | `caspar_ops::template_installer`, `Utc::now()` | wall |

## What a jump does, in both clients

- **Time triggers.** A jump forward of more than a minute fires nothing that
  was skipped ("at most a minute is caught up"); a jump back fires nothing at
  the jump, and a trigger whose time comes round again fires again. Both
  clients run the same rule; the random differential
  (`oracle/dst_triggers`, `crates/caspar-ops/tests/dst_differential.rs`)
  replays timers that are late, asleep for minutes and see the clock stepped
  back, against the C++ rule.
- **Ends and over/under** follow the new wall clock at once in both.
- **Status messages and the Duration counter** keep their real length
  (`hosted::tests::status_timeouts_and_duration_ignore_wall_clock_jumps`).
- **Clip time displays** (wall clock in both) can show a step for one update
  after a jump; the next OSC message puts them right.

## Not run here

The work item suggested `faketime` jumps on both full applications. The
table above was built from the code instead: every `currentDateTime`,
`currentTime`, `currentMSecsSinceEpoch`, `QElapsedTimer` and `QTimer` use in
`src/` against every `Local::now`, `Utc::now`, `SystemTime::now` and
`Instant::now` in the port. The only behaviour that depends on it end to end,
time triggers, has the differential above.

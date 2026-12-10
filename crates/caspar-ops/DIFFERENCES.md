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
  Linux for this reason). The port passes the whole test on every platform.
- **Template installer, listings.** Pack files and digests are listed in
  sorted order. The original uses filesystem order, which differs between
  platforms. Hidden files are skipped, as QDir does by default.
- **I/O error texts.** Error messages that carry an OS error come from
  `std::io::Error`, not `QFile::errorString()`, so the wording differs.
- **Time trigger badges and watch-folder "gone" state** are keyed by
  (rundown index, item id) instead of by widget pointer.
- **Simple mode icon picker** is a text field until the icon dialog
  (work item 19) lands.
- **Channel badge colours** use the default HSL parameters; the configurable
  ones belong to caspar-common batch C.
- **KeepAwake** calls `SetThreadExecutionState` on Windows and does nothing
  elsewhere, like the original. `pretty_product_name` (as-run header) is an
  approximation on Windows and macOS.

## Stand-ins to remove at merge

- `src/deps.rs`: traits for config, devices, rundown view, trigger banks,
  missing media and Sheets. Replace with caspar-db / caspar-core types.
- `src/rules/qt.rs` (qtcompat).
- `as_run_writer::home()` uses `std::env::home_dir()`. Switch to
  `caspar_settings::paths` (the `QDir::homePath()` port) when it lands, so
  the AsRun, Logs and AutoSave folders resolve through one function.
- When wiring the as-run writer into caspar-core, pass the **untrimmed**
  `ConnectionEvent::MessageWritten` text, as the original logs it.
- `media_info_client::fetch` is a blocking std HTTP GET; swap for the shared
  HTTP client once caspar-web is wired in.

## Oracle

`oracle/ops/build.sh <casparcg-client checkout>` builds the original
TemplateInstaller and rules against Qt 6.4 (`qt6-base-dev`) and rewrites
`tests/golden/ops_oracle.txt`, `ORIGINAL_COMMIT` and `QT_VERSION`.

# Line coverage of the window host and on-air paths

Work item 367: the caspar-ui host modules (`host/*.rs`, `app.rs`, `services.rs`,
`rundown_host.rs`, `onair_host.rs`) and `caspar-onair`, measured with cargo-llvm-cov
(as `coverage.yml` does), and tests added for the branches that change what goes to a
server or to disk.

## Measuring it locally

```sh
rustup component add llvm-tools-preview
cargo install cargo-llvm-cov --locked
cargo llvm-cov -p caspar-ui -p caspar-onair -p caspar-client -p caspar-e2e --no-report --no-fail-fast
cargo llvm-cov report -p caspar-ui -p caspar-onair -p caspar-client -p caspar-e2e --lcov --output-path lcov.info
```

A test process that aborts can leave a `.profraw` file with a corrupt header, and then
`report` fails with "no profile can be merged". Delete the files `llvm-profdata show`
rejects in `target/llvm-cov-target/` and run `report` again.

Measuring only these four crates gives a lower bound: `coverage.yml` runs the whole
workspace, where other crates' tests reach these files too.

## Before and after (2026-12-10)

No host module or on-air file was under 60 % before; the lowest was `rundown_host.rs`.
Files whose numbers moved:

| File | Before | After |
|---|---:|---:|
| caspar-ui/src/rundown_host.rs | 39.6% (21/53) | 100.0% (121/121, with its tests) |
| caspar-ui/src/app.rs | 70.8% (1360/1922) | 73.3% (1411/1925) |
| caspar-onair/src/group.rs | 74.5% (35/47) | 76.6% (36/47) |
| caspar-onair/src/player.rs | 80.1% (335/418) | 95.9% (401/418) |
| caspar-ui/src/services.rs | 88.8% (159/179) | 89.1% (163/183) |

Unchanged and already above 60 %: help.rs 73 %, as_run_export.rs 77 % (the rest is
the dialog's drawing), ops.rs 78 %, server_config.rs 80 %, item.rs 83 %,
repository.rs 85 %, gateway.rs 87 %, core.rs 89 %, rundown_file.rs 89 %, and every
other host file at 90 % or more.

## What the new tests cover

- `crates/caspar-ui/tests/window_host_paths.rs` (the real window, a fake server):
  an OSC `/control/<id>/play` on the client's registry plays that row on the server
  (`CasparApp::remote_triggers`); a GPI pulse bound to Play plays the current row
  (`CasparApp::playout`, with a fake GPI box through `Services::replace_gpi`); a
  `SaveRundownEvent` on the bus writes the rundown file; Clear Menu empties the
  database's recent list; Save as Preset stores the selected rows in the database.
- `crates/caspar-onair/tests/player_paths.rs`: a previewed item played clears its
  preview layer (`CLEAR 2-10`); `execute_play`; the Inspector's Auto-Loop box;
  `channel_cleared` and `stop_all_auto_loops` ending a loop; a group disabled while
  its loop counts down (`Rundown::set_item_disabled`, as Ctrl+D) stops it at once.
- `rundown_host.rs` unit tests: what a playing row reads from the core (preview
  channel, CasparCG server or not, Library, channel locks, Autostep) and from the
  settings.

## Fixed on the way

- `CoreRundownHost::in_library` answered true for every name, so the window showed an
  Activity row for a clip the server's library does not have (OSC, GPI and pump plays).
  It now looks the clip up as C++ does (`getLibraryByNameAndDeviceId` on the server's
  id, `RundownTreeWidget::fireActivityEvent`), like caspar-onair's core host.

## Left as found

- What is still not reached in `app.rs` is mostly drawing (lock and preview borders,
  menus), the Windows-only restart, and `run()`.

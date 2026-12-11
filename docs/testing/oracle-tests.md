# Tests that need the original client

Some tests compare the port with the compiled C++ client (or with Qt itself)
and cannot run in the ordinary `cargo test`: they are `#[ignore]`d, or they
skip themselves when no oracle binary is given. This page lists every one of
them and the workflow that runs it, so none is left running nowhere (item 254).

Most run in the oracle nightly (`.github/workflows/oracle-nightly.yml`), which
calls `tools/ci/run-oracles.sh` against casparcg-client `main`. That script
runs every `oracle/<name>/build.sh` (except `suites` and `perf`), then
`common_rules`, `db_oracle`, `gpi`, `gpi_differential`, `osc_differential` and
`smoke_rust`. A `build.sh` that drives an ignored test is listed under it.

## Ignored tests

| Test | Ignore reason | Run by | Workflow |
|---|---|---|---|
| `caspar-db` `tests/differential.rs` `write_the_scripts` | run by oracle/db_differential/build.sh | `oracle/db_differential/build.sh` | oracle nightly |
| `caspar-db` `tests/differential.rs` `live_random_sequences` | needs the C++ oracle | `oracle/db_differential/build.sh <client> <n>` | oracle nightly, 100 fresh seeds (`DB_DIFF_LIVE`) |
| `caspar-db` `tests/reverse.rs` `write_the_session_script` | run by oracle/reverse/build.sh | `oracle/reverse/build.sh` | oracle nightly |
| `caspar-commands` `tests/reverse.rs` `write_what_the_rust_client_writes` | run by oracle/reverse/build.sh | `oracle/reverse/build.sh` | oracle nightly |
| `caspar-settings` `tests/reverse.rs` `write_what_the_rust_client_writes` | run by oracle/reverse/build.sh | `oracle/reverse/build.sh` | oracle nightly |
| `caspar-panel-library` `tests/reverse.rs` `write_what_the_rust_client_exports` | run by oracle/reverse/build.sh | `oracle/reverse/build.sh` | oracle nightly |
| `caspar-ops` `tests/reverse.rs` `write_what_the_rust_client_leaves` | run by oracle/reverse/build.sh | `oracle/reverse/build.sh` | oracle nightly |
| `caspar-settings` `tests/reverse.rs` `write_native_push_settings` | run by reverse-native.yml | registry (Windows) and plist (macOS) read back by Qt | `reverse-native.yml` (on settings/reverse changes, manual) |
| `caspar-osc` `tests/differential.rs` `live` | needs the C++ oracle | `oracle/osc/differential.sh <client>` | oracle nightly, 5,000 fresh cases (`OSC_DIFF_CASES`) |
| `caspar-osc` `tests/differential.rs` `bless` | rewrites the committed corpus | `BLESS=1 oracle/osc/differential.sh <client>` | by hand, after changing the generator |
| `caspar-preview` `tests/differential.rs` `write_cases` | writes the cases for the oracle | `oracle/preview/differential.sh` (called by `oracle/preview/build.sh`) | oracle nightly |
| `caspar-rundown` `tests/differential_xml.rs` `live_against_the_original` | needs the C++ oracle | `oracle/rundown_diff/build.sh` (fresh seed, then the fixed-seed golden) | oracle nightly |
| `caspar-settings` `tests/differential_formats.rs` `random_trees_match_qt` | needs Qt (`SETTINGS_DIFF_QT`) | `settings-differential.yml` | on settings/qtcompat changes, weekly (Tue) with a fresh seed |
| `caspar-settings` `tests/differential_formats.rs` `random_raw_files_match_qt` | needs Qt (`SETTINGS_DIFF_QT`) | `settings-differential.yml` | as above |
| `caspar-settings` `tests/differential_formats.rs` `random_trees_match_qt_native` | needs Qt, writes native settings | `settings-differential.yml` (Windows, macOS) | as above |
| `caspar-amcp` `tests/golden.rs` `print_the_ports_replies` | prints the port's replies for review; checks nothing | by hand | none needed |
| `caspar-ui` `src/a11y.rs` `print_tab_orders` | prints the Tab orders for docs/accessibility.md | by hand | none needed |
| `caspar-db` `tests/{compat,oracle,differential}.rs` (4 tests, Windows only) | a new database on Windows also gets a Localhost device | ignored on Windows only; run on Linux and macOS | ci |

## Tests that skip without an oracle

These are ordinary tests. Without the variable they check the committed golden
files (or skip the live part); with it they also run fresh random cases against
the C++.

| Test | Variable | Set by | Workflow |
|---|---|---|---|
| `caspar-amcp` `tests/differential.rs` | `AMCP_ORACLE`, `CONTROL_ORACLE` | `oracle/differential_amcp/build.sh` | `differential-amcp.yml` (nightly 10,000 cases, 500 on PRs; `DIFF_REQUIRE_ORACLE=1` makes a missing oracle fail) |
| `caspar-playout` `tests/differential.rs` | `PLAYOUT_ORACLE` | `oracle/differential_amcp/build.sh` | `differential-amcp.yml` |
| `caspar-gpi` `tests/differential.rs` | `GPI_ORACLE` | `oracle/gpi/differential.sh` | oracle nightly, 400 cases |
| `caspar-repository` `tests/differential.rs` | `RRUP_ORACLE` | `oracle/repository/build.sh` | oracle nightly, 5,000 cases |
| `caspar-preview` `tests/differential.rs` | `CASPAR_PREVIEW_DIFF_ORACLE` | `oracle/preview/differential.sh` | oracle nightly |
| `qtcompat` `tests/differential.rs` | `QTCOMPAT_DIFF_ORACLE`, or builds it with the system Qt | itself, when `qt6-base-dev` is installed | oracle nightly (ci has no Qt, so it skips there) |
| `caspar-dnd` `tests/macos_qt.rs` (macOS only) | `CASPAR_QT_DND_PEER` | `macos-dnd.yml` (builds `oracle/dnd_mac` with Qt 6.5.3) | `macos-dnd.yml`, on caspar-dnd changes |

## Scripts outside `oracle/<name>/build.sh`

| Script | What it checks | Workflow |
|---|---|---|
| `oracle/osc/differential.sh` | fresh OSC packets vs oscpack and OscSender | oracle nightly (`osc_differential`) |
| `oracle/preview/differential.sh` | preview rules, loudness and meters vs the C++ | oracle nightly (from `oracle/preview/build.sh`) |
| `oracle/smoke/rust.sh` | the smoke show on the Rust window vs the C++ capture | oracle nightly (`smoke_rust`) |
| `oracle/wire/build.sh` | wire traffic on connect, 10 min idle, auto refresh, a server drop and a late server, C++ and Rust recorded live side by side (no golden file); docs/parity/wire-traffic.md | oracle nightly (`wire`) |
| `oracle/visual_status/build.sh` | C++ status panel pictures and texts (`tests/visual/status/golden`) | oracle nightly; the Rust side is `tests/visual/status/run.sh`, by hand |
| `oracle/gpi/differential.sh`, `oracle/common_rules/run.sh`, `oracle/db_oracle.sh`, `oracle/gpi/run.sh` | see `tools/ci/run-oracles.sh` | oracle nightly |
| `oracle/xml_names/build.sh` | name characters QXmlStreamReader takes, for `qtcompat::xml_utils` (`crates/qtcompat/tests/xml_utils.rs`) | oracle nightly (Qt only; the test reads the committed golden file) |
| `oracle/suites/build.sh` | the original's own test suites | `oracle.yml` |
| `oracle/perf/build.sh` | C++ timings for docs/performance.md | by hand |
| `tools/ci/text-audits.py` | docs/strings.md and docs/log-messages.md against the pinned original | ci (`text-audits`) |

When you add an ignored test that needs the original, give it a reason that
names the script that runs it, make sure a workflow runs that script, and add a
row here.

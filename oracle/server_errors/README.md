# Server error replies

What the C++ client and the Rust window show when the server refuses what
they send (work item 359). The report is `docs/parity/server-errors.md`.

- `build.sh <casparcg-client>`: builds the C++ application (as
  `oracle/smoke/build.sh`), plays `fixtures/server_errors.scenario` twice
  under Xvfb with an AT-SPI bus and writes `fixtures/server_errors.transcript`
  when the two captures agree (about 35 minutes each).
- `rust.sh [binary]`: the same on `target/release/caspar-client`, then
  `compare.py`. Run it alone on the machine: under heavy load the Rust
  window has been seen to ignore arrow keys for a whole run.
- `make_scenario.py`: writes the scenario (kinds x commands, then listings).
- `surfaces.py PID`: the window's failure texts and extra windows over
  AT-SPI (system Python with pyatspi).
- `with_atspi.sh CMD`: Xvfb + AT-SPI bus with a screen reader announced
  (AccessKit builds its tree only then); run under `dbus-run-session`.
- `compare.py CPP RUST DIFFERENCES`: step by step, failure lines that only
  name a different reply of the same code count as C++ issue 2, lines after a
  C++ `400` as issue 1; `fixtures/server_errors.differences` excuses the rest
  by C++ issue number.

Needs, besides `oracle/smoke/build.sh`'s list: `at-spi2-core dbus
python3-pyatspi`.

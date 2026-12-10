# On-air smoke show

What the C++ client sends on air for one show, step by step, so the Rust
client can be held to it (`crates/caspar-e2e/tests/onair_smoke.rs`).

- `build.sh <casparcg-client>` builds the whole original application, starts it
  under Xvfb against `fake_server.py`, opens
  `crates/caspar-e2e/tests/fixtures/smoke.xml` and plays
  `fixtures/smoke.scenario` twice; the two captures must agree, and the result
  becomes `fixtures/smoke.transcript` (with `smoke.ORIGINAL_COMMIT`).
- `rust.sh` plays the same steps on the Rust window (`target/release/caspar-client`)
  and diffs with the transcript. It passes once the shell plays rundowns; until
  then the playout lines are missing and the crate-level test is the check.
- `capture.py <binary> <out> [--keep DIR]` is the driver both use. It creates
  the database by a first start, sets the server (`Server`, 127.0.0.1, a free
  port), the GPI port (a pty answering like `oracle/gpi`'s box: 8 inputs, 4
  outputs) and the OSC ports, hides What's New, removes the startup guard's
  marker, then starts the client with `--rundown`.

A scenario step is one line: `key <xdotool key>`, `gpi <port><level>` (the
box reports a level, e.g. `11` = port 1 high) or `osc <address> <int>`. After
each step the driver waits 0.8 s and writes `== <step>` and the AMCP lines the
server read, without the polling commands (`VERSION`, `INFO`, `CLS`, `TLS`,
`DATA LIST`, `THUMBNAIL`).

Things the capture shows about the original (kept by the port):

- F3 (Load) on a template sends `CG 1-30 ADD 1 CASPAR_TEXT "0" "<data>"`
  (no quotes on the name, play-on-load `"0"`), while Play without a load sends
  `CG ... ADD 1 "CASPAR_TEXT" 1 "<data>"`.
- F6 (Update) on a still sends nothing.
- Stop on an opacity item sends `MIXER 1-10 OPACITY 1` (no duration or tween).
- Clear Channel sends `CLEAR 1` then `MIXER 1 CLEAR`; on a group (here through
  `/control/clearchannel`) the pair is sent once per child.
- GPI on a row without Allow GPI does nothing; `/control/<id>/play` on a
  template plays it without loading first.

# Mutation testing

Line coverage says a test *ran* a line; mutation testing says whether any
test would *notice* that line being wrong. [cargo-mutants] changes the code
one small step at a time (`>` to `>=`, a function body to `Default::default()`,
a match arm deleted, ...) and runs the crate's tests against each change. A
change no test notices is a *missed* mutant: either a test is missing, or the
change cannot alter behaviour (an *equivalent* mutant).

[cargo-mutants]: https://mutants.rs/

## Which crates

The crates whose tests are held to it are listed one per line in
`tools/mutants/crates-*.txt`: `crates-core.txt` holds the on-air core
(items 351-353) and other lists may add more. Settings shared by every run
are in `.cargo/mutants.toml`:

- `profile = "mutants"` (in the root `Cargo.toml`): the test profile without
  debug info, so each mutant builds faster.
- Only the tests of the mutated package run. A few things are tested from
  another package (the cross-tab `TabsPlayout` from `caspar-e2e`); those
  mutants show as missed here and are listed as known survivors.
- `exclude_re`: mutants that cannot change behaviour, each with the reason.
  A pattern names one function so that a real gap elsewhere still shows.

## Running it

```sh
cargo install cargo-mutants --locked     # or the release binary
cargo mutants -p caspar-amcp             # one crate, every mutant
cargo mutants -p caspar-rundown -f crates/caspar-rundown/src/scheduler.rs
cargo mutants -p caspar-amcp --iterate   # only what was not caught last time
```

Results land in `mutants.out/` (`caught.txt`, `missed.txt`, `timeout.txt`,
`unviable.txt`, and a log per mutant). A *timeout* counts as caught: the
mutant made a test hang, which the test run reports. *Unviable* mutants do
not compile and are left out of the score.

A run of a whole crate takes a while: a mutant costs an incremental build
plus the crate's tests, and crates with network or timing tests
(`caspar-gpi`, `caspar-onair`, `caspar-db`) take 20-40 s a mutant. Use `-j`
for parallel jobs (each has its own copy of the tree and target directory)
and `-f` to stay in the files you changed.

## The weekly job

`.github/workflows/mutants.yml` runs every Sunday on the code of the listed
crates that changed in the last 7 days (`--in-diff`), in four shards. By
hand (workflow dispatch) it runs every mutant of one crate, or another number
of days.

The job fails only on a **new** survivor: `tools/mutants/check-missed.py`
compares `missed.txt` with `tools/mutants/known-survivors*.txt` (names without
line and column, so code moving does not make them stale). For each new
survivor either:

1. add a test that fails with the mutant applied (the log in
   `mutants.out/log/` shows the diff), or
2. when it cannot change behaviour, or is only observable from another
   package, add it to `known-survivors.txt` under a `#` line that says why.
   A pattern in `exclude_re` is the better place when it matches one
   function's equivalent mutants and nothing else.

## Scores (items 351-353, 10 December 2026)

Viable mutants (built and tested); caught includes timeouts.

| Crates | Scope | Viable | Before | After |
| --- | --- | ---: | ---: | ---: |
| caspar-amcp, caspar-osc, caspar-gpi | every file | 1,080 | 89.5% (113 missed) | 97.7% (24 missed) |
| caspar-onair, caspar-rundown, caspar-playout | caspar-onair whole; rundown playout engine, Auto-Loop, scheduler, timing, gateways, item state, playout types; playout clear output, fade to black, movie, scheduler, media, command conversions | 954 | 81.0% (181 missed) | 95.5% (43 missed) |
| caspar-commands, caspar-rundown-io, caspar-db | rundown-io and db whole; commands XML reader (`ptree.rs`), `rundown_file.rs`, `rundown_xml.rs` | 959 | 89.5% (101 missed) | 95.5% (42 missed) |

What the tests found on the way:

- `caspar-gpi`: a GPO output replaced while it was mid-pulse with more pulses
  queued stayed in the engine for good (a small leak per replaced setup). The
  queued pulses of a replaced setup are now dropped, as they never fire.
- `caspar-osc`: the JSON reader's integer flag for fractions was dead code
  (`1.0` never parses as an integer). The reader has since been replaced by
  `caspar_common::qt_json` on main (item 329).
- `caspar-commands`: the XML reader's `<?xml ` step was dead code (the search
  for `?>` passes it the same way); removed.

"After" is the `--iterate` re-run plus targeted re-checks of the tests added
last; every survivor left is in `tools/mutants/known-survivors.txt` with why.

Under heavy load (three mutants runs at once) the unmutated baseline of
`caspar-onair` failed twice on `tests/end_to_end.rs`
(`a_rundown_plays_on_its_server_and_the_shadow_in_order_and_on_time`: a
command read 1 ms before it was due). If the weekly job's baseline fails
there, re-run it; locally, add `-- -- --skip a_rundown_plays_on_its_server`.

The rest of `caspar-rundown`, `caspar-playout` and `caspar-commands` (editing,
clipboard, transforms, the per-type command classes) was not part of these
items' runs; the weekly job covers them as they change.

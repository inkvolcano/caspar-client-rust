# CI speed (work item 360) and nightly integration of open PRs (item 361)

## Where the time went (2026-12-10, main at 01a91686)

**The runner queue, not the jobs.** At 11:25 UTC 1,032 workflow runs were
queued and 18 were running. No `ci` run on main had finished since 07:38; the
five newest main runs (08:58 to 10:26) were all still waiting for a runner.
A run's wall time was almost all waiting. The account runs a fixed number of
jobs at once, so what matters is how many *jobs* each push queues:

| Per push to a pull request | Before | After |
|---|---|---|
| `ci` jobs | 17 (3 test, doc, hygiene, 2 deny, windows-cross, msrv, release-scripts, tools, differences, text-audits, notices, unsafe, leaks) | 9 (3 test, doc, windows-cross, msrv, checks, unsafe, leaks) |
| `Fuzz` jobs | 10 (one per target, ~1 min build + 1 min fuzzing each) | 2 (half the targets each) |
| `Coverage`, `Perf gates`, `Latency` | 3 | 3, none for a Markdown-only change |
| Total | 30 | 14 |

Main pushes queued one run per merge and every one had to finish, so with a
merge every few minutes main's runs only grew; each waited behind the last.

**The Linux test job, measured locally** (4 cores, 15 GB, clean `target/`;
GitHub's `ubuntu-latest` has 4 vCPUs and 16 GB):

| Step | Before | After |
|---|---|---|
| `cargo test --no-run` build, full debug info | disk full after 293 s at 58 GB of `target/` | |
| Same build, `debug = "line-tables-only"` | | 215 s, 25 GB |
| `cargo clippy --all-targets` (after the build) | 98 s | 98 s |
| Tests: `cargo test --workspace --no-fail-fast` (one binary at a time) | 483 s, 4 failed | |
| Tests: `cargo nextest run --workspace` (all binaries at once, one process per test) | | 194 s, 1 failed |
| Doctests + updater `end_to_end` (nextest runs neither) | in the above | about 10 s once built |

So the Linux job is about 1 min of apt and toolchain, 1.6 min clippy, 3.6 min
build from cold (less from main's cache) and 3.3 min of tests: under 10
minutes, inside the 15-minute target, without splitting it into partitions.
The longest single test, `caspar-ui::settings_window`, takes 72 s and is the
tail of the nextest run; partitions would not shorten it.

The three failures `cargo test` had and nextest did not were
`caspar-ui` `app::window_prompt_tests::*`: "Attempted to initialize GTK from
two different threads" (two window tests in one process each create a wry
web view). nextest runs each test in its own process. The failure both had,
`caspar-client::startup markers_and_exit_code_of_a_normal_session` ("the
client did not close"), passes alone: it sends one `WM_DELETE_WINDOW` and waits
30 s, and under load the message can arrive before the window handles it.
That is a flake to fix in the test, listed here so it is not mistaken for a
nextest problem.

## What changed

- **nextest** (`.config/nextest.toml`, profile `ci`): fail-fast off, no
  retries (a flake must show), slow after 60 s, killed after 10 min. All three
  OSes. Doctests and `caspar-updater`'s `harness = false` `end_to_end` test run
  in steps of their own after it, so nothing `cargo test` ran is dropped.
- **Line tables instead of full debug info** in `ci.yml` and `coverage.yml`
  (`CARGO_PROFILE_DEV_DEBUG=line-tables-only`). Backtraces and panic messages
  keep file and line; the build fits the runner's disk and links faster.
  Developers keep full debug info locally.
- **One `checks` job** for the steps that need no Rust build (binaries in git,
  cargo-deny, release scripts, Python tool tests, differences index,
  third-party notices, text audits). Each is still its own step with
  `if: ${{ !cancelled() }}`, so one red step does not hide the others; cargo-deny
  advisories keep `continue-on-error`.
- **Fuzz**: one job per target only nightly and by hand (unchanged there,
  corpora saved). Pull requests and main run every target for 60 s in two
  `fuzz-short` jobs that read the target list from `fuzz/Cargo.toml` and
  restore the nightly corpora without saving.
- **Concurrency**: pushes to main share one group per workflow. A main run
  that has started always finishes; a newer merge replaces a main run still
  waiting, so main gets a result for its latest commit instead of a queue
  of every merge. Pull requests still cancel their older run; schedules,
  dispatches and releases are never cancelled. `latency.yml`,
  `autoplay-timeline.yml`, `real-server.yml` and `oracle-qt.yml` grouped by
  `github.ref` with cancel-in-progress, so a merge cancelled the nightly and the
  main run before it (the bug `flakes.md` describes for ci); they follow the
  rule now, and `shortcuts-oracle.yml` has it too.
- **Caches**: only main (and schedules, dispatches, tags) save a rust-cache.
  `windows-cross`, `msrv`, `unsafe`, `leaks`, `coverage`, the fuzz,
  perf, latency, release, settings-differential, symbols and soak caches were
  saved from every pull request, which pushed main's caches out of the
  repository's 10 GB.
- **Markdown-only changes** skip `Coverage`, `Fuzz`, `Perf gates` and
  `Latency` (`paths-ignore: ["**/*.md"]`). `ci` still runs (the differences
  index reads Markdown). The oracle and differential workflows already run only
  when their inputs change (`paths:`), so no oracle is built for an unrelated
  change.

## Not done, and why

- **sccache**: rust-cache restores main's dependency build; sccache's GitHub
  cache backend would add per-crate entries to the same 10 GB, which the
  measured times do not need.
- **Fewer test binaries**: there are 229 (each integration test file links the
  whole dependency tree). Merging each crate's `tests/*.rs` into one binary
  would cut link time and `target/` size further but touches every crate that
  parallel threads are editing; worth doing once they settle.
- **Cancelling the stale queue**: the runs already queued are not touched by
  these rules; cancelling them is nick's call (see `flakes.md`).

## Nightly integration of all open pull requests (item 361)

`.github/workflows/pr-integration.yml` runs `tools/ci/integrate-open-prs.py`
at 01:23 UTC and by hand (Actions, "PR integration", Run workflow):

1. Every open pull request (oldest first, drafts included; label one
   `no-integration` to leave it out) is merged onto main in a throwaway branch,
   with the main thread's rules: a conflict in a Markdown file is resolved as a
   union of both sides, a conflict in `Cargo.lock` keeps the merged side and the
   lockfile is rebuilt at the end. Any other conflict skips that pull request;
   `git merge-tree` then finds which earlier pull request it clashes with, or
   that it conflicts with main itself (it needs a rebase).
2. `cargo clippy -D warnings` and the tests run on the merged tree.
3. When one fails, the pull requests that touch the failing crates are merged
   onto main one at a time, then in pairs, and the command is run again
   (at most 12 extra runs, `probe_limit` input): "fails with #a alone" or
   "fails only with #a + #b together".
4. One issue labelled `pr-integration` lists conflicts and failures by pull
   request pair; it is rewritten when the findings change and closed when every
   open pull request merges and passes together. The run's `pr-integration`
   artifact has `report.json`, `report.md` and every log. Nothing is pushed.

Run it locally in a separate clone (it checks out branches with `-f`):

```sh
git clone https://github.com/inkvolcano/caspar-client-rust /tmp/integ && cd /tmp/integ
python3 -I tools/ci/integrate-open-prs.py run --repo inkvolcano/caspar-client-rust \
    --check "cargo clippy --workspace --all-targets --all-features -- -D warnings" \
    --check "xvfb-run -a cargo nextest run --workspace --all-features"
python3 -I tools/ci/integrate-open-prs.py issue --dry-run
```

First run, 2026-12-10 11:30 UTC (merging only, 62 s): of 57 open pull
requests, 27 merged together; 30 conflicted, 19 of them with main itself
(older pull requests that need a rebase) and 11 with another open pull request.

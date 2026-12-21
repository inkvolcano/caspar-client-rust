# CI speed (work item 360) and nightly integration of open PRs (item 361)

## Where the time went (2026-12-10, main at 01a91686)

**The runner queue, not the jobs.** At 11:25 UTC 1,032 workflow runs were
queued and 18 were running. No `ci` run on main had finished since 07:38; the
five newest main runs (08:58 to 10:26) were all still waiting for a runner.
A run's wall time was almost all waiting. The account runs a fixed number of
jobs at once, so what matters is how many *jobs* each push queues:

| Per push to a pull request | Before | After |
|---|---|---|
| `ci` jobs | 19 (3 test, platform-habits, doc, hygiene, 2 deny, windows-cross, msrv, release-scripts, tools, differences, review-checks, stand-ins, text-audits, notices, unsafe, leaks) | 10 (3 test, platform-habits, doc, windows-cross, msrv, checks, unsafe, leaks) |
| `Fuzz` jobs | 23 (one per target, ~1 min build + 1 min fuzzing each) | 3 (a third of the targets each) |
| `Coverage`, `Perf gates`, `Latency` | 3 | 3, none for a Markdown-only change |
| Total | 45 | 16 |

(Counts as of main 56708ec4; the first version of this page, at 01a91686,
had 30 before and 14 after.)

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
client did not close"), passes alone and fails in every full run with either
runner, so it is not nextest's doing. Its log shows "Unable to listen on port
4250" (another test's client holds the OSC port) and a dialog opening about
11 s after start, after which the window no longer closes within 30 s.
Sending the close request again every 2 s did not help. Not fixed here; it
needs its own look (the client's fixed OSC ports in tests, and what that
dialog is).

## What changed

- **nextest** (`.config/nextest.toml`, profile `ci`): fail-fast off, no
  retries (a flake must show), slow after 60 s, killed after 10 min. All three
  OSes. Doctests run in a step of their own (nextest runs none).
- **What nextest leaves out**, by a binary filter in `.config/nextest.toml`
  (not even listed), runs with `cargo test` in the step "Tests outside
  nextest", each target on an Xvfb display of its own on Linux:
  - `harness = false` targets, which do not answer nextest's `--list`
    (nextest would fail at "creating test list"): `caspar-updater`
    `end_to_end`, `caspar-cleartype` `opengl`, `caspar-ui` `mac_menu_bar` and
    `native_dialog_window` (which answers `--list`, but wants winit's event
    loop on its main thread and a display to itself);
  - tests that drive the X pointer and keyboard with XTest (`caspar-dnd`
    `x11_xdnd`, and `caspar-client`'s binary tests named `shift`, which hold
    Shift: any client another test starts meanwhile would go into a safe
    start): nextest runs tests as separate processes at once, so their
    `static Mutex` no longer makes them take turns, and any other test's
    window on the shared display can sit under the pointer. Their display is
    1920x1080: the tests put windows at x = 1600..1900, so on xvfb-run's
    default 640x480 screen `a_window_on_top_is_not_its_own` failed on every
    run on main as well.

  **A new `harness = false` or XTest test goes in both lists** (the
  `default-filter` and that step).
- **Tests that hold a send time against the clock run alone, first** (the
  `[[profile.ci.overrides]]` group in `.config/nextest.toml`,
  `threads-required = "num-test-threads"`). Next to other tests a busy runner
  held them up for longer than the 100 to 250 ms they allow. A new test of
  that kind goes in that filter.
- Process state that a `static Mutex` guarded (`HOME`, the meter clip level,
  the fake NDI runtime) is now each test's own, so those locks still hold.
- **Line tables instead of full debug info** in `ci.yml` and `coverage.yml`
  (`CARGO_PROFILE_DEV_DEBUG=line-tables-only`). Backtraces and panic messages
  keep file and line; the build fits the runner's disk and links faster.
  Developers keep full debug info locally.
- **One `checks` job** for the steps that need no Rust build (binaries in git,
  one Qt JSON, cargo-deny, release scripts, Python tool tests, differences
  index, review checks, stand-ins, text audits, manual parity, third-party
  notices). **Add a new no-build check there as a step, not as a job.** Each
  is still its own step with
  `if: ${{ !cancelled() }}`, so one red step does not hide the others; cargo-deny
  advisories keep `continue-on-error`.
- **Fuzz**: one job per target only nightly and by hand (unchanged there,
  corpora saved per target). A `corpus-bundle` job then saves all of them as
  one cache entry. Pull requests and main run every target for 60 s in three
  `fuzz-short` jobs that read the target list from `fuzz/Cargo.toml`, restore
  that bundle, and cut `fuzz/make_seeds.py` seeds and read seed lists and
  dictionaries as the nightly does; they save no corpus.
- **Concurrency**: unchanged for main. A first version put main's pushes in
  one group per workflow, but GitHub keeps one pending run per group and
  cancels the older pending one, so most merges would have ended cancelled
  and a merge that broke main would only show red on a later one. Main stays
  one group per commit: every merge gets a result. `latency.yml`,
  `real-server.yml` and `oracle-qt.yml` grouped by `github.ref` with
  cancel-in-progress, so a merge cancelled the nightly and the main run
  before it (the bug `flakes.md` describes for ci); they follow the rule now,
  and `shortcuts-oracle.yml`, which had no group, has it too.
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
- **Replacing queued main runs**: see Concurrency above; the job count is
  what shortens the queue instead.
- **Cancelling the stale queue**: the runs already queued are not touched by
  these rules; cancelling them is nick's call (see `flakes.md`).

## Nightly integration of all open pull requests (item 361)

`.github/workflows/pr-integration.yml` runs `tools/ci/integrate-open-prs.py`
at 01:23 UTC and by hand (Actions, "PR integration", Run workflow):

1. `fetch` lists the open pull requests to main by people who can push here
   (branch in this repository, author an owner, member or collaborator, not
   a bot; oldest first, drafts included; label one `no-integration` to leave
   it out) and fetches them. **Pull requests from forks and from bots such as
   Dependabot are never built**: the job runs their build scripts and tests
   in main's context, where a build script could reach main's caches, and a
   Dependabot update is crate releases nobody has read yet. The report lists
   them as left out. When two pull requests' `Cargo.lock` conflict, the
   merge keeps both sides' packages; if cargo still picks a crate release
   that neither main's nor any merged pull request's lockfile pins, nothing
   is built that night and the report says so. This is the only step with a token (read-only), sent as
   a header for the fetches and never written to `.git/config`.
2. `run`, with no token, merges them onto main in a throwaway branch with the
   main thread's rules: a conflict in a Markdown file is resolved as a union
   of both sides, a conflict in `Cargo.lock` keeps the merged side and the
   lockfile is rebuilt at the end. Any other conflict skips that pull request;
   `git merge-tree` then finds which earlier pull request it clashes with, or
   that it conflicts with main itself (it needs a rebase).
3. It runs what ci.yml's Linux test job runs: clippy `-D warnings`, `cargo
   nextest run --profile ci`, doctests and the `harness = false` tests, every
   one even after another fails.
4. For a check that fails, it reads which tests and compile errors failed,
   runs the check on main alone (outside the probe budget, once per failing
   check) and keeps only what main does not fail too, so a red main hides no
   clash. The pull requests touching those crates are then
   merged onto main one at a time, then in pairs, and the check is run again
   (at most 12 extra runs in all, `probe_limit` input; the pair search stops
   at the first pair that brings the failure back): "fails with #a alone" or
   "fails only with #a + #b together".
5. A second job with `issues: write` checks out main afresh and runs main's
   copy of the script on the report (never the merged tree's), keeping one
   issue labelled `pr-integration`: rewritten when the findings change,
   closed when every open pull request merges and passes together. The run's
   `pr-integration` artifact has `report.json`, `report.md` and every log.
   Nothing is pushed and no pull request is commented on.

Run it locally in a separate clone (it checks out branches with `-f`):

```sh
git clone https://github.com/inkvolcano/caspar-client-rust /tmp/integ && cd /tmp/integ
python3 -I tools/ci/integrate-open-prs.py fetch --repo inkvolcano/caspar-client-rust
xvfb-run -a python3 -I tools/ci/integrate-open-prs.py run
python3 -I tools/ci/integrate-open-prs.py issue --repo inkvolcano/caspar-client-rust --dry-run
```

First run, 2026-12-10 11:30 UTC (merging only, 62 s): of 57 open pull
requests, 27 merged together; 30 conflicted, 19 of them with main itself
(older pull requests that need a rebase) and 11 with another open pull request.

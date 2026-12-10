# CI flakes and red runs (work item 269)

Every red or cancelled job in the repository's Actions history up to
2026-12-10 09:30 UTC was looked at: 1,477 runs, of which 692 had finished
(305 green, 274 red, 113 cancelled) and the rest were still queued. The 201
red test jobs' logs were read, and each failing test was followed over time
and across branches and operating systems, to tell a test that fails *now and
then on the same code* (a flake) from one that failed on every run of some
code until that code was fixed (a real failure that was fixed).

Only one run was ever re-run by hand (a release-windows run, red both times
for the NDI download below), so "failed, then passed on a re-run" was looked
for across jobs instead: the same commit green on one run and red on another,
or a test going red and green on one branch without the code under it
changing.

## Why no Windows run on main finished

Two causes, one after the other.

1. **07:01 to 08:59 UTC: ci on main cancelled itself.** Commit 363ad01 set
   `ci.yml`'s concurrency to `group: ci-${{ github.ref }}` with
   `cancel-in-progress: true`. Every merge to main is a push to
   `refs/heads/main`, so each merge cancelled the ci run of the merge before
   it; 20 main runs in a row ended cancelled. The Windows test job is the
   slowest one, so it was always the job still running when the next merge
   came. PR #84 (item 52, merged 08:59) put back per-commit groups on main and
   cancelling only on pull requests.
2. **Since then: the runner queue.** About 780 runs were queued at 09:30.
   434 of them belonged to pull requests already merged or closed and 78 to
   pull request pushes that a newer push had replaced; most workflows other
   than ci had no concurrency group at all, so nothing ever cancelled them.
   Main's own runs wait behind them.

The fix here gives every workflow the rule ci already had (`differential-amcp`,
`linux-distros`, `windows-matrix` and `oracle-nightly` still cancelled on main;
`coverage`, `fuzz`, `oracle`, `release-unix`, `release-windows`,
`reverse-native`, `settings-differential` and `symbols` had no group):

```yaml
concurrency:
  group: <workflow>-${{ github.event.pull_request.number || github.sha }}
  cancel-in-progress: ${{ github.event_name == 'pull_request' }}
```

A newer push to a pull request cancels that pull request's older run; runs on
main, schedules and dispatches are never cancelled. `release-unix` and
`release-windows` are also called by other workflows, so their group adds
`${{ github.workflow }}` (the caller's name): with the caller's group and the
called workflow's group the same, the two would wait on (or cancel) each
other. `release.yml` and `soak.yml` are left without a group: a release must
never be cancelled, and the soak only runs on a schedule.

Closing a pull request does not cancel its queued runs. Runs left queued for
closed pull requests can be cancelled with
`gh api -X POST repos/inkvolcano/caspar-client-rust/actions/runs/<id>/cancel`.

## Flakes: fixed here

| Test or step | Where | Seen | Cause | Fix |
| --- | --- | --- | --- | --- |
| `stopping_a_listener_frees_its_port` (caspar-osc `tests/network.rs`) | Windows | 1 of 61 runs | Two things. The run that failed predates 9f6b3f5: binding `[::]` on Windows then fell back on IPv4 when the port was taken, so a second listener "bound" a port the first one held (fixed in `qtcompat::net::listen_any` since). Left over: `stop()` only aborts the listener's task, and the socket closes when the runtime next polls it; the test gave that a fixed 50 ms. | The test waits up to 5 s for the port to come free. |
| `release-unix` macOS "Smoke test": `hdiutil: couldn't unmount "disk6" - Resource busy` | macOS arm64 | 1 of 26 | The app on the dmg had just run (`--version`), and Spotlight/XProtect still held the volume. | `packaging/macos/detach.sh` retries the detach five times, three seconds apart, then forces it. Used by every step that mounts a dmg (release-unix, release). |
| `a_window_on_top_is_not_its_own` (caspar-dnd `tests/x11_xdnd.rs`) | Linux | every run on main | Not a flake: its windows sit at x = 1600..1900, off xvfb-run's default 640x480 screen. | Runs on a 1920x1080 display of its own (item 360). |

## Flakes: already fixed on main

| Test | Where | Seen | Cause | Fixed by |
| --- | --- | --- | --- | --- |
| `a_panel_panic_during_autoplay_does_not_stop_playout` (caspar-ui) | Linux, mostly the coverage job | 7 runs, all on commits before 07:56 | The panic hook named the stack frames on the panicking thread, which held the on-air engine's lock: about 1 s under coverage instrumentation, so the autoplay hand-over came 335 ms late (`read "two" at 1035 ms, due at 700 ms`) or a command was missing. | 4a5e8a9: the hook only takes the return addresses; the reporter thread names them. Five local runs on today's main all passed. |

## Red runs that were not flakes

These failed on every run of some code, on one OS, until a later commit fixed
them. They are listed because they make up most of the red history and were
easy to mistake for flakes.

| Test or step | OS | Runs | What it was | State |
| --- | --- | --- | --- | --- |
| `shortcuts::egui_input::tests::mac_modifiers_read_like_qt` | macOS | 43 | ⌘ read only from `Modifiers::command` | Fixed by f733a49 (08:30). |
| `settings_dialog::tests::key_sequences_read_like_qt` | macOS | 17 | `Meta` for Ctrl on macOS | Fixed 06:37. |
| `a_server_added_later_is_picked_up_by_a_library_refresh_and_a_removed_one_dropped` (caspar-core `device_flow`) | Windows | 57 | Red on every main commit 06:00-06:39, then green | Fixed 06:40. |
| `a_new_database_answers_the_settings_the_managers_read` (caspar-core `real_crates`) | Windows | 13 | Same database state | Fixed 05:48. |
| `every_answer_is_the_originals` (caspar-common oracle) | Windows | 12 | `\` and `C:` in Linux-made golden answers | Fixed 05:18 (`on_windows` answers). |
| `every_file_in_the_corpus_round_trips_as_in_the_original` (caspar-commands `compat`) | Windows | 8 | The same as the line above, in the rundown corpus: `autosave/copy-2.xml`'s original path `C:\Users\Operator\Rundowns\Late show 100%.xml` gives the stem `Late show 100_` on Windows (Qt on Windows reads `\` as a separator) but the corpus was written on Linux. Red on every Windows run of every branch that had the corpus; green on Linux and macOS of the same commit, which made it look like a flake. | **Fixed here**: the test takes Qt-on-Windows' answer on Windows, as the oracle test does. |
| `rundowns::read_only_folder` (caspar-client `windows_paths`) | Linux, not root (Coverage) | every non-root run | The test expected a save into a 0555 folder to fail, but its rundown was writable: the save's remove fails, and opening the path for writing then overwrites the file in place, as the C++ `saveRundown` does (`QFile::remove` unchecked, then `QFile::open(WriteOnly)`). As root (most containers) the test returns early, so it only went red on runners. | **Fixed** (the test): a read-only rundown there fails and is left alone; a writable one is overwritten in place. Checked as a non-root user: red before, green after. |
| Windows/macOS/Linux clippy | all | 58 | New lints on one branch at a time | Fixed on each branch. |
| release-windows "NDI runtime" (`AccessDenied` from cdn.ndi.tv) | Windows | 18 | The old download URL (`/Runtime/...`) | Fixed 06:39 (`/SDK/NDI_SDK/...` URL, and the installer is cached). |
| release-windows "Updater end to end" `cpp_install_to_rust_and_back` with the real package | Windows | 12 of 12 since it was added at 06:39 | `timed out waiting for the Rust client to be put in place`: the install script never replaced the exe. | **Open.** No Windows run of this step has finished since 06:58 (queue), so whether later commits (b2e47e8, 631c5de) fixed it is unknown. The install script's console is not captured; when this goes red again, the next step is to log `apply-update.cmd`'s output and the staging folder on timeout. A `pause` in the script's failure branches would hang without a console, which fits a timeout. |
| Oracle suites (cmd.exe), release-unix FFmpeg/AppImage, Fuzz, Coverage compile errors, Oracle nightly `the_server_answers_as_the_original` | various | 3-10 each | Code on one branch | Fixed on those branches. |

## How this was collected

```sh
# runs (100 a page), then each finished run's jobs, then red test jobs' logs
gh api "repos/inkvolcano/caspar-client-rust/actions/runs?per_page=100&page=N"
gh api "repos/inkvolcano/caspar-client-rust/actions/runs/<run>/jobs?filter=all&per_page=100"
gh api "repos/inkvolcano/caspar-client-rust/actions/jobs/<job>/logs"
```

From the logs, `test <name> ... FAILED` and `... ok` lines give each test's
result per run; grouping them by branch and commit, in time order, shows
whether a test went red and green on the same code (a flake) or stayed red
until a commit fixed it.

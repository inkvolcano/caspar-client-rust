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
| `release-unix` macOS "Package dmg": `hdiutil: create failed - Resource busy` | macOS arm64 | Once, 12-22 | `hdiutil create` mounts the image to fill it, and Spotlight or XProtect still read the volume as it was unmounted. | `packaging/macos/package.sh` tries up to five times, three seconds apart. |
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

## Nightlies red on unchanged main (2026-12-14 to 12-20)

Nothing was merged after 2026-12-11, yet the scheduled runs on main went red
every night. None was a bug in the client.

| Workflow: test or step | Seen | Cause | Fix |
| --- | --- | --- | --- |
| Fuzz: `qurl` "to_qstring does not round-trip" | 12-14 to 12-20 | An IPv6 zone id holding `]`, then `%3A`: the shown URL has a `:` after the `]` that reads back as a bad port. Qt 6.4.2 does exactly the same (`ep://[::1%25a]%3A9]`). | The target no longer asks those URLs to round-trip; `qtcompat` test `a_zone_id_with_a_bracket_does_not_round_trip_as_in_qt`. |
| Fuzz: `preset_import` export/import | 12-20 | A file starting with three byte order marks: reading drops two (text-mode `QFile`, then `fromUtf8`), writing adds none, so the third is lost on the way back, as in the original. | The check skips a preset that still starts with U+FEFF. |
| Fuzz: `settings_plist` "to_plist(from_plist(x)) does not settle" | 12-23, 12-24 | A string `@ByteArray(@@...)` reads as bytes starting with `@`. Written back as data, Qt's `qtValue` reads data that starts with `@` through `stringToVariant` (Qt 6.4.2 qsettings_mac.cpp), so the `@@` comes back as a string and the next round writes a string. The port does the same as Qt. | The check skips a round that wrote data starting with `@`. |
| Fuzz: `settings_plist` panic in `plist` date.rs (`InvalidComponent("year")`) | 12-25 | A binary plist date past the year 9999: `plist::Date::to_xml_format` can only write four-digit years and panics. A real bug in the port. | `mac::from_plist` writes such dates in ISO 8601's expanded form; test `a_date_outside_four_digit_years_reads_as_expanded_iso_text`. |
| Autoplay timeline: `random_restarts_match_the_oracle` | 1 to 3 of 2,000 cases a night | A command a *timer* sent at the very millisecond a server dropped: the replay threw it away with the operator's commands of that moment, but the original wrote it while its event loop ran up to the moment, so the server got it. | The replay keeps what the timers sent before the moment's steps. |
| Concurrency: `undo_all_returns_the_original_bytes_and_redo_all_the_final` | every night | "Too many local rejects": `recorded_op`'s filter used up proptest's default 65,536 rejects at about 10,000 of the nightly's 20,000 cases. | `max_local_rejects` scales with the case count. |
| Performance gates: `frame_allocs_idle` | 4 of 5 nights | The same commit measured 6,164 to 6,265 allocations a frame on different runners; the budget was 6,200. | Budget 6,400 (nick's decision). |
| Performance gates: "Record in perf-history" | every night | `git rm -rq .` in a fresh orphan branch refuses the staged files, so perf-history was never made and no run had history to compare with. | `git rm -rqf .`. |
| Stress: input latency p95 | 12-14, 12-20 | Search 51 ms, collapse 56 ms, replace 278 ms on a busy runner; the nights between passed on the same commit. | A run over budget is run again; only a second one over budget fails. |
| Oracle nightly | every night | Cut off at its 180-minute limit; and six oracles failed on missing packages or files (openbox, AT-SPI, Qt WebEngine, `dst_triggers/cases.txt`, `import_devices/build.sh` not executable) or on the runner's fonts (`context_menu_keys`). | Limit 355 minutes (the 12-22 run took 330), the packages installed, the cases unpacked from the golden folder, the probe run with DejaVu only. The runner still lays the probe out differently (row heights, tab widths, cursor rects), so `context_menu_keys` now compares every position and size as a placeholder and checks the entries, their order and state and what each key does exactly; the pixel figures were never what the Rust side used. Installing Qt WebEngine for `template_view` made three CMake oracles fail to link, so the nightly leaves it out and lists `template_view` as skipped. Its Rust tests step then ran out of disk (`ld` bus error); the job frees the runner's unused toolchains first and builds tests with line tables only. Its second stage, the Rust tests against the files it regenerated, failed about eight tests in every run from 12-21: the runner had other fonts and hinting than the containers the committed files were made in (`tools/ci/fontconfig`, now installed by the nightly), an 8-bit 640x480 virtual screen (now 1920x1080x24), `localhost.` resolving (the web oracle now swaps it out as the Rust replay does), and a template listing in another filesystem order (compared without order: difference ops/template-installer-listings). Still open: bus `live_random_cases` (thumbnail workers 2 in C++, 1 in Rust in 50 of 2,000 fresh cases) and the startup-marker test under load. |
| caspar-client `startup` and bus `live_random_cases` (Oracle nightly) | every night | `markers_and_exit_code_of_a_normal_session`: "the client did not close". Under plain `cargo test` the five startup tests start real clients side by side, and each listens on the same ports (OSC web socket 4250). `live_random_cases`: 50 of 2,000 fresh cases parted where the original starts a second thumbnail worker for a server whose first one is still fetching, which the port does not do on purpose. | The startup tests take turns (a static Mutex, and a nextest test group of one), and a client that does not close names its open windows. The live bus test excuses cases where, in the step they part, the original ends with more thumbnail workers than the port (difference core/one-thumbnail-worker-per-server). The three committed cases on that list must be recognised by the same check. The C++ bus oracle also picks its ports below the ephemeral range now: one probed free at 49758 was gone before the case listened on it. |
| Settings differential: native (Windows) | 12-16 (weekly) | `windows-latest` became Visual Studio 2026, whose STL dropped the `stdext` checked iterators Qt 6.5.3 uses: `qvarlengtharray.h` error C3861. | `oracle/settings/differential/msvc_stdext.h`, force-included, puts back plain-pointer stand-ins (`windows-2025` has Visual Studio 2026 too). The differences both native legs then showed are in the next section. |
| Oracle Qt 6.5.3 | every night | Cut off at 60 minutes; on 12-18, when it finished, `shortcuts` and `text_fields` came out differently under Qt 6.5.3. | Limit 120 minutes. On 12-20 the Qt 6.5.3 leg still ran out: the `web` oracle's `web_http_oracle` hung for 80 minutes on 6.5.3 (6.4.2 finishes it). `run-oracles.sh` now stops any one oracle after `ORACLE_TIMEOUT` (an hour; 20 minutes in this workflow) and reports it as timed out, so it fails by name. On 12-21 the same hang hit the 6.4.2 nightly (web stopped at 60 minutes, then the job ran out of time), so `oracle/web/build.sh` now stops any one `web_http_oracle` run after 10 minutes and runs it once more. On 12-22 the random run hung all three times on one runner (the 6.5.3 leg passed the same scenarios), so it now tries twice and names the scenario it was stuck in. That named `r770`, `http://[fe80::1%25eth0]:0PORT/…`: on the runners eth0 has a link-local route, so the SYN goes out and nothing ever answers. The oracle now sends such URLs to `%25nosuchif0` and logs `eth0` again, as the Rust replay already did. The Qt 6.5.3 differences are real findings and still fail the compare job. |
| windows-matrix | weekly | 12-21: `package.ps1` failed setting a zip entry's time ("Cannot modify entry in Create mode after entry has been opened for writing") on the new windows-2022 image (PowerShell 7.7; reproduced here with 7.7.1). | Each entry is now created, its time set, and then the file copied in. Behind it, on 12-22 the `windows-11-arm` smoke (x64 build under Prism emulation) crashed at start with 0xC000001D, an illegal instruction, before it connected; the other four rows passed. `smoke.py` now prints the log of a client that stops early: it stopped right after "Drawing the window with OpenGL (glow)", in Mesa's llvmpipe (the test's stand-in GPU), so the ARM rows now draw with softpipe. |
| release-unix smoke (AppImage) | every PR that builds packages | 12-21: `ubuntu-latest` moved to Ubuntu 26.04, where `libasound2` is only a virtual package and apt refuses it ("has no installation candidate"). | The installers ask for `libasound2t64` when apt knows it (Ubuntu 24.04 and later). |
| release-unix smoke (macOS) | every PR that builds packages | 12-22: the Install step calls `packaging/macos/detach.sh`, but the job checked out only `tests/smoke` ("No such file or directory"). | The job checks out `packaging/macos` too. |

## ci red on main (2026-12-11 to 12-21)

`ci` failed on every push to main: 81 tests on Windows, 28 on macOS, and
different timing tests each time on Linux. The rows that say
"client bug", the first two rows and the native settings were faults in the
client; the rest were the tests' own.

| What failed | Where | Cause | Fix |
| --- | --- | --- | --- |
| `updater::run::update_put_back_and_restart_for_real` | Windows | In a folder with `&` in its name `cmd.exe` took the quotes off the script's path, so the update never ran (the original has the same fault). | `platform::script_command` starts it with `/s /c ""<script>""`. |
| `transport_failures_read_as_qt_reads_them` | macOS, Windows | A bad certificate was reported in the system's words, not Qt's. | `qtcompat::network` reads the system's status codes. |
| 45 byte-for-byte comparisons | Windows | Git checked text files out with CRLF. | `.gitattributes`: `* -text`. |
| Window tests that expect one server | Windows | A new database there holds the server "Localhost", as the original's does. | The tests delete it. |
| Tests that read paths, line ends, `\r\n` or the OEM code page | Windows | Expectations written on Linux. | Each expects what Qt does on Windows. |
| Six `caspar-client` `e2e` pictures | Windows, macOS | Text is drawn as Qt draws it there: Semibold on whole pixels on Windows, unhinted on macOS. | One picture per system (`snapshots/<name>.windows.png`, `.macos.png`). |
| `the_window_lays_out_the_same_at_100_150_and_200_percent` | Windows | The panels were fitted to the runner's own monitor, whose height in points halves at 200 %. | `Options::no_os_screens`. |
| Inspector window tests, DeckLink format | Windows | The list drops below its box there and shows ten entries. | The test turns the wheel, as an operator does. |
| `cpp_install_to_rust_and_back` | Windows | The step runs under Git's bash, whose `find` comes before Windows' own: the update script did not see the client running and did not wait. | The test puts `System32` first, as for a client started from Explorer. |
| Menus, dialogs, keys, list rows, timing | macOS | The client follows macOS there (menu bar, ⌘, button order, no cursor blink); the tests expected Linux. | Each expects macOS's behaviour on macOS. |
| Certificate tests | macOS | Test certificates valid for ten years; macOS refuses more than 825 days. | Two-year certificates and a fixed clock. |
| Send times off by 100 to 300 ms | Linux, macOS | Other tests running at the same moment. | They run alone (`.config/nextest.toml`); no limit was raised. |
| `a_file_dialog_left_open_does_not_move_a_timer` | macOS | It counted its own 10 ms steps, but the host's clock also runs in real time: a slow machine reached the end a step early. | It reads the host's clock. |
| `caspar-db`: `two_rust_clients_play_the_scenario_as_two_rust_processes` | macOS and Windows, sometimes | The file was held for a guessed stretch of SQLite's five seconds, sometimes too short for the write to give up; and the five seconds had to be five to the second. | What is left of the hold starts when the write has given up. A wait may take up to twice as long (on macOS, where five seconds took 11, up to a minute), never less. |
| `caspar-leaks`: `a_server_that_keeps_dropping_costs_nothing` | macOS, sometimes | It looked for the 20 ms without a connection and slept through them. | It counts the server's connections. |
| `caspar-resilience`: `the_status_follows_a_drop_...` | Windows, sometimes | One of some hundred database reads took 53 ms; the limit was 50 for every one. | One call in a hundred may pass the limit, none may take 250 ms. |
| `caspar-leaks`: `whats_new_holds_little_while_open_and_gives_it_back` | Linux release build, about one run in three | It measured five frames after opening, while the window still laid its list out in 8 ms slices: up to 18 MB pass through on a fast machine, 3 MB stay. | It measures once the heap is steady. |
| `caspar-onair`: `a_write_that_panics_does_not_stop_the_chain` | Linux, seldom | Rust's own panic report read the test's debug symbols on the engine's thread: 0.2 s here, about a second on a runner, and the next row was late. The client's report does not do that. | The test's own injected panic is not reported. |
| `caspar-ui`: `onair_host` and `shotbox_types` | Windows, sometimes | The on-air clock ran in real time as well as by the test's own steps, so a slow machine reached an end a step early. | The tests stop the clock (`OnAirHost::stop_clock`) and only move it themselves. |
| `caspar-ui`: `help_menu_dialogs_tab_order_is_qts` | Not on a runner; found under load | It asked the real internet for the server builds and expected no answer yet; a quick refusal enables Refresh List. | A network that never answers. |
| `caspar-client`: `update_put_back_and_restart_for_real` | Windows, sometimes | The update script tests, which run side by side, all noted the started build in one file in the temporary folder, and one deleted another's. | A file for each test. |
| `caspar-e2e`: `a_server_restart_mid_show_...` | macOS, once | Each still starts the next one's timer, so the runner's pauses between the test's frames added up: 375 ms over five stills; the limit was 300. | Each still is judged from the frame that could first send it, with the same limit, and no frame may take over 250 ms. |
| The tests that hold a send time against the clock, such as `caspar-onair`'s `end_to_end` (a play 377 ms late) | All three, sometimes | They ran alone and first, seconds after 342 test programs were linked, while the runner was still writing them to its disk: eight of the timing failures were tests number 1 to 8 of some 4,500. | They run alone and last (`priority = -100` in `.config/nextest.toml`); their limits are unchanged. |
| The first play of `caspar-e2e`'s `server_restart` (0.9 s late) and `caspar-onair`'s `end_to_end` (0.4 s) | Linux, once each | A program's code is read from disk when it first runs: about 20 reads for the first play of a debug build whose pages were dropped (measured locally with an empty cache; 5 ms on a fast disk). A runner's disk can be far slower; that part is inferred, not measured there. | Both tests rehearse a play on a rundown of its own before the show they time. |
| `caspar-ui`: `every_setting_changed_in_the_window_matches_the_original`, "Serve a live run sheet" | macOS, once | The client starts its web server in the background; the test looked for it at once. A delay of 300 ms put into the start reproduces it, for all three settings that start the server. | The test waits up to 5 s for a server that is to start. |
| `caspar-e2e`: `the_group_goes_to_air_on_the_server_and_its_shadow` | Linux, once | Headlines came 0.01 ms "early". The engine counts whole milliseconds, so a delay may start up to 1 ms before the moment the test noted; the test allowed nothing. | This test and the five others with the same exact limit allow that 1 ms. |
| Performance gates on main (`rundown_open_2000_ms`, `library_load_10k_ms`, `library_read_10k_ms`, `idle_cpu_percent`) | Linux, three of the pushes of 22 to 24 December | One run was held against earlier runs on other machines. GitHub's runners differ by up to 80 %; the margins (25 % at most, plus the slack) are for two builds on one machine. | When that comparison fails, the oldest of the five earlier commits is built too, and both are measured in turns on the same runner, as for a pull request ([performance-gates.md](../performance-gates.md)). That result decides. |
| `caspar-onair`: `a_write_that_panics_does_not_stop_the_chain` (first play 306 ms late) | Linux, the coverage job, once | The first play read its code from disk, as for `server_restart` above. | It rehearses a play first, and so do the other tests that start with a timed play: `panel_panic_during_autoplay`, `caspar-resilience`'s `playout` and the second test of `end_to_end`. |
| `caspar-real-server`: `a_server_restart_mid_show_...` ("the server to answer again") | Linux, once | Xvfb resets itself when its last client goes away. The test kills the server, and the new one sometimes started during that reset: "Failed to open X11 display". | `start.sh` starts Xvfb with `-noreset`, and a failure shows the end of the server's log. 60 restarts passed with it; without it the third failed. |
| Startup tests | Linux | The window was looked for before it was on screen, or GTK's hidden one was found. | They wait for the visible window by its title. |
| Reverse native settings: "Build the Qt reader" | Windows | Visual Studio 2026, as for the Settings differential above. | The same `msvc_stdext.h`, and MSVC's `link.exe` named. |
| Settings differential and Reverse native settings | Windows, macOS | Qt's registry `childGroups()` lists subkeys the port left out; on macOS Qt also reads NSGlobalDomain and reads plist integers as `longlong`. | Ported in `caspar-settings`. |
| Settings differential, on a new random seed (12-22) | Windows, macOS | Qt drops a byte order mark at the start of a text it reads from the registry, a client difference nothing had hit before. On macOS the system itself loses a text that is only such a mark, but the test read its own values from its own process's cache. | Ported in `caspar-settings` (`registry.rs`). The test reads back in a second process, as the Qt side does. |
| `caspar-leaks`: `reconnecting_a_server_gives_everything_back` never ended | Windows | A client bug: `os_window::input_blocked` used the egui `Context` inside its own `data` closure. A repaint request from another thread in between locked both for good and froze the window. | The key is made before the closure, and debug builds of the patched egui panic at once on any such nesting (`third_party/README.md`). |
| `caspar-repository`: `a_refused_attempt_waits_the_reconnect_interval` | Windows | Windows takes about two seconds to report a refused port, longer than the test's interval. | The test measures a refused attempt first and counts from there. |
| `caspar-ui`: `a_repository_rundown_that_is_not_rundown_data_says_so` | Linux, seldom | A client bug: when the download landed while the dialog was being accepted or a command was run, the warning was thrown away. | `RepositoryHost` keeps it for the next frame. |

Four other workflows were red on main as well:

| Workflow | Cause | Fix |
| --- | --- | --- |
| linux-desktop: Pinyin input | GitHub's runners set `XDG_CONFIG_HOME`, so fcitx5 never read the check's profile and typed plain letters. Red since the check was added; reproduced here by setting it. | The check sets it too. |
| linux-desktop: Pinyin input, sometimes | The word was read 0.7 s after typing, while fcitx5 was still loading its dictionary (`ni ha`). | The check waits for the word, for 15 s at most. |
| Fuzz: `preset_import` (`rundown_reader` had the same check) | A value that starts with two byte order marks loses one each time it is read, in Qt and so in the original too; the check called that a change. | The check expects one mark fewer for each value and nothing else changed. |
| Coverage: Reports | Two profiles cut short by tests that kill the client: `llvm-profdata` refused them all. | `--failure-mode all`. |
| native-dialogs | The test counted its phases from the first pass, but the client opens no separate window before the main window's third frame, which a runner may take a second to reach. Seen on Windows and macOS. | It counts from the frame in which windows can open, and no phase ends before its check was made. |
| Binary size: macos | GitHub no longer has `macos-14` arm64 runners; the job was cancelled unstarted. | `macos-15`. |
| Reverse native settings | See the table above. | |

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

# Manual test plan: Windows

A checklist to run by hand before a release goes to venues on Windows. It keeps only what needs a
person: a real install, real servers and hardware, and what a person sees and hears. Everything a
test already checks is listed under *Automated, so not here* and is not repeated. Refreshed for the
first Rust release (build 322, work item 251).

Plan about an hour. Tick each box, and for anything that fails write down what you did, the time, and
attach the day's log from `%USERPROFILE%\.CasparCG\Client\Logs\` (Help > Bug Report > Collect a Bug Report does this for you).
Read [docs/user/migrating.md](../user/migrating.md) first: a step that behaves as it says there under
*What looks or behaves differently* is not a failure, and a gap still listed under *Known gaps* is a
release blocker only for a venue that needs it.

The same plan exists for every platform: [Windows](windows.md), [macOS](macos.md), [Linux](linux.md).

## Automated, so not here

Each of these is checked by a test or a scripted run. Do not repeat them by hand; check instead that
their latest result is green for the commit being released (see *Sign-off*).

| What | Where |
|---|---|
| A show day against a fake server: open last night's rundown, connect, Auto Play, a group, F1/F2/F3/F5/F6/F10, Inspector edit, GPI and OSC triggers, Library refresh, save, quit; the same AMCP as the C++ client, the same saved bytes, and the C++ client opening what Rust wrote (Put Back) | [docs/acceptance.md](../acceptance.md) (`tools/acceptance/run.py`) |
| A 60-step show from the window against the C++ app's AMCP; every item type x every action (keys, GPI inputs, OSC `/control/`) with timing rows | `oracle/smoke`; `oracle/playout_window` once PR #237 is merged |
| The same against a real CasparCG Server 2.4.3 | real-server CI job, once PR #164 is merged |
| Every menu command and hotkey has a handler; default and rebound keys read like Qt's | menu/hotkey sweep, `crates/caspar-ui/tests/shortcuts_oracle.rs` |
| Every Settings field saved and read back like the C++ dialog | `crates/caspar-ui/tests/settings_window.rs` and the settings audit |
| Rundown to servers end to end, channel locks on two servers | `crates/caspar-e2e` |
| Servers that vanish, stall or stop resolving; reconnects | `tests/resilience` |
| A damaged database or rundown, a full disk, missing NDI or FFmpeg; auto-save and crash recovery copies | failure-mode tests, `caspar-rundown-io` tests |
| GPI box protocol, OSC codec, rundown XML, database calls, settings, HTTP: random input against the C++ code | the differential jobs (`docs/differences-index.md`) |
| Panels and dialogs look like the C++ client's | `tests/visual` (visual parity pictures) |
| Memory and handles over 1,000 cycles, an hour-long soak, start-up and performance budgets | `tests/leaks`, `soak.yml`, `perf.yml` |
| The packaged build starts and quits on every OS | packaged-build smoke jobs |
| Every link in the manual and What's New lands | `crates/caspar-docs/tests/links.rs` |

## What you need

- A Windows 10 or 11 show machine (or a copy of one) with the last C++ build installed from its zip and run at least once.
- A copy of a real show's database (`%USERPROFILE%\.CasparCG\Client\Database.s3db`) and last night's rundown. Keep a second copy of the
  database.
- One or two CasparCG servers with media, a template and an HTML template, and a screen or
  multiviewer to watch the output, with sound.
- A GPI box on serial (`COM3`, or whatever Device Manager shows for the box) and a second machine or phone that sends OSC
  (TouchOSC, `oscsend`).
- An NDI source on the network. The NDI DLL (`Processing.NDI.Lib.x64.dll`) comes in the zip.
- The release package and its `SHA256SUMS.txt`. **Look for:** the checksum matches.

## 1. Install over the C++ client

Automated, so not here: a build-321 updater on every platform finds this release, picks its package
and checks it against `SHA256SUMS.txt`; on Windows it installs it over a C++ installation, restarts
and puts the C++ build back (release workflow, `updater` job). Windows 10, 11 and 11 on ARM, with and
without WebView2, are run by the Windows matrix.

1. Start the C++ client on the show machine. Help > Check for Updates. **Look for:** the Rust build is
   offered (322 or later), and its notes start with *What's new* and read well.
2. Download, then Install and Restart. **Look for:** the Rust build starts on its own within a few
   seconds, the title bar shows the new build, and Help > About names egui. No console window.
3. Unzip it on a clean user account and double-click it. **Look for:** no question about a Visual C++
   redistributable or a missing DLL, and no SmartScreen block when the release is signed.
4. Hold Shift while starting. **Look for:** the safe start question. Answer No and it starts normally.

## 2. The last show, on real servers

- [ ] Start the client. **Look for:** no first-run wizard and no database question: servers, hotkeys,
      panel layout, theme and Library are what the C++ client had.
- [ ] File > Open Recent > last night's rundown. **Look for:** it looks as it did in the C++ client:
      colours, channel badges, notes, collapsed groups, disabled rows greyed, trigger banks.
- [ ] Help > What's New. **Look for:** it opens at the top; clicking *The Rust Client* in the contents
      jumps to that section; a web link opens the browser.
- [ ] Library: thumbnails shown for real media; search and sort work.
- [ ] Unplug one server's network cable for 10 s and plug it back. **Look for:** it goes red, then
      green again by itself, and plays.

## 3. On air, watched and heard

The commands are checked byte for byte (see above). Here, watch the output and listen.

- [ ] A Movie with a countdown: the countdown runs down and turns red near the end; F4 holds and
      continues the frame; Auto Play takes the next item cleanly at the end of the clip.
- [ ] A 59.94 or 29.97 channel, if a venue has one: an Auto Play chain after a clip hands over at the
      end of the clip, not late. (Rust hands over earlier than the C++ client did; see CHANGES.)
- [ ] A Template and an HTML template: F2 plays, F6 updates the text on screen, F7 invokes, F5 steps.
- [ ] Audio row and a Movie with sound: you hear them from the server.
- [ ] Mixer rows with a duration (Fill, Opacity, Volume, Chroma): the picture moves smoothly with its
      tween.
- [ ] Shell Command (a harmless command such as a notification), HTTP GET/POST to a test endpoint, OSC
      Output to the second machine, GPI Output to the box. **Look for:** each arrives, and the window
      never freezes while a Shell Command runs.
- [ ] Simple Mode and the Shotbox: buttons play their rows on the output.
- [ ] Double Esc (Panic). **Look for:** everything stops on every server.

## 4. Hands on the keys

- [ ] A hotkey rebound in Settings works at once and after a restart.
- [ ] Hotkeys do nothing while typing in a text field (Inspector name, Library search) or while a
      dialog is open.
- [ ] Undo/redo (Ctrl+Z, Ctrl+Shift+Z) on a real edit, and copy/paste of rows between two rundown tabs and the
      split view.
- [ ] Drag media from the Library onto the rundown, and rows within it. **Look for:** they land where
      the drop line showed.

## 5. GPI and OSC hardware

- [ ] Settings > GPI: the port and baud rate the C++ client had. **Look for:** the box connects, and
      reconnects after you unplug and replug its lead.
- [ ] Press each GPI input bound to an action. **Look for:** the action happens once per press.
- [ ] From the second machine, `/control/play` and a row's own `/control/<id>/play`. **Look for:** the
      row plays. Change the OSC port in Settings. **Look for:** the new port works without a restart.
      If a venue uses OSC over WebSocket (port 4250), try it there.

## 6. NDI

- [ ] Open the NDI panel. **Look for:** sources found within a few seconds.
- [ ] 2x2 tiles with sources. **Look for:** smooth video, labels, meters, and sound when a tile's
      audio is on.
- [ ] Restart the client. **Look for:** tiles reconnect to their sources.

## 7. Live, Preview and audio

- [ ] Live panel on a server's stream. **Look for:** picture within a second or two, no growing delay
      over 5 minutes, sound when unmuted, and mute kept after a reconnect.
- [ ] Preview a Movie row and a Still row. **Look for:** the right frame.
- [ ] Preview an HTML template. **Look for:** it renders in Edge WebView2; note anything that looks
      different from the output.
- [ ] Audio meters and loudness move with the programme.

## 8. Update, screen reader and services

- [ ] With a newer test release published (or the update source pointed at one), Help > Check for
      Updates in the Rust build. **Look for:** it is offered with its *What's new*, and installing it
      ends on the newer build.
- [ ] Server Status > Download Server Build... fetches and unpacks a server build to a folder.
- [ ] Screen reader: the platform's own reader reads the rundown rows (label, type, server, channel,
      layer, on air) and the Settings fields with their labels; Ctrl+F6 moves between panels.
- [ ] If the venue uses them: Template Push to the server, the relay check-in, and the Sheets panel
      against the venue's real sheet.

## 9. Put Back

The script side of Put Back is automated (release workflow, `updater` job). What is left is the show
machine itself.

1. Help > Check for Updates > **Put Back Previous Build**. **Look for:** the C++ build starts on its
   own and its title bar shows the old build.
2. In the C++ client, open the rundown you saved in the Rust client. **Look for:** it looks as it did
   (colours, notes, groups) and plays on the output.
3. Check for Updates again from the C++ client and install the Rust build, so the machine ends on the
   build you are releasing.

## Windows only

- [ ] Keep Awake on (Settings > General) for longer than the power plan's sleep time. **Look for:**
      the screen and machine stay awake. Turn it off and they sleep.
- [ ] Windows scaling at 150% and 200%, and two monitors with different scaling. **Look for:** text
      sharp, nothing cut off in the rundown, Inspector and Settings; dragging the window between the
      monitors redraws it at the right size.
- [ ] Narrator reads the rundown rows and the Settings fields (see *Screen reader* above).
- [ ] Over Remote Desktop, and on a VM or PC with only the Microsoft Basic Display Adapter: start the
      client. **Look for:** the window opens and works as on the console; today's log says
      `OpenGL cannot draw the window ... falling back to wgpu` and which adapter drew it (see
      docs/software-rendering.md).
- [ ] Help > Bug Report > Collect a Bug Report. **Look for:** a zip with `about.txt` (Windows version
      line correct) and the day's log.

## Sign-off

- [ ] Every box above ticked, or each failure written down with its log.
- [ ] The acceptance run, the release dry run and the jobs in *Automated, so not here* are green for
      this commit.
- Tester, date, build, machine:

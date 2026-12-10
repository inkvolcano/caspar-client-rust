# Manual test plan: macOS

A checklist to run by hand before a release goes to venues on macOS. It keeps only what needs a
person: a real install, real servers and hardware, and what a person sees and hears. Everything a
test already checks is listed under *Automated, so not here* and is not repeated. Refreshed for the
first Rust release (build 322, work item 251).

Plan about an hour. Tick each box, and for anything that fails write down what you did, the time, and
attach the day's log from `~/.CasparCG/Client/Logs/`.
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

- A Mac (Apple silicon, and once per release an Intel Mac) with the last C++ dmg installed in Applications and run at least once.
- A copy of a real show's database (`~/.CasparCG/Client/Database.s3db`) and last night's rundown. Keep a second copy of the
  database.
- One or two CasparCG servers with media, a template and an HTML template, and a screen or
  multiviewer to watch the output, with sound.
- A GPI box on serial (the `/dev/cu.usbserial-…` device of the box) and a second machine or phone that sends OSC
  (TouchOSC, `oscsend`).
- An NDI source on the network. NDI needs the NDI Runtime for macOS installed (the C++ client had no NDI on macOS, so this is new).
- The release package and its `SHA256SUMS.txt`. **Look for:** the checksum matches.

## 1. Install over the C++ client

That the dmg holds the app and Template Push, and that the packaged build starts, is automated
(release workflow, packaged-build smoke job). Signing is not: it needs a person on a real Mac.

1. Quit the C++ client. Open the dmg for this Mac's architecture (`-macos-arm64` or `-macos-x86_64`)
   and drag *CasparCG Client* onto Applications, replacing the old one.
2. Start it from Applications. **Look for:** no "damaged" or "unidentified developer" block when the
   release is signed and notarised (right-click > Open is needed only for an unsigned test build).
   Help > About shows the new build and names egui.
3. Finder > Get Info on the app. **Look for:** the version reads as the release version, not 1.0.
4. On an Intel Mac, repeat steps 1 and 2 with the x86_64 dmg and play one clip. **Look for:** it
   plays; this build is cross-compiled, so this is its only check on real hardware.
5. On the oldest macOS you support (11 or later), start it once. **Look for:** it opens.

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
- [ ] Undo/redo (Cmd+Z, Cmd+Shift+Z) on a real edit, and copy/paste of rows between two rundown tabs and the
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
- [ ] Preview an HTML template. **Look for:** it renders in WebKit; note anything that looks
      different from the output.
- [ ] Audio meters and loudness move with the programme.

## 8. Update, screen reader and services

- [ ] With a newer test release published (or the update source pointed at one), Help > Check for
      Updates in the Rust build. **Look for:** it is offered with its *What's new*, and installing it
      ends on the newer build.
- [ ] Server Status > Download Server Build... fetches and unpacks a server build to a folder.
- [ ] Screen reader: the platform's own reader reads the rundown rows (label, type, server, channel,
      layer, on air) and the Settings fields with their labels; Cmd+F6 moves between panels.
- [ ] If the venue uses them: Template Push to the server, the relay check-in, and the Sheets panel
      against the venue's real sheet.

## 9. Put Back

There is no Put Back button on macOS. That the C++ client opens the database and rundowns the Rust
client wrote is automated (acceptance run, Put Back columns).

1. Quit the Rust client. Open the C++ dmg and drag its app back into Applications.
2. Start it and open the rundown you saved in the Rust client. **Look for:** it looks as it did
   (colours, notes, groups) and plays on the output.
3. Put the Rust build back the same way so the Mac ends on the build you are releasing.

## macOS only

- [ ] App Nap: start a 2-minute clip with a duration timer and hide the client behind a full-screen
      app for the whole clip. **Look for:** the timer and the next autoplay item fire on time.
- [ ] The first time OSC or the web server listens, macOS may ask to allow incoming connections.
      **Look for:** after Allow, OSC from the second machine works.
- [ ] Retina and a non-Retina external monitor. **Look for:** text sharp on both; dragging the window
      between them redraws it at the right size.
- [ ] Cmd+S, Cmd+Z, Cmd+C/V in the rundown. **Look for:** they do what Ctrl did in the C++ client.
- [ ] VoiceOver reads the rundown rows and the Settings fields (see *Screen reader* above).

## Sign-off

- [ ] Every box above ticked, or each failure written down with its log.
- [ ] The acceptance run, the release dry run and the jobs in *Automated, so not here* are green for
      this commit.
- Tester, date, build, machine:

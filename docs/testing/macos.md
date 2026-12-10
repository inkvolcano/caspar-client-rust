# Manual test plan: macOS

A checklist to run by hand before a release goes to venues on macOS. It covers only what the
automated tests cannot see: a real install, real servers, real hardware, and what a person sees and
hears. Everything that can be compared byte for byte (AMCP sent, files written, update scripts) is
already checked in CI and by the acceptance run ([docs/acceptance.md](../acceptance.md), when it lands),
so do not repeat it here.

Plan about an hour. Tick each box, and for anything that fails write down what you did, the time, and
attach the day's log from `~/.CasparCG/Client/Logs/` (Help > Bug Report > Collect a Bug Report does this for you).
Check [docs/user/migrating.md](../user/migrating.md) first: a step that behaves as it says there under
*What looks or behaves differently* or *Known gaps* is not a failure, but a gap that is still listed
there is a release blocker for any venue that needs it.

The same plan exists for the other platforms: [Windows](windows.md), [macOS](macos.md),
[Linux](linux.md).

## What you need

- a Mac (Apple silicon, and once per release an Intel Mac) with the last C++ dmg installed in Applications and run at least once.
- A copy of a real show's database (`~/.CasparCG/Client/Database.s3db`) and last night's rundown, with at least one row of
  each kind used below. Keep a second copy of the database; you will compare against it.
- One or two CasparCG servers on the network, with media, a template and an HTML template, and a
  screen or multiviewer to watch the output.
- A GPI box on serial (the `/dev/cu.usbserial-…` (or `/dev/tty.usbserial-…`) device of the box) for the GPI steps, and a second machine or phone that can send
  OSC (TouchOSC, `oscsend`) for the OSC steps.
- An NDI source on the network for the NDI steps. NDI needs the NDI Runtime for macOS installed (the C++ client had no NDI on macOS, so this is new).
- The release package and its `SHA256SUMS.txt`. **Look for:** the package's checksum matches.

## 1. Install over the C++ client

1. Quit the C++ client. Open the dmg for this Mac's architecture (`-macos-arm64` or `-macos-x86_64`)
   and drag *CasparCG Client* onto Applications, replacing the old one. **Look for:** the dmg shows the
   app, the Applications link, and the licence and change log.
2. Start it from Applications. **Look for:** no "damaged" or "unidentified developer" block when the
   release is signed and notarised (right-click > Open is needed only for an unsigned test build).
   Help > About shows the new build and names egui.
3. Finder > Get Info on the app. **Look for:** the version reads as the release version, not 1.0.
4. On an Intel Mac, repeat steps 1 to 2 with the x86_64 dmg. **Look for:** it starts and plays a clip;
   it is cross-compiled, so this is the only check it gets on real hardware.
5. On the oldest macOS you support (11 or later), start it once. **Look for:** it opens.

## 2. Open the last show

- [ ] Start the client. **Look for:** no first-run wizard and no database upgrade question: servers,
      hotkeys, panel layout, theme and Library are what the C++ client had.
- [ ] Servers connect. **Look for:** each server goes green in the Library/Status within a few
      seconds; unplug one server's network for 10 s and plug it back. **Look for:** it goes red, then
      reconnects by itself.
- [ ] File > Open Recent > last night's rundown. **Look for:** every row is there in order, with the
      same colours, names, notes, groups (collapsed state too), disabled rows greyed, and trigger banks.
- [ ] Let it auto-save (or kill the client from the task manager mid-edit) and start again. **Look
      for:** the crash recovery offer, and the recovered rundown has the edit.
- [ ] Save the rundown under a new name and open it again. **Look for:** nothing changed. Keep this
      file for Put Back.
- [ ] Library: refresh. **Look for:** media, templates and data from every server, thumbnails shown,
      search and the sort control work.

## 3. Play each item type

Watch the server output, not only the client. For every row: select it, F3 (Load) if it loads, F2
(Play), then F1 (Stop) or F10 (Clear). **Look for:** the output does what the row says, the row's
on-air state and countdown show, and a row with a delay or duration fires on time.

- [ ] Movie: plays, loops when set, the countdown runs down and goes red near the end. Pause/Resume
      (F4) holds and continues the frame.
- [ ] Still, Image Scroller, Solid Colour.
- [ ] Template (Flash/HTML): F2 plays, F6 Update changes the text on screen, F7 Invoke runs the
      function, F5 Next steps it.
- [ ] HTML (web page) row.
- [ ] Audio row: you hear it from the server.
- [ ] Mixer rows on a playing layer: Fill, Crop, Anchor, Perspective, Rotation, Opacity, Brightness,
      Contrast, Saturation, Levels, Volume, Blend Mode, Keyer, Chroma, Grid, Commit, Reset. **Look
      for:** each one moves or changes the picture smoothly over its duration with its tween.
- [ ] Clear Output, Fade to Black, Route Channel, Route Video Layer.
- [ ] DeckLink Input and NDI Input (if the server has them). File Recorder: starts and stops a file
      on the server.
- [ ] Custom Command, Playout Command, Print, Shell Command (runs a harmless command such as a
      notification), Separator (does nothing).
- [ ] HTTP GET and HTTP POST to a test endpoint, OSC Output to the second machine, GPI Output to the
      box. **Look for:** the request, message or relay pulse arrives.
- [ ] Groups: play a group; with Autoplay on, its rows play one after another without help. Auto
      step: F2 on a row with auto step moves the selection to the next.
- [ ] Gateways: Autoplay, Focus and Command gateways do what they did in the C++ client.
      Stop Auto Loops stops looping rows.
- [ ] Linked clones: change a property on one and the clone follows.
- [ ] Shadow servers: a row sent to a server with shadows plays on all of them.
- [ ] Double Esc (panic). **Look for:** everything stops on every server, as in the C++ client.

## 4. Hotkeys

- [ ] F1 to F12 (Stop, Play, Load, Pause/Resume, Next, Update, Invoke, Preview, Clear, Clear Video
      Layer, Clear Channel) act on the selected row on the output. Ctrl+1 to Ctrl+9 assign trigger
      banks. **Look for:** the same as in the C++ client.
- [ ] A hotkey rebound in Settings (Press a key… then the key) works at once, and is kept after a
      restart.
- [ ] Hotkeys do nothing while typing in a text box (Inspector name, Library search) or while a
      modal dialog is open.
- [ ] Undo/redo (Ctrl+Z, Ctrl+Y or Ctrl+Shift+Z), copy/paste of rows between rundowns.

## 5. GPI

- [ ] Settings > GPI: the serial port and baud rate the C++ client had. **Look for:** the box
      connects (status shows it), and reconnects after you unplug and replug its USB lead.
- [ ] Press each GPI input bound to an action (Play, Stop, Next…). **Look for:** the action happens
      once per press, on the right edge (rising or falling as set).
- [ ] A GPI Output row. **Look for:** the box's relay clicks.

## 6. OSC

- [ ] From the second machine, send `/control/play`, `/control/stop`, `/control/next`,
      `/control/clear` with argument `1` to the client's control port (3250 unless changed).
      **Look for:** each acts on the selected row. Then `/control/<remote trigger id>/play` on a row
      that has a remote trigger id. **Look for:** that row plays.
- [ ] OSC monitor (port 6250): a playing movie's timecode and the audio meters move in the rundown.
- [ ] OSC over WebSocket (port 4250) if a venue uses it.
- [ ] Change a port in Settings. **Look for:** the old port stops answering and the new one works
      without a restart.

## 7. NDI

- [ ] Open the NDI panel. **Look for:** sources found on the network within a few seconds.
- [ ] Put a source on a tile, set 2×2 tiles. **Look for:** smooth video, the label, audio meters, and
      sound when the tile's audio is on.
- [ ] Restart the client. **Look for:** tiles reconnect to their sources (Reconnect NDI sources on
      startup).
- [ ] Without the NDI Runtime installed (or with it renamed). **Look for:** the panel says the runtime
      is missing; the rest of the client works.

## 8. Live, Preview and audio

- [ ] Live panel: connect to a server's stream. **Look for:** picture within a second or two, no
      growing delay over 5 minutes, and sound when unmuted. Mute stays muted after a reconnect.
- [ ] Preview panel: select a Movie row and a Still row. **Look for:** the right frame and thumbnail.
- [ ] Preview an HTML template. **Look for:** it renders in WebKit; note anything that looks
      different from the output.
- [ ] Audio meters and loudness move with the programme.

## 9. Update from the Rust build

- [ ] With a newer test release published (or the update source pointed at one), Help > Check for
      Updates in the Rust build. **Look for:** it is offered, the download checks against
      `SHA256SUMS.txt`, and installing it ends on the newer build.
- [ ] Server Status > Download Server Build... fetches and unpacks a server build to the chosen folder.

## 10. Put Back

There is no Put Back button on macOS.

1. Quit the Rust client. Open the C++ dmg and drag its app back into Applications.
2. Start it and open the rundown you saved in the Rust client. **Look for:** it opens, every row is
   there with its colours, notes and groups, and plays as before.
3. Put the Rust build back the same way so the Mac ends on the build you are releasing.

## macOS only

- [ ] App Nap: start a 2-minute clip with a duration timer, hide the client behind a full-screen app
      for the whole clip. **Look for:** the clip's timer and the next autoplay item fire on time, not
      late. App Nap is turned off when the client runs.
- [ ] The first time OSC or the web server listens, macOS may ask to allow incoming connections.
      **Look for:** after Allow, OSC control from another machine works (see OSC above).
- [ ] Performance figures (Settings > Status, or the Status panel). **Look for:** CPU and memory shown
      as a share of the whole machine (new on macOS).
- [ ] Retina and a non-Retina external monitor. **Look for:** text sharp on both; dragging the window
      between them redraws it at the right size.
- [ ] Cmd-based shortcuts (Cmd+S, Cmd+Z, Cmd+C/V in the rundown). **Look for:** they do what Ctrl did
      in the C++ client on macOS.
- [ ] Help > Bug Report > Collect a Bug Report. **Look for:** `about.txt` names the macOS version.

## Sign-off

- [ ] Every box above ticked, or each failure written down with its log.
- [ ] The database copy from *What you need* compared with the one now in use: the C++ client opened
      it again without asking to convert anything.
- Tester, date, build, machine:

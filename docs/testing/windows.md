# Manual test plan: Windows

A checklist to run by hand before a release goes to venues on Windows. It covers only what the
automated tests cannot see: a real install, real servers, real hardware, and what a person sees and
hears. Everything that can be compared byte for byte (AMCP sent, files written, update scripts) is
already checked in CI and by the acceptance run ([docs/acceptance.md](../acceptance.md), when it lands),
so do not repeat it here.

Plan about an hour. Tick each box, and for anything that fails write down what you did, the time, and
attach the day's log from `%USERPROFILE%\.CasparCG\Client\Logs\` (Help > Bug Report > Collect a Bug Report does this for you).
Check [docs/user/migrating.md](../user/migrating.md) first: a step that behaves as it says there under
*What looks or behaves differently* or *Known gaps* is not a failure, but a gap that is still listed
there is a release blocker for any venue that needs it.

The same plan exists for the other platforms: [Windows](windows.md), [macOS](macos.md),
[Linux](linux.md).

## What you need

- a Windows 10 or 11 show machine (or a copy of one) with the last C++ build installed from its zip and run at least once.
- A copy of a real show's database (`%USERPROFILE%\.CasparCG\Client\Database.s3db`) and last night's rundown, with at least one row of
  each kind used below. Keep a second copy of the database; you will compare against it.
- One or two CasparCG servers on the network, with media, a template and an HTML template, and a
  screen or multiviewer to watch the output.
- A GPI box on serial (`COM3`, or whatever Device Manager shows for the box) for the GPI steps, and a second machine or phone that can send
  OSC (TouchOSC, `oscsend`) for the OSC steps.
- An NDI source on the network for the NDI steps. The NDI DLL (`Processing.NDI.Lib.x64.dll`) comes in the zip.
- The release package and its `SHA256SUMS.txt`. **Look for:** the package's checksum matches.

## 1. Install over the C++ client

1. Start the C++ client. Help > Check for Updates. **Look for:** the Rust build is offered, with a
   higher build number than the C++ one (322 or later), and its release notes are readable.
2. Download, then Install and Restart. **Look for:** the client closes, the Rust build starts on its
   own within a few seconds, the title bar shows the new build, and Help > About names egui.
3. Open the install folder. **Look for:** `casparcg-client.exe` replaced in the same folder; the old
   Qt DLLs are still there (expected, unused). No console window opened with the client.
4. Start it once from the zip by hand on a clean user too (unzip anywhere, double-click). **Look for:**
   it starts without asking for a Visual C++ redistributable or any DLL.
5. Hold Shift while starting. **Look for:** the safe start question. Answer No and it starts normally.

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
- [ ] Preview an HTML template. **Look for:** it renders in Edge WebView2; note anything that looks
      different from the output.
- [ ] On a machine without the WebView2 Runtime (Windows 10 LTSC, or set
      `WEBVIEW2_BROWSER_EXECUTABLE_FOLDER` to an empty folder before starting), preview an HTML
      template. **Look for:** the panel says the Microsoft Edge WebView2 Runtime is missing; Movie and
      Still previews, Live and playout all work. See `docs/windows-matrix.md`.
- [ ] Audio meters and loudness move with the programme.

## 9. Update from the Rust build

- [ ] With a newer test release published (or the update source pointed at one), Help > Check for
      Updates in the Rust build. **Look for:** it is offered, the download checks against
      `SHA256SUMS.txt`, and installing it ends on the newer build.
- [ ] Server Status > Download Server Build... fetches and unpacks a server build to the chosen folder.

## 10. Put Back

1. Help > Check for Updates > **Put Back Previous Build**. **Look for:** the client closes, the C++
   build starts on its own, and its title bar shows the old build.
2. In the C++ client, open the rundown you saved in the Rust client. **Look for:** it opens, every row
   is there with its colours, notes and groups, and plays as before.
3. Check for Updates again from the C++ client. **Look for:** the Rust build is offered again; install
   it so the machine ends on the build you are releasing.
4. Roll back by picking an older C++ build in the list instead (Download to Roll Back, then Roll back and restart).
   **Look for:** a copy of the database is kept beside the replaced build, and the older build starts.

## Windows only

- [ ] Alt+Backspace in a text field (Inspector name, for example) undoes in the rundown, not in the
      field. **Look for:** this is expected (see migrating.md); note it only if something else happens.
- [ ] Sleep: leave the client open with Keep Awake on (Settings > General) for longer than the power
      plan's sleep time. **Look for:** the screen and machine stay awake. Turn it off and they sleep.
- [ ] Windows scaling at 150% and 200% (Settings > Display). **Look for:** text sharp, nothing cut off
      in the rundown, Inspector and Settings dialog; moving the window between monitors with
      different scaling redraws it at the right size.
- [ ] Over Remote Desktop, and on a VM or PC with only the Microsoft Basic Display Adapter: start the
      client. **Look for:** the window opens and works as on the console; today's log says
      `OpenGL cannot draw the window ... falling back to wgpu` and which adapter drew it (see
      docs/software-rendering.md).
- [ ] Help > Bug Report > Collect a Bug Report. **Look for:** a zip with `about.txt` (Windows version
      line correct) and the day's log.

## Sign-off

- [ ] Every box above ticked, or each failure written down with its log.
- [ ] The database copy from *What you need* compared with the one now in use: the C++ client opened
      it again without asking to convert anything.
- Tester, date, build, machine:

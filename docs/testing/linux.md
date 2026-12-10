# Manual test plan: Linux

A checklist to run by hand before a release goes to venues on Linux. It covers only what the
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

- an Ubuntu 22.04 machine and, once per release, the newest Ubuntu LTS (the deb is built on 22.04 and must run on later releases); for the AppImage, any other distribution you use.
- A copy of a real show's database (`~/.CasparCG/Client/Database.s3db`) and last night's rundown, with at least one row of
  each kind used below. Keep a second copy of the database; you will compare against it.
- One or two CasparCG servers on the network, with media, a template and an HTML template, and a
  screen or multiviewer to watch the output.
- A GPI box on serial (`/dev/ttyUSB0` (or `/dev/ttyACM0`); the user must be in the `dialout` group) for the GPI steps, and a second machine or phone that can send
  OSC (TouchOSC, `oscsend`) for the OSC steps.
- An NDI source on the network for the NDI steps. NDI needs the NDI Runtime for Linux (`libndi`) installed (the C++ client had no NDI on Linux, so this is new).
- The release package and its `SHA256SUMS.txt`. **Look for:** the package's checksum matches.

## 1. Install over the C++ client

There was no C++ Linux package, so "over the C++ client" means a machine that ran a C++ client you built
yourself, with its database in your home folder.

1. `sudo apt install ./casparcg-client-<tag>-linux-amd64.deb`. **Look for:** apt pulls in its
   dependencies and finishes without errors.
2. Start *CasparCG Client* from the desktop menu. **Look for:** the entry has the CasparCG icon, the
   window opens (no missing X11/xkbcommon/OpenGL library), Help > About shows the new build.
3. Start it from a terminal as `casparcg-client`. **Look for:** the same, and nothing alarming
   printed.
4. On the other machine, make the AppImage executable and run it. **Look for:** it opens and uses the
   same `~/.CasparCG/Client/` folder.
5. Try both an X11 and a Wayland session if the venue uses either. **Look for:** the window opens,
   keys and drag and drop work in both.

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
- [ ] Preview an HTML template. **Look for:** it renders in WebKitGTK; note anything that looks
      different from the output.
- [ ] Audio meters and loudness move with the programme.

## 9. Update from the Rust build

- [ ] With a newer test release published (or the update source pointed at one), Help > Check for
      Updates in the Rust build. **Look for:** it is offered, the download checks against
      `SHA256SUMS.txt`, and installing it ends on the newer build.
- [ ] Server Status > Download Server Build... fetches and unpacks a server build to the chosen folder.

## 10. Put Back

There is no Put Back button on Linux and no C++ package to go back to.

1. `sudo apt remove casparcg-client`. **Look for:** it removes the binary, desktop entry and icon, and
   leaves `~/.CasparCG/` alone.
2. Run the C++ client you built before, and open the rundown you saved in the Rust client. **Look
   for:** it opens with every row, colour, note and group, and plays as before.
3. Install the deb again so the machine ends on the build you are releasing.

## Linux only

- [ ] Sleep and screen blanking: leave the client open with Keep Awake on for longer than the desktop's
      blank time. **Look for:** the screen stays on. Turn it off and it blanks.
- [ ] Performance figures in the Status panel. **Look for:** CPU and memory shown as a share of the
      whole machine (new on Linux).
- [ ] Fractional scaling (125%, 150%) if the desktop offers it. **Look for:** text sharp, nothing cut
      off in the rundown, Inspector and Settings dialog.
- [ ] Settings stored by Template Push. **Look for:** an INI under `~/.config/CasparCG/` after changing
      a Template Push setting.
- [ ] Help > Bug Report > Collect a Bug Report. **Look for:** `about.txt` names the distribution
      (from `/etc/os-release`).

## Sign-off

- [ ] Every box above ticked, or each failure written down with its log.
- [ ] The database copy from *What you need* compared with the one now in use: the C++ client opened
      it again without asking to convert anything.
- Tester, date, build, machine:

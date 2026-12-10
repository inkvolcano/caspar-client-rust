# Moving from the C++ client to the Rust client

This is for operators and the people who look after show machines. It says
what to expect when a machine moves from the Qt/C++ CasparCG Client to the Rust
one, what looks or behaves differently, how to go back, and what is not in the
Rust client yet.

The short version: it is the same client. It uses the same database and the
same rundown files, sends servers the same commands character for character,
and keeps the same keys. Install it over the C++ client, open last night's
rundown and carry on. If something is wrong, put the C++ build back the same
way; nothing needs converting in either direction.

The faults the rewrite fixed are listed in [CHANGES.md](CHANGES.md) under
*The Rust Client*. They are not repeated here.

## Installing

- **Windows:** Help > Check for Updates offers the Rust build like any other
  build, and Install and Restart puts it in place. The zip has the same layout
  as before (`casparcg-client-<tag>\casparcg-client.exe`). It needs no Qt DLLs
  and no Visual C++ redistributable; the old Qt DLLs left in the folder are not
  used and do no harm. Clients older than build 210 still need
  `install-update.cmd`, as before.
- **macOS:** open the dmg and drag *CasparCG Client* to Applications, as before.
- **Linux:** there are now Linux packages: a `.deb`, and an AppImage for other
  distributions. Both use the same folders in your home directory as Windows
  and macOS.

Build numbers carry on from the C++ client's, so the updater orders C++ and
Rust builds correctly in both directions.

## What carries over unchanged

Nothing is converted or copied. Both clients read and write the same files in
the same places.

| What | Where | Notes |
|---|---|---|
| Servers, settings, hotkeys, panel layout, layout presets, Library, Open Recent | `~/.CasparCG/Client/Database.s3db` | Same schema and version. `--dbmemory` and `--sqlitepath` work as before. |
| Rundown files | wherever you keep them | Same XML. A rundown saved by either client opens in the other. |
| Rundown versions | `<rundown> versions/` beside the file | Same names and the same number kept. |
| Auto-save and crash recovery | `~/.CasparCG/Client/AutoSave/` | Either client offers to recover the other's copies. |
| Logs | `~/.CasparCG/Client/Logs/Client_<date>.log` | Same line format, same retention (`LogDays`). |
| As-run logs | `~/.CasparCG/Client/AsRun/`, or the folder set in Settings | Same CSV format. |
| Template Push settings | registry (Windows), plist (macOS), INI (Linux) | Same keys as `QSettings("CasparCG", "TemplatePush")`. |
| Repository, OSC, GPI, Sheets, relay, web server | settings in the database | Same ports and addresses; remote controllers need no change. |

Every hotkey, including the F-key play keys and the double-Esc panic, is read
from the same rows and does the same thing. A hotkey that was bound twice
still does nothing, as it did.

## What looks or behaves differently

These are on purpose. Each is written up in the `DIFFERENCES.md` of the part of
the client it belongs to, for anyone who needs the detail.

### The look

- **Flat, Curve and Light themes** use the same colours, but buttons and tabs
  in Curve and Light are filled with one colour where Qt drew a gradient.
- An unknown or empty `Theme` setting gives Flat. Qt showed an unstyled
  window.
- The operating system's light/dark mode does not change the look; the theme
  you chose does, as before.
- **Item icons and menu symbols are drawn** (▶ ⏸ ■ ≡ 🔒 ⏱ and so on) rather than
  the old pictures. They mean the same things.
- In the rundown, **Go to top / Go to bottom** sit at the right of the tab bar
  instead of at the ends of the scroll bar, and are always shown. A tab's close
  button is a small × after its title.
- **Ctrl + and Ctrl − do not zoom** the window; there was no zoom before either.
- About and the bug report's `about.txt` name egui where they named Qt.
- Status bar messages are plain text. A message holding `<b>` or `&amp;` is
  shown as written.
- Release notes in Check for Updates are plain text rather than formatted
  Markdown. What's New shows headings, paragraphs and lists only.

### Keyboard

- **The keypad's Enter is the same key as Return.** The new toolkit cannot tell
  them apart. You cannot accept the Key / Value dialog with the keypad's Enter
  (use OK or Return), and a hotkey set to keypad Enter by the C++ client is
  still shown in Settings but cannot fire or be typed again. Rebind it to
  another key.
- Hotkeys are set by pressing a button ("Press a key...") and then the key,
  instead of typing into a box. Esc keeps the old key, Backspace clears it.
- On Windows, Alt+Backspace (undo) in a text field goes to the client's
  shortcuts instead of the field.
- **Ctrl+F6 / Ctrl+Shift+F6** move the keyboard from panel to panel (new). If
  you bound a hotkey to Ctrl+F6, the hotkey wins and the panel key does
  nothing.
- **Safe start:** holding Shift at start asks for a safe start on Windows,
  macOS and Linux on X11, as before. Under Wayland the key cannot be read (Qt
  could not read it there either); the "did not finish starting" question
  still offers one.
- **Command line:** the client's own options (`-f`, `-m`, `-r`, `-t`, their
  long forms, `--help`, `--version`) work as before, with the same help text
  and exit codes. Qt's own options (`-style`, `-platform`, `-reverse`,
  `-stylesheet`, ...) are still accepted, so start scripts keep working, but
  do nothing.

### Panels and dialogs

- **Library:** the sort control is visible. It was hidden by a bug, although
  the stored sort was applied.
- **Inspector:** Simple Inspector values are edited in the Value column; double
  click the key to change it. The invoke Function column is a text box with a
  dropdown of the functions found. Colour names Qt knew but the client does
  not (rare SVG names) show as "no colour"; `#rrggbb` and `#aarrggbb` always
  work.
- **Settings:** colour pickers are the new toolkit's own, and the stored value
  is the same `#aarrggbb`. File and folder pickers are the operating system's.
- **Help windows** (Check for Updates, Download Server, bug report, What's New)
  are not modal: the panels behind them stay clickable, while the main
  window's hotkeys stand aside as before.
- **Duration countdown** with drop-frame notation off counts down. In the C++
  client it showed `:00` for every duration.
- **Performance figures** (CPU, memory) are shown on macOS and Linux too, as a
  share of the whole machine.
- **Unknown clock time zones** show UTC instead of nothing.
- **Open Rundown from URL:** Page Up and Page Down move 20 rows.
- **NDI** works on macOS and Linux when the NDI Runtime is installed.

### Rundown editing

- **Moving or grouping a row keeps everything on it.** Group, Ungroup, Move Up,
  Move Down, Move Into and Move Out used to drop a row's disabled flag, clone
  link, note, story id and trigger bank.
- **Move Up/Down on a group inside a group** moves it within its outer group.
- **Absorb and Extract Transforms can be undone** with Ctrl+Z. Extract no longer
  throws away a clip, crop, anchor, perspective, levels, blend mode, keyer or
  entrance it cannot make rows of, and an extracted Fill keeps its mipmap.
- **Trigger banks inside groups** keep answering after Undo or Redo, and a
  pasted bank number is checked at every depth.
- **A row of an unknown type** (for example from a newer client) is left out
  when a rundown is opened or pasted. The C++ client closed.

### Saving and recovery

- **A save that fails says so** on the status bar and in a warning, and the tab
  keeps its old file and stays marked unsaved. The C++ client said nothing and
  renamed the tab after the file it had not written.
- **Two unsaved rundowns with the same name** each get their own recovery copy
  (`Show.xml`, `Show 2.xml`). Before, they overwrote each other.
- A recovery copy that cannot be opened is kept and offered again at the next
  start, instead of being deleted.

### Playout and timing

What goes to the servers is the same, including the odd parts a show may rely
on (a still never sends `AUTO`, frame delays use the rate truncated to a whole
number, every command goes to every shadow).

- **Auto-Loop ticks exactly once a second.** The C++ client's one-second timer
  could fire up to 50 ms early, so loops now start a little more evenly.
- **Rundown timers do not wait for the window.** Delays and durations run on
  their own, so a slow repaint or an open dialog no longer holds up a scheduled
  play. The order of commands is unchanged.
- A negative OSC refresh rate still delivers timecode and audio levels; it used
  to silence them until a restart.

### Live, Preview and audio

- **Video is decoded by FFmpeg** instead of VLC (Live) and Qt Multimedia
  (Preview). `NetworkCache` now sets FFmpeg's wait for late packets, so the same
  number may give a slightly different latency; check it on the first day.
  `LogLevel` 0, 1, 2 map to FFmpeg's fatal, error and info.
- A stream port that is already in use is reported in the Live panel. VLC left
  it black.
- **Mute is what you hear:** a ticked Mute stays muted after a reconnect.
- Server names with a comma or colon work in "Connect to".
- Media names with `[`, `?` or `*` are found in the Preview panel.
- **HTML template preview** uses the system's web view: Edge WebView2 on
  Windows, WebKit on macOS and Linux. On Windows it is Chromium, as before; on
  macOS and Linux a template that relies on Chromium-only features may look
  different in Preview (not on air). Data, play, next, update and stop reach
  the template exactly as before on every system. One known difference on
  macOS and Linux: a background image or gradient set on the template's
  `body` shows only in the top-left part of the preview.

### Network items and services

- **HTTP GET/POST items** do not keep cookies between requests, and only
  Basic authentication (credentials in the URL) is supported. Digest, NTLM and
  Negotiate are not. `file:` and `data:` URLs are refused. HTTPS uses HTTP/1.1.
- Error texts from the network (DNS, TLS, refused connections) are worded
  differently. HTTP errors keep the original wording.
- The Sheets run sheet PDF has the same table and page layout, set in
  Helvetica.
- **A server that vanished is noticed.** When a server is switched off or
  unplugged without closing its connection, the client shows it disconnected
  after about 20 seconds and reconnects when it is back. The C++ client kept
  showing it connected for about fifteen minutes. A server that is only slow
  to answer is never disconnected for it, as before.

## Going back to the C++ client

You can go back at any time without converting anything: the database and the
rundown files are the ones the C++ client uses. This is checked by
having the C++ client's own code read what the Rust client wrote: the
database, saved rundowns, copied rows and presets, exported preset files,
layout presets, rundown versions, as-run logs and the Push tool's settings.

- **Windows:** Help > Check for Updates > **Put Back Previous Build** restores
  the build that the last install replaced, without a download, and the Rust
  build is kept so the step can be undone the same way. You can also pick any
  C++ build in Check for Updates and roll back to it; a copy of the database is
  kept beside the replaced build. Not during a show: the client closes and
  starts again.
- **macOS:** drag the C++ client's app from its dmg back into Applications.
- **Linux:** there was no C++ Linux package. Run the C++ client you built
  before.

What to know when you go back:

- Settings that only the Rust client has stay in the database and are ignored
  by the C++ client.
- A hotkey you rebound away from keypad Enter stays rebound.
- The faults listed in [CHANGES.md](CHANGES.md) come back with the C++ client.

## Known gaps in the first release

> Checked against main on 2026-12-10 09:30 UTC for the release notes of build
> 322. Check it again on the day of the release and strike out each line as it
> closes; the same list is in CHANGES.md under *Known gaps on the day*.

Joined to the window since the first version of this list, and tested there:

- ~~**Playing from the rundown**, with hotkeys, GPI and OSC.~~ The venue
  acceptance run ([docs/acceptance.md](../acceptance.md)) and the 60-step
  smoke show send the C++ client's AMCP byte for byte. Shotbox rows play too.
- ~~**File menu**, auto-save and crash recovery.~~
- ~~**Rundown tabs and split view.**~~ Each tab plays its own items, as in the
  C++ client.
- ~~**Inspector.**~~ Every field edits from the window.
- ~~**Live, Preview, audio meters and loudness.**~~
- ~~**Server configuration** from Server Status.~~
- ~~**Server Status** process control and release checks.~~
- ~~**Layout presets** saved from Settings.~~
- ~~GPI box and keep-awake from Settings.~~

Still open:

- ~~**Playing from the rundown.** Play, Stop, Load, Pause, Next, Update, Invoke,
  Preview, Clear, Play Now and Panic, with their hotkeys, GPI and OSC triggers.
  Rows fired by Simple Mode, the Shotbox and time triggers are logged but not
  sent. (Work item 100.)~~ Joined.
- ~~**File menu.** New, Open, Open Recent, Save, Save As, Reload and Close,
  auto-save and the crash recovery prompt.~~ Joined.
- ~~**Rundown tabs and split view.** Several rundowns in tabs, the split
  view, copy and paste between rundowns, presets and gateways.~~ Joined.
  Each tab plays its own items, as in the C++ client.
- ~~**Inspector.** Item properties cannot be edited in the window yet. (Item 102.)~~ Joined.
- ~~**Live, Preview, audio meters and loudness.** (Item 103.)~~ Joined.
- ~~**Server configuration** from Server Status says "not ported yet". (Item 104.)~~ Joined.
- ~~**Watch folders** are not polled.~~ Joined.
- **Stored data dragged onto the Inspector's template data** is not taken
  yet; double click it in the Library, or drop it on the selected template
  row in the rundown, instead.
- **Install and Put Back on macOS and Linux** are by hand, as above.
- **Durations on a new database.** Until a duration unit is chosen once (in
  Settings or the Inspector), a row shows its Duration in frames but plays it
  in milliseconds, as the C++ client does (KI 59). Whether to change this is
  still open: Q12 in [decisions-for-nick.md](../decisions-for-nick.md).
- Keypad Enter as a hotkey (see *Keyboard*), and HTTP cookies and non-Basic
  authentication (see *Network items*) are not planned for the first release.
  The HTTP question is still open: see Q3 in
  [decisions-for-nick.md](../decisions-for-nick.md), which lists every choice
  still to be made with what the build does today.

If you hit anything that is not on this page, note what you did, the time, and
attach the day's log from `~/.CasparCG/Client/Logs/`; Help > Bug Report > Collect a Bug Report
collects it for you.

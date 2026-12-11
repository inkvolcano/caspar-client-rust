# Moving from the C++ client to the Rust client

This is for operators and the people who look after show machines. It says
what to expect when a machine moves from the Qt/C++ CasparCG Client to the Rust
one, what looks or behaves differently, how to go back, and what is not in the
Rust client yet.

The short version: it is the same client. It uses the same database and the
same rundown files, sends servers the same commands character for character,
and keeps the same keys. Install it over the C++ client, open last night's
rundown and carry on. If something is wrong, put the C++ build back the same
way; nothing needs converting in either direction. You can also try it next
to the C++ client on the same machine first; read
[Running both side by side](#running-both-side-by-side) before you do.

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
| Servers, settings, hotkeys, panel layout, named layouts, Library, Open Recent | `~/.CasparCG/Client/Database.s3db` | Same schema and version. `--dbmemory` and `--sqlitepath` work as before. A database from any release since 2015 (database version 209 on) opens and upgrades the same in both. |
| Rundown files and exported presets | wherever you keep them | Same XML. A rundown saved by either client opens in the other, and so does one saved by any older build: every build since the fork and the official CasparCG client it started from were checked, item type by item type. |
| Rundown versions | `<rundown> versions/` beside the file | Same names and the same number kept. |
| Auto-save and crash recovery | `~/.CasparCG/Client/AutoSave/` | After a crash, the next client to start offers to recover the copies, whichever client wrote them. |
| Logs | `~/.CasparCG/Client/Logs/Client_<date>.log` | Same file, same line format, same retention (`LogDays`). The Rust client's log lines say the same things. |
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

- **The window title says RUST**: `CasparCG Client v2.3.1 build 322 - RUST`,
  then ` - SAFE START` and the rundown's path as before. Task bar, AutoHotkey
  or Stream Deck rules that match the title with the path straight after the
  build number need ` - RUST` allowed for.
- **Flat, Curve and Light themes** use the same colours, but buttons and tabs
  in Curve and Light are filled with one colour where Qt drew a gradient.
- An unknown or empty `Theme` setting gives Flat. Qt showed an unstyled
  window.
- The operating system's light/dark mode does not change the look; the theme
  you chose does, as before.
- **Item icons and menu symbols are drawn** (▶ ⏸ ■ ≡ 🔒 ⏱ and so on) rather than
  the old pictures. They mean the same things.
- **Light theme:** C++ release builds left the Light stylesheets out, so
  Theme = Light showed the plain Qt look there. The Rust client draws the real
  Light theme, so it will look new to anyone who uses Light.
- **Dialogs** open as windows inside the client, with their own title bar,
  rather than as separate windows of the operating system.
- **Number boxes, tick boxes and drop-downs** look different: a number can be
  typed, dragged sideways or stepped with the arrow keys, and the unit is
  shown inside the box. Settings pages use labelled buttons and sections that
  fold away where Qt had tabs and +/- buttons.
- **Panel tabs** are a little shorter and filled, with a small margin around
  the panel. The ≡ menu is in the tab bar, as before.
- **Text** is drawn by the new toolkit and can sit a pixel or two away from
  where Qt put it.
- **Windows high contrast** is followed. Links and the unlit lights of Trigger
  Banks use colours that are easier to read, and the Library's Tools labels
  in the Light theme can be read (they were white on white).
- In the rundown, **Go to top / Go to bottom** sit at the right of the tab bar
  instead of at the ends of the scroll bar, and are always shown.
- **Ctrl + and Ctrl − do not zoom** the window; there was no zoom before either.
- About and the bug report's `about.txt` name egui where they named Qt.
- Status bar messages are plain text. A message holding `<b>` or `&amp;` is
  shown as written.
- Release notes in Check for Updates are plain text rather than formatted
  Markdown. What's New shows headings, paragraphs and lists only.
- **Changing the channel colours** in Settings recolours every row at once.
  The C++ client recoloured only new rows; rows already in a rundown kept
  their colour until it was opened again. A changed **theme** still shows
  after a restart, as before; font size and header colours change at once,
  as before.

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
- **Activity:** "No Activity" is hidden while rows play; it stayed above them.
- **Rundown badges** (gateway, group, separator) keep what they first showed;
  the C++ client sometimes overwrote one a moment later.
- **Dragging a rundown tab** moves it when you let go, instead of sliding live.
- **Simple Mode** opens on the rundown's current row, not always the first
  key.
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
- **Help > Show Log** shows accented and non-Latin names whole while it
  follows today's log; the C++ viewer could show them as `�` marks.
- **Library thumbnails** are fetched once per server even when its connection
  drops and comes back during a refresh; the C++ client could ask twice and
  store one picture under two clip names. Comparing a server's thumbnail list
  no longer reads every stored picture, which with tens of thousands of clips
  took gigabytes of memory at each refresh.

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
- **A change that could not be saved to the database** (another program
  holding it for more than five seconds) is said on the status bar. The C++
  client only wrote it to the log.

### Still to be decided

A few behaviours are the same in both clients today and are waiting on a
decision that may change them in a later build. Until then nothing changes:

- A double Esc for Panic does nothing while the rundown's search bar is open.
- Editing a linked Template or HTTP clone (and opening a rundown with linked
  clones) adds another copy of the siblings' data rows.
- Shadow servers get a few odd commands for Clip, Crop, Grid and Commit
  items.
- A Fire at time in the hour the clock repeats in autumn can fire twice, and
  one in the hour it skips in spring does not fire.
- On a new database a Duration is shown in frames but played in milliseconds
  until the unit is chosen once in Settings.

### Playout and timing

What goes to the servers is the same, including the odd parts a show may rely
on (a still never sends `AUTO`, frame delays use the rate truncated to a whole
number, every command goes to every shadow), except for four faults fixed in
both clients (decided by nick, Q2a, Q4, Q7 and Q12 in
[decisions-for-nick.md](../decisions-for-nick.md)):

- **Shadow servers match the main server** for Clip and Crop (the transition
  time, not the item's duration), Grid's Stop and Clear (the shadows' grid is
  cleared too, and the main server only once) and Commit's Preview (each
  shadow commits its own preview channel).
- **Linked Template and HTTP clones** no longer pile up copies of their
  template fields and key/value pairs on every edit or open. A rundown saved
  with copies keeps them until the item is edited.
- **A Fire at time in the skipped spring hour** (02:00-02:59 in Amsterdam)
  plays at 03:00 that night instead of not at all.
- **Durations on a new database.** A new database counts durations in
  milliseconds, and a database where no duration unit was ever chosen shows
  them in milliseconds too (it showed frames while playing milliseconds).

- **Auto-Loop ticks exactly once a second.** The C++ client's one-second timer
  could fire up to 50 ms early, so loops now start a little more evenly.
- **Rundown timers do not wait for the window.** Delays and durations run on
  their own, so a slow repaint or an open dialog no longer holds up a scheduled
  play. The order of commands is unchanged.
- A negative OSC refresh rate still delivers timecode and audio levels; it used
  to silence them until a restart.
- **`%1` to `%99` in a media name** are sent as written. The C++ client
  replaced them with other text from the command.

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
- A password in an HTTP item's URL is written to the log as `***`.
- Reopening a recent rundown no longer writes a critical database error to the
  log each time.
- The Sheets run sheet PDF has the same table and page layout, set in
  Helvetica.
- **A server that vanished is noticed.** When a server is switched off or
  unplugged without closing its connection, the client shows it disconnected
  after about 20 seconds and reconnects when it is back. The C++ client kept
  showing it connected for about fifteen minutes. A server that is only slow
  to answer is never disconnected for it, as before.

## Running both side by side

Nothing stops the two clients, or two copies of one, from running at the same
time, and they share everything under `~/.CasparCG/Client`. That is fine for
trying the Rust client next to the C++ one, with these things in mind:

- **Tell the windows apart by their title**: the Rust client's says
  ` - RUST` after the build number.
- **Do not run a show on both at once.** Both connect to the same servers and
  either can play to them. Both listen on the same OSC port, and an incoming
  OSC trigger reaches only one of them, which one being up to the operating
  system. Give the GPI box to one client only (leave it unset in the other).
- **Settings are read once, at start.** A setting changed in one client is not
  seen by the other until it restarts. Whichever client saves a setting last
  wins; nothing else is lost. Cancel in the C++ Settings window puts back
  every setting that changed while it was open, including one the other
  client changed meanwhile: make settings changes in one client at a time.
- **The database is shared safely.** It cannot be damaged by the two clients
  (unless it is on a network share, which SQLite does not support for this).
  When one client is busy with it, the other waits up to five seconds. If it
  has to give up, the change is not saved: the Rust client says so on the
  status bar, the C++ client only in its log. In one rare case (the C++ client
  giving up just as it finishes a save) the C++ client then keeps the
  database locked until its next change, and the other client cannot read or
  save anything until then. If the Rust client says it could not save, change
  any setting in the C++ client, or close it.
- **Recovery copies.** Each running Rust client keeps its own auto-save copies:
  quitting one, or a second one starting, never removes or overwrites the
  other's. When one crashes, the one still running keeps the crashed one's
  copies, also when it quits, and the next Rust client to start offers only
  the crashed client's copies, not those of a client still running. A
  C++ client does not know about this: when a C++ client quits normally it
  removes every copy in the folder, the Rust client's too, and a C++ client
  starting while a Rust one runs offers the Rust client's copies as if they
  came from a crash (choose Not Now). So save your rundowns before closing the
  C++ client.
- **Open Recent** is one list for both, and **Template Push** keeps one set of
  settings; the last client to save them wins.
- **The log file** is shared: both write to the day's `Client_<date>.log`, and
  their lines are mixed together in time order. Send it with a bug report as
  usual, and say that two clients were running.
- **The "did not close" notice** can be wrong while two clients run: whichever
  closes first clears the marker the other relies on.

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
- ~~**Watch folders** are polled.~~

Still open:

- **Stored data dragged onto the Inspector's template data** is not taken
  yet; double click it in the Library, or drop it on the selected template
  row in the rundown, instead.
- **Install and Put Back on macOS and Linux** are by hand, as above.
- **Dragging rows between two client windows** (the C++ client and this
  one, or two of either) works on Windows and on Linux under X11 and
  Wayland, not yet on macOS. Rows dropped into the C++ client also make it
  delete the rows that were selected in the rundown they land in (a C++ bug,
  KI 100 in [known-issues-in-cpp-client.md](../known-issues-in-cpp-client.md));
  one Ctrl+Z there undoes the whole drop. Under Wayland rows dropped into the
  C++ client do not land at all, from this client or from another C++ one
  (the same bug); Library entries do.
- Keypad Enter as a hotkey (see *Keyboard*), and HTTP cookies and non-Basic
  authentication (see *Network items*) are not planned for the first release.
  The HTTP question is still open: see Q3 in
  [decisions-for-nick.md](../decisions-for-nick.md), which lists every choice
  still to be made with what the build does today.

If you hit anything that is not on this page, note what you did, the time, and
attach the day's log from `~/.CasparCG/Client/Logs/`; Help > Bug Report > Collect a Bug Report
collects it for you.

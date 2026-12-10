## What's new since build 289

### Settings: One Save Rule, Restarts, Defaults

- **OK and Cancel for everything.** Cancel - or Esc, or closing the window - puts every setting back as it was when Settings opened, in every section; OK keeps them. Before, some sections saved as you typed and others only on OK. The server, GPI and OSC output lists still save as you change them, and the window says so.
- **A restart when one is needed.** Settings read only at startup are marked * (theme, OSC, the Server Status options, client log days). When OK changes one, the client offers to restart; unsaved rundowns are asked about first.
- **Changed settings in blue.** A setting that differs from a new installation's is shown in blue, with the default in its tooltip.
- **Reset Section to Defaults.** Puts the settings of the section on screen back to a new installation's, then opens Settings on it again. Hotkeys keeps its own Restore Defaults.
- **One home per setting.** Delay and duration units are in Settings > Rundown as well as behind the Inspector's fr/ms buttons. The new-server-release notice is in Settings > Servers only; a panel's Size Mode menu says it is also in Settings > Panels > Layout.
- **Custom colours at startup, fixed properly.** Build 313's fix set the colours in the program's own copy of them, not in the one the panels read, so channel and button colours still appeared only after Settings had been opened. They are now loaded where the panels read them, before the panels are made.

### Settings By Task, With Search

- **Sections down the left instead of ten tabs.** The General tab, which had grown to about 200 rows, is split into the sections where people look for things. Nothing was removed or renamed; a section with several parts shows them as tabs.
- **Search settings**, above the sections: type a word and every matching row is listed - by its text or its tooltip - as "Section > row". Clicking one opens its section and tab, scrolls to it and marks it for a moment.
- The new-release notice for CasparCG Server is now in Settings > Servers > Server Settings too.

| Section | What is in it |
| --- | --- |
| General | Startup, theme and font, library, database, keep this machine awake |
| Rundown | Playback, recovery copies, missing media, reference pictures, records (versions, as-run, logs), timing and alarms, shell commands, repository |
| Hotkeys | As before |
| Preview | The preview panel and OGraf |
| Audio | Peak hold, clip latch and level, loudness |
| Panels | Panels, NDI and clock; Layout as a second tab |
| Look | Channel, interface and header colours |
| Servers | The server list; Server Settings (scanner port, release sources, new-release notice) |
| Control | OSC, GPI and Live Stream |
| Sharing | Live run sheet, Templates and Sheets |
| Simple Mode | As before |

### Settings For Values That Were Fixed

Values the client used to fix in code are now in Settings > General (new sections Records and Alarms, Audio and Servers, and the run sheet rows under Rundown), Hotkeys and Templates. Each keeps its old value until changed.

- **Loudness standard and target.** EBU R128 -23, ATSC A/85 -24, streaming -16 or -14, or your own, with the amber and red bands. The readout beside the meters is judged against it.
- **Clip light level.** -0.1 dBFS unless set; -1 or -2 for a true-peak delivery limit.
- **Frozen clip alarm.** How long a playing clip's time must stand still before it is marked FROZEN (3 s unless set).
- **Presenter countdown colours.** When the presenter view's countdown turns amber and red (30 s and 10 s unless set).
- **Run sheet token.** When set, the live run sheet opens only with ?token=... in its link; the presenter view on a channel carries it. Off unless set.
- **Web server listens on.** Every network (as before), this machine only, or one address. It covers the run sheet, the sheet cache and template pushes.
- **Scanner port.** Read from each server's own casparcg.config when the client can find it; otherwise this setting (8000 unless set).
- **As-run log.** How many days are kept (30 unless set) and the folder it is written to, such as a NAS or a traffic system's drop folder.
- **Rundown versions and client logs.** How many earlier saves are kept (10) and how many days of the client's own logs (30). Logs are no longer pruned before the setting has been read.
- **Double-Esc window.** How quickly the second Esc must follow the first (500 ms unless set), under Hotkeys.
- **Gateway re-check.** How often gateway items look at their conditions again (30 s unless set).
- **Server releases and nightly builds from.** A mirror for offline or mirrored estates; empty is GitHub and casparcg.com.
- **Shown in Settings > Templates.** Files per check and the GitHub API address, which could only be set in the database before, and the update source as a choice among the sources this build accepts.

### Settings Fixes

- **Custom channel colours are kept across restarts.** They were applied only
  once a slider in Settings was moved, so every start went back to the default
  colours.
- **NDI and Performance panel header colours** are applied at startup too, like
  the other nine panels.
- **Live Stream parameters are saved on OK**, including a preset picked from
  "Try:". They were saved only when the Port field finished editing.
- **Ctrl+, opens Settings.**
- **Clearer labels:** "Server connect button" (ask before disconnecting,
  disconnect at once, hidden), "Mark the last item fired on each channel",
  "OSC update rate" (it drives progress and countdowns as well as the meters),
  "Player log level" on Live Stream, text on the two clock boxes, and the
  template preview box no longer names a key that can be changed.
- 14 settings nothing reads any more are removed from the database.

### Loudness

- **Each channel's loudness beside its audio meters**, in LUFS: short-term
  (3 s) large, integrated and momentary under it. Amber when more than 2 LU
  from the -23 LUFS target of EBU R128, red beyond 5. Double-click it to start
  the integrated reading again.
- **Measured from the channel's NDI output** when the server's casparcg.config
  declares one and it is on the network: a real EBU R128 reading (K-weighted,
  gated), taken by an audio-only NDI receiver that plays nothing. The samples
  are the server's own, so full scale is the server's.
- **Otherwise an estimate from the OSC levels** the meters already read, shown
  with a ~ and labelled as an estimate. Those levels are peaks without
  weighting, so the estimate reads high on speech. NDI is never started for a
  channel that does not declare it, nor in a safe start; if NDI audio stops for
  5 seconds the estimate takes over until it comes back.
- Measuring starts when a channel's tab is first shown and keeps going while
  the client runs. The live run sheet lists the same readings.

### Edit Many Items At Once

- **Select several items and the Inspector changes all of them.** Channel,
  layer, delay, duration and the GPI and remote-trigger ticks already did; now
  the transition (type, duration, direction, tween) and the flags do too - loop,
  freeze on load, trigger on next, auto, auto play, auto loop and its delay on
  clips, stills, audio, HTML and colour items; use stored data, send as JSON,
  uppercase data and newline handling on templates; blur, speed, premultiply and
  progressive on image scrollers.
- A clip or template setting goes to every selected item of the same kind: set
  a mix transition with five clips and two templates selected, and the five
  clips get it.
- A blue line at the top of the Inspector says how many items are selected,
  so a change is never made to more items than meant. One undo step takes the
  whole change back.

### Find And Replace

- **Edit > Find and Replace (Ctrl+Shift+F)** replaces text across the open
  rundown, or every open rundown, in the kinds of text you tick: item labels,
  template field values and operator notes (ticked to start with), and HTML page
  addresses, custom AMCP commands and shell command lines.
- **Find All** lists every match first - rundown, item, where (which field or
  command line) and the text - and **Show** goes to the item. **Replace All**
  then changes them all.
- Match case and Whole words as you would expect. What you type is taken
  literally, both what is looked for and what replaces it.
- Each rundown's replacements are one step of its undo: Edit > Undo in that
  rundown takes them back. A locked rundown is left alone, and the window says
  which.

### Notes And Pictures On Keys And Shotbox Rows

- **Simple Mode keys and Shotbox rows show an item's reference picture and
  operator note when hovered**, as rundown rows already do. A key that has one
  carries a small mark in its top right corner (a framed picture, a pencil, or
  both); a Shotbox row carries it before its name.
- Changing the note or picture in the Inspector updates the key's hover at once.
  A Shotbox row is a copy taken when the item was dropped in, so it keeps the
  note and picture it had then.

### Presenter View On A Channel

- **The presenter view on a confidence monitor, played by the server.**
  Rundown > **Presenter View On A Channel...**: choose a server, a channel and a
  layer and press Put On. The server's HTML producer plays the presenter view -
  what is on air with its countdown, what comes next with its note - so any
  monitor fed from that channel shows it. The page fills the whole picture:
  choose a channel that goes to a monitor, not to air.
- The server fetches the page from this client, so the live run sheet has to be
  served; the window says so and has a button to turn it on. The address it
  gives the server is the one the client reaches that server from.
- **Take Off** clears the place the page was last put on - remembered across
  restarts - and never whatever the form shows, so it cannot clear something
  else. Putting it on somewhere new takes it off the old place first.
- If the client stops answering, the presenter view dims and says so, rather
  than counting down from what it last knew.

### Keep The Machine Awake, A Quieter Log

- **The machine stays awake while the client runs.** Windows does not sleep,
  start the screen saver or switch the display off - a playout machine that
  dozes off mid-show is a black screen nobody chose. On by default; Settings >
  General > **Keep this machine awake while the client runs** turns it off.
  Nothing in Windows' own power settings is changed, and it ends when the
  client closes.
- **The startup log is quieter.** Forty-three of the client's pictures carried
  a colour profile Qt's PNG reader complained about every time one was loaded
  ("iCCP: known incorrect sRGB profile"); the profiles are gone and the
  pictures look the same. The rundown's tab bar no longer logs two
  "No such slot" lines at every start - the connections it named were left
  over from an older layout and are already made in code.

### Presenter View

- **A presenter view of the live run sheet.** Open `/runsheet?view=presenter`,
  or tap Presenter view at the top of the page: what is on air in large type
  with its countdown and end time, and what comes next with its note - for a
  confidence monitor or a tablet on the desk.
- Next is what the operator has selected in the client, or the item after the
  one on air. With several items on air, the one ending soonest is shown big.
- The countdown turns amber in its last 30 seconds and red in its last 10; with
  a hard out, the time left to it is at the top.

### A Live Run Sheet For Phones

- **A live run sheet for phones.** Settings > General > **Serve a live run sheet
  on the network** makes every open rundown a page anyone on the network can
  open at `http://<this machine>:3000/runsheet` - floor manager, producer,
  presenter.
- What is on air is at the top with a large countdown to its end and the time it
  ends: clips from the server's own time, other items with a Duration from when
  they were fired.
- Below, the whole rundown with lengths, back-timed start times and notes; a tab
  per open rundown. Read-only, updated every second. Off by default.

### Run Sheet As A PDF

- **File > Export Run Sheet...** writes the open rundown as a PDF for whoever is
  not at the client: a floor manager, a presenter, a producer.
- One line per item, groups indented, with its type, server and channel-layer,
  length, start time, operator note and reference picture.
- Lengths and start times come from the timing bar, so the sheet and the bar
  agree. With a hard out, start times are back-timed to it; without one, they
  are counted from the top.

### Items That Fire At A Time Of Day

- **Items can fire at a time of day.** Type a time in **Fire at** in the
  Inspector - `19:59:50`, or `19:59` for the top of the minute - and the item
  plays at that time every day, as if Play were pressed on it.
- **Only while Rundown > Arm Time Triggers is on**, which is off at every start:
  nothing fires by the clock until someone arms it.
- The row shows the time and the countdown, amber when armed and grey when not.
  Disabled items never fire. Saved in the rundown as `<fireat>`.

### Frozen Output Pointed Out

- **A frozen clip is pointed out.** When a playing clip's time, as the server
  reports it, has not moved for three seconds, its channel's button in the
  Server Status lock grid flashes red, the row shows **FROZEN**, and the status
  bar names the clip.
- It clears by itself once the time moves again, or the clip is stopped or
  paused.
- A paused clip, and one that has reached its end and is holding its last frame,
  are not frozen. It relies on the server's OSC: without OSC monitoring, nothing
  is flagged.

### The Log In The Client

- **Help > Show Log...** shows the client's own daily log in a window: choose the
  day, show everything, warnings and errors, or errors only, and search for any
  word.
- With **Follow** on, today's log grows in the window as the client writes it -
  no more finding `%USERPROFILE%\.CasparCG\Client\Logs` to see what it said.

### Rundown Versions

- **Rundown versions.** Each save that changes a rundown keeps the file as it
  was, in a folder beside it - `Show.xml versions` for `Show.xml` - the newest
  ten.
- **File > Rundown Versions...** lists them: **Open in a New Tab** to look at one
  or copy items out of it, or **Put Back...** to make it the rundown again (the
  current save is kept as a version first, so that can be undone too).
- Saving without a change keeps nothing, and only the client's own version files
  are ever removed from that folder.

### Notes On Rundown Items

- **Notes on rundown items.** The Inspector has a **Notes** box for a note to
  whoever runs the rundown - "wait for the applause", "only if the guest is
  late".
- Hovering the row shows the note, beneath its reference picture when it has
  one. A small pencil mark on the row says it has a note.
- Notes are saved in the rundown file (`<note>`, only when there is one), travel
  with it, and an edit can be undone like any other Inspector field.

### Reference Pictures From Preview

- **Reference pictures from preview.** The Inspector's Reference row has **From
  Preview**: cue the item on preview, press it, and the item gets a picture of
  what is on the preview channel.
- Where the frame comes from is a setting, Settings > General > **Reference
  picture from preview**:
  - **Automatic**: the channel's NDI output when the server's casparcg.config
    declares one; otherwise a still the server writes into its media folder,
    when that folder is set for the server; otherwise nothing, with a message
    saying what is missing;
  - **NDI only**, or **Server still only**.
- NDI works for a server anywhere on the network and does not need the NDI
  panel to be showing it. The server still needs no NDI at all; the file it
  writes is removed again once read.

### Check Before Going Live

- **Check Before Going Live.** Rundown > Check Before Going Live... lists
  everything that would stop the open rundown from going to air as meant:
  - **media and templates that are not there** - the same check as the warning
    marks on the rows;
  - **servers** the rundown uses that are not connected, or not set up in this
    client, with how many items use each;
  - **items aimed at a locked channel** - a lock stops playout there, so such an
    item will not play until the channel is unlocked;
  - **sheet sources that do not answer**, for every sheet-driven template in the
    rundown: each sheet tab is read once (a copy the client already holds
    counts), and one that does not answer within 20 seconds is listed.
- Each line has **Show** to select the item in the rundown, and **Check Again**
  runs it again once you have fixed things. It runs when you open it - nothing
  is watched in the background.

### New Server Releases Pointed Out

- **New CasparCG Server releases are pointed out.** Once a day the client reads
  CasparCG's release list. When a newer stable server is out than one of yours
  reports, that server's ≡ button in Server Status turns orange and its menu
  says "CasparCG Server 2.5.1 is out (this server runs 2.5.0)".
- It only tells. Nothing is downloaded or installed - Download Server Build...
  does that, when someone chooses it. A server on a nightly of the next version
  is not marked as behind.
- **Tell Me About New Server Releases**, in the same menu, turns the daily check
  off, for machines with no internet or none allowed.

### Panic Keeps Locked Channels

- **The panic clear leaves locked channels alone.** A channel locked in Server
  Status - on one server, on all of them, or for a time - is not cleared by Esc
  twice, and the status bar names the channels it kept. Locking a channel is how
  you say nothing may touch it.
- **Held playout keys show what will fire** (with Settings > Hotkeys > Fire
  playout hotkeys when the key is let go). The bar at the bottom now names the
  item - "Play 'Lower third John' to PROGRAM" - and each row that will fire gets
  an outline, red for program and green for preview. Both move if the selection
  changes while the key is down.

### Debug Symbols With Every Release

- **Every release carries its debug symbols** as
  `casparcg-client-<tag>-symbols.zip`. A crash dump from a venue only says where
  a crash happened when it is read with the exact files of that build - the
  production machine that crashed on 289 had none. The update window never
  downloads them.
- **Reading a crash dump is one command:**
  `tools\read-crash-dump.ps1 -Dump <file.dmp> -Build <n>` fetches that build's
  symbols and prints where it crashed, by function and line.

### Safe Start And Crash Dumps

- **Safe start.** Hold **Shift** while the client starts to start it with the
  parts most likely to fail on one machine left off: the auto-save recovery
  offer (the auto-saves are kept), NDI, the sheet cache server, relay check-ins
  and pulls, and the HTML template preview. The title bar says SAFE START.
  Nothing is changed in the settings; the next start is a normal one.
- **Offered after a failed start.** If the last start never got as far as its
  window, the next one asks whether to start safely.
- **A session that did not close normally is noticed:** the status bar says so
  at the next start.
- **The bug report includes crash dumps.** Help > Bug Report > Collect a Bug
  Report now adds the client's newest crash dumps from the last two weeks (up to
  three, none over 300 MB). With the release's .pdb, a dump shows the exact line
  a crash happened on - that is how build 289's crash was found.

### Every Value Starts Known

- **No more startup crashes of the 289 kind.** Build 289's crash came from part
  of the window being used before it had a starting value, so it held whatever
  was left in memory. That made it crash on one machine and not another. Every
  such value in the client - 1,153 of them, in every panel and setting - now
  starts from a known one (empty, off or zero).
- A check now runs with every build and stops any new one from being added
  without a starting value (`tools/check-members.py`, in check-all and the Linux
  CI build). Nothing you see changes.
- Fixed: the server config editor (288) could skip its check for a missing
  `<controllers>` section on some runs - a loop read a list that was already
  gone. A second check now stops that kind of loop from being written again
  (`tools/check-loops.py`).

### Panic Clear Is A Setting

- **The double-Esc panic clear is now a setting, and it is off.** Settings >
  Hotkeys > **Esc twice clears every output (panic)**. Until it is ticked,
  pressing Esc twice does nothing special. **On a machine that relied on it,
  tick it again after updating.**
- On, it works as before: Esc twice within half a second clears every channel on
  every connected server, from any window of the client.
- Off, Esc is an ordinary key again: it closes the Server Config and Download
  Server Build windows and the rundown search box.
- Restore Defaults on the Hotkeys tab switches it off.

### Playout Hotkeys On Key Release

- **Playout hotkeys can fire when the key is let go.** A new option in Settings >
  Hotkeys, **Fire playout hotkeys when the key is let go**, is off by default;
  off, the hotkeys fire on the press exactly as before.
- On, holding a playout key is a moment to change your mind:
  - press **Esc** before letting go, and nothing is sent;
  - hold the **preview modifier** (Shift unless set otherwise) when you let go,
    and it goes to the preview channel instead. Whatever is held at the moment
    you let go counts, whichever key went down first;
  - press another playout hotkey while holding, and that one is sent instead.
- While a key is held, a bar at the bottom of the window says what will be sent
  and where: red for program, green for preview.
- Cancelling with Esc never counts as the first tap of the double-Esc panic
  clear.
- It applies to the playout hotkeys (Stop to Clear Channel). Trigger banks and
  the toggles still fire on the press. The menus still show each key.

## Installing

Build 316 of the client, 2.3.1.

**On build 210 or newer:** Help -> Check for Updates -> Download -> Install and Restart.

**On anything older**, which has no Install and Restart: Download, then Show Download, put `install-update.cmd` from this release into the folder that opens, close the client and run it. It works out the rest for itself. Only needed once.

Verified against SHA256SUMS.txt either way.

`server-php.zip` is the relay and the sheet cache, for a web host rather than a venue machine. Only needed if you want the estate view; templates and updates work without it. Deploy every file in it, the dotfiles included.

`casparcg-client-v2.3.1-316-symbols.zip` is this build's debug symbols, for reading a crash dump (tools\read-crash-dump.ps1). Not needed on a venue machine.
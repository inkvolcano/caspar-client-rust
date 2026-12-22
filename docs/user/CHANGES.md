# CasparCG Client — Changelog

All changes since forking the original CasparCG Client.

---

## The Rust Client

The client has been rewritten in Rust. It is the same client: the same panels, rundowns, item types, settings and keyboard habits, and it sends servers the same commands, character for character. It reads and writes the same database and rundown files, so a machine can move to the new client and back again without converting anything.

### What stays the same
- Rundowns, presets and exports saved by either client open in the other
- The database (devices, settings, layouts, library) is used as it is; nothing is converted
- Every AMCP command, OSC message and HTTP request is the same text
- Web requests (HTTP items, Check for Updates, bug reports, sheets, the scanner's media details) go through the computer's proxy settings as before: on Linux `http_proxy`, `https_proxy` and `no_proxy`, on Windows the Internet Options proxy, on macOS the network's proxy settings
- Odd behaviour that a show may depend on is kept, for example a still item never sends AUTO on Load
- Inspector edits land when they did: numbers, text and notes with each key, Fire at and typed NDI sources and watch folders on Return or when you leave the field. Sliders move as before too: a click beside the handle moves it one step of ten, and the chroma key sliders change the key only while dragged
- Moving over, running both clients side by side and going back are described step by step in the [migration guide](https://github.com/inkvolcano/caspar-client-rust/blob/main/docs/user/migrating.md)
- Rundown rows and Library entries drag between the previous client and this one, both ways, on Windows, macOS and Linux (X11 and Wayland), as between two windows of the previous client
- Build numbers carry on from the previous client: Rust builds are numbered from 322 up, so Check for Updates offers it to a machine on build 321 and can put that build back afterwards
- Check for Updates looks for new builds in both places they are published, so updates keep arriving if releases move; an update source the previous client stored is accepted without a warning

### Going back
- The previous client opens everything this one saves, and both use the same database without converting it. On Windows, Help > Check for Updates > Put Back Previous Build returns to the build this one replaced; on macOS drag the previous app back into Applications. The steps are in `docs/user/migrating.md`, under *Going back to the C++ client*

### Known gaps on the day
- Stored data dropped on the Inspector's template table is not taken yet: double click it in the Library, or drop it on the template row in the rundown
- Install and Put Back are by hand on macOS and Linux
- Keypad Enter cannot be used as a hotkey, and HTTP items send no cookies and use Basic authentication only
- The list is kept up to date in `docs/user/migrating.md`, under *Known gaps in the first release*. A few choices about how this build behaves are still open; each is listed, with what the build does today, in `docs/decisions-for-nick.md`

### Runs on macOS and Linux as well
- The client builds and runs on Windows, macOS and Linux from the same code
- The NDI panel and NDI inputs work on macOS and Linux too when the NDI Runtime is installed; the client looks for it in the same places and in `NDI_RUNTIME_DIR_V6`
- **CasparCG Template Push** now comes with every release, beside the client: `CasparCG Template Push.exe` in the Windows zip, `CasparCG Template Push.app` in the macOS disk image and `casparcg-template-push` in the Linux package
- On Linux, the editing keys in text fields follow Qt's Linux rules, as the previous client does: Redo is Ctrl+Shift+Z there (Ctrl+Y redoes only on Windows). Earlier Rust test builds used the Windows keys on Linux

### Windows
- Runs on Windows 10 and Windows 11, and on Windows 11 on ARM (the x64 build runs there under Windows' own emulation)
- HTML template previews use the Microsoft Edge WebView2 Runtime, which Windows 11 and an up-to-date Windows 10 already have. Without it the Preview panel says what to install, and everything else works as normal
- Opens over Remote Desktop, in virtual machines and with the basic display driver, as the previous client did: where the graphics card's OpenGL cannot be used, the client draws through Direct3D or Vulkan instead, in software if no graphics card is available, and notes it in the log
### Works with screen readers
- Narrator, VoiceOver and Orca can read the window: every button, field and list says what it is, including the icon buttons (the ≡ menus, Find previous/next, the lock buttons) and the rundown's rows (label, type, server, channel, layer, on air)
- Settings fields are read out with the label beside them
- **Ctrl+F6** moves the keyboard to the next panel (Ctrl+Shift+F6 to the previous one), bringing its tab to the front. F6 alone stays the Update hotkey
- The rundown is one Tab stop, as it was in the previous client: Tab passes it in one press and the arrow keys move through the items
- The Layout and Simple Mode pages of Settings can be arranged without a mouse: Tab to a column or panel, then **Alt+Left/Right** moves a column, **Alt+Up/Down** moves a panel within its list and **Alt+Left/Right** moves it to the list beside it (the last list is Hidden)
- The dividers between panel columns are read out by the panels either side ("Between Library and Rundown") and move with the arrow keys
- The B1-B9 indicators in Trigger Banks read out whether each bank is assigned

### Fixed on the way
These were faults in the previous client that the rewrite found and does not repeat:
- **A server stops answering after an error.** After a `400 ERROR` reply the client never processed another reply from that server until it was restarted. Every reply is now handled
- **Replies after a failed command.** After a one-line failure (such as `404`) the next reply was reported as that failure. Each reply is now reported as itself
- **Reconnecting.** A half-received reply from before a reconnect is no longer glued to the new connection's first reply, and Disconnect now cancels a reconnect that was about to happen
- **Servers that vanish or stop reading.** A server that was switched off or unplugged without closing the connection showed as connected for about fifteen minutes; it is now shown as disconnected within about 20 seconds and reconnected as soon as it is back. A server that stopped reading could leave the client unable to disconnect from it or ever connect again; Disconnect now works at once. A server that cannot be reached is tried again every five seconds instead of waiting up to two minutes per attempt, and a server name the network has stopped resolving no longer freezes the window
- **Server names with more than one address.** A server name that resolves to several addresses (IPv6 and IPv4, or two network cards) whose first address does not answer is now reached on the next one after five seconds; the previous client waited 30 seconds per address
- **A database the client may not open.** A settings database the user may not read, or a home folder where the client cannot make its folder, is reported in the window; the previous client closed at start without a word
- **Status messages and the Duration counter after a clock change.** They count real time, as before; a clock set back or forward while the client runs no longer keeps a status message up or ends a countdown early
- **Servers behind a proxy setting (Linux).** With `http_proxy` set, the previous client sent its connections to CasparCG servers, the rundown repository and NDI LIST through the web proxy, which most proxies refuse, so the servers never connected unless they were listed in `no_proxy`. They now always connect directly
- **Hotkeys and OSC while the Library refreshes.** A Library refresh from a server with many clips froze the window for up to half a second, so an F2 or an OSC trigger that came in during it reached the server that much later. Plays now go out within a few tens of milliseconds, refresh or not, even with a 2,000-item rundown open
- **Unusual server replies.** A malformed line in a server's reply (for example a thumbnail row with no size) is skipped instead of crashing the client
- **Percent signs in names.** A clip, template or file named like `50%2.mov` is sent with its name as typed; it used to be mangled
- **Check Before Going Live.** An item labelled with a percent sign, such as `100% %1`, is now named correctly in the locked-channel warning
- **GPI boxes.** Unplugging a GPI box that had already connected no longer closes the client, and a serial error in the first half second after opening no longer stops the box from connecting until a restart
- **Library thumbnails with many clips.** Each refresh read every stored thumbnail picture of a server just to see which were missing: with tens of thousands of clips that was gigabytes of memory, every refresh. It now reads only their names, dates and sizes. A server whose connection came back during a refresh no longer has its thumbnails fetched twice, with one picture stored under two clip names
- **Show Log while the client writes.** A clip or item name with accented or non-Latin letters could show as `�` marks in Help > Show Log when the log was read half way through writing it. It is now shown whole
- **Database.** A GPI port whose action this version does not know is skipped and logged instead of closing the client at startup, and a server address containing a quote no longer empties the Library
- **Layout.** A spanning panel listed in two columns no longer stops the window from opening, and a span running into the main column is laid out as intended
- **Open Recent Rundown.** A rundown whose path contains the word "Clear" is listed again
- **Closing the split view.** After the split was closed from the second pane, the rundown that had been active there kept answering the playout keys together with the one now in front, until the next change of tab. Only the rundown in front answers now
- **Saving to a place that cannot be written.** When a rundown cannot be saved (the folder is gone, the share is read-only, the disk is full) the client now says so and the rundown keeps its file; it used to say nothing and rename the tab after a file that was never written
- **Recovery copies of rundowns with the same name.** Two unsaved rundowns, or two rundowns called the same in different folders, each get a recovery copy; they used to overwrite each other's, so only one came back after a crash
- **Damaged recovery copies.** A recovery copy that cannot be opened is kept and offered again at the next start instead of being deleted with the ones that opened
- **Updating from a folder with an accented or non-Latin name.** Check for Updates could not install a new build when the client, the download or the user profile was in a folder such as `C:\Users\Jürgen`, or in one with `%` or `'` in its name; the update script could not find it. These folders now work
- **Recovery copies of rundowns with very long names.** A rundown whose name was close to the longest a file name can be never got a recovery copy; it does now
- **A full disk during a save.** When the disk filled up during File > Save, the previous client marked the rundown as saved and left an empty or cut-off file in its place. The rundown now stays unsaved and the client says the file could not be written
- **A full disk during an auto-save.** An auto-save that ran out of disk space replaced the last good recovery copy with an empty file, so nothing could be recovered after a crash. The last good copy is now kept until a new one has been written in full
- **Two clients open at once.** Both clients keep their recovery copies in one folder, and nothing stops a second client from starting. Quitting one client used to delete the other's recovery copies, two rundowns of the same name in the two clients overwrote each other's copy, and a client started while another was running offered that client's live work for recovery and then deleted it. Each running client now keeps its own copies: another client leaves them alone while it runs, and after a crash only the crashed client's copies are offered
- **A setting that could not be saved.** When another program (such as the other client) held the database for longer than five seconds, a change was not saved and only the log said so. The status bar now says so too. A save that timed out at its last step also kept the database locked, so the other client could not even read it until the next change; it is now undone at once and the other client carries on
- **Not Now in Recover Rundowns.** Not Now said the copies would be offered again at the next start, but quitting normally deleted them. They are now kept until Open or Delete is chosen, also when the window is closed while the box is up, in a safe start, and when a recovered rundown had no tab of its own. Auto-saves during the session no longer write over them
- **Yes to "save before you close/quit" when the save does not happen.** Cancelling the Save dialog, or a save that could not be written, still closed the rundown or quit the client, and the changes were lost. The rundown now stays open and, when quitting, the client stays open
- **A damaged or locked database.** When the database file was damaged, or another program held it, the client closed at startup with only a line in the log. It now opens with its default settings, says "Unable to open database" and why on the status bar, and leaves the file as it was
- **Dropping several Library items above a row.** Items dragged together from the Library and let go on the upper half of a row landed in reverse order. They land in the order they were dragged now
- **Dragging a linked clone.** Moving a linked clone to another place by dragging it quietly unlinked it. It stays linked now
- **An error in one panel closes the client.** A fault in a panel used to close the whole client, stopping autoplay and every timer with it. Now only that panel stops: it shows the error with a Try Again button, the error goes in the client log, and playout, timers and server connections carry on. A fault in one item's timer stops only that item (it plays again when you press it), and the rest of the rundown keeps its timing
- **Sheet Cache Bypass from a web page.** A script on any web page open in the client machine's browser could switch the sheet cache to bypass, and the template push token could be guessed through the bypass address without limit. A web page now needs the token like any other machine, and five wrong tokens lock the address out for a while, as for template push. Typing the bypass address into the browser on the client machine still works without a token
- **AutoPlay late on 59.94 channels.** On a 59.94 or 29.97 channel the client read the server's frame rate as 60000 or 30000 frames a second, so an AutoPlay chain after a clip waited for the clip's very last report instead of going on two frames before its end. The frame rate is now read as the server sends it, 60000/1001
- **Passwords in HTTP item addresses.** An HTTP GET or POST item whose address holds a password (`http://user:password@host/`) showed the password in the HTTP Log panel and the client log. It is now shown as `***`; the request still sends it
- **Moving a row while it is on air.** Moving a still or template into or out of a group, or grouping or ungrouping it, while it waited for its Duration to run out left it on air for good, and a delayed item moved before its delay had passed never went out. A moved row now keeps its timing
- **AutoPlay cutting a clip short.** When a clip was played on a layer where the same clip had just been running, the server's last reports of that earlier run could reach the client after the new PLAY and be taken as the new run's: the chain went on to the next item at once, cutting the clip short. Reports that say the clip has played longer than it has been since its PLAY are now known to be the earlier run's and no longer move the chain
- **Durations on a new database.** A new database counted a row's Duration in frames on screen while playing it in milliseconds (700 showed as 14s at 50 fps and was taken off after 0.7 s). Durations are now milliseconds unless Frames is chosen. A database where no duration unit was ever chosen now shows its durations in milliseconds, where it showed frames; what plays is unchanged
- **Shadow servers.** Clip and Crop items sent shadow servers the item's duration as the transition time, a Grid item's Stop and Clear never cleared the grid on the shadows (and cleared the main server once more for each shadow), and a Commit item's Preview sent every shadow the main server's preview channel. Shadows now get the same as the main server
- **Linked Template and HTTP clones.** Every edit to a linked Template or HTTP clone, and every open of a rundown with linked clones, added another copy of the template fields or key/value pairs to the other clones, so they sent the same fields several times. They no longer pile up; a rundown saved with copies keeps them until the item is edited
- **A Fire at time in the skipped spring hour.** A time between 02:00 and 03:00 on the night the clocks go forward did not fire at all that night. It now fires at 03:00
- **A slow network share freezes the window.** With the as-run log folder or a server's media folder on a share that answered slowly, every PLAY (which writes an as-run line) and every rundown opened (which checks the media is there) held the whole window, and with it GPI and OSC triggers, until the share answered. Both now happen in the background: the as-run lines and the missing-media marks are the same, they just no longer make the window wait. Stopping a Live stream or an NDI source, and starting a clip's sound in the Preview, no longer pause the window either
- **Recover Rundowns with ten rundowns open.** After a crash with all ten tabs in use, Open read the tenth recovered rundown over the ninth and then deleted every recovery copy, so one rundown was lost. All ten come back now
- **Auto-save no longer freezes the window.** Every auto-save serialised every open rundown in the window's own time (about half a second with nine 2,000-item rundowns, at every auto-save even when nothing had changed); it is now written in the background
- **The Clock changes on the second.** The clocks used to tick once a second from whenever the panel was opened, so they could show the time up to a second late and now and then skip or repeat a second. The digits now turn over on the second
- **Fill and Perspective on CasparCG 2.4.** Every Fill or Perspective item, and every clip with a transform, sent `MIXER MIPMAP 0` first, which a 2.4 server answers with an error. MIPMAP is now sent only when Use Mipmap is on
- **Embedded transforms.** Every one was played on a real CasparCG 2.4.3 and 2.5.0 server and checked against the picture, and these did not work: an item with a Rotation (or only an Anchor) went three quarters off the screen at the top left; an Entrance Animation never started from its From value, so a fade from 0 did nothing; four of the entrance curves (Exponential) and EaseOutInBack were refused by the server; and Extract Transforms lost a Clip, Crop or Anchor. All of them work now
- **Embedded transforms stay inside their item.** They belong to the layer on the server, so they used to stay behind for the next item, and they changed the picture on air just before the new one appeared. Every item now starts on a clean layer. When its transforms differ from those of the item on air, it is loaded behind that item and taken with its transforms as soon as it has a picture, right after one of the status (OSC) reports the server sends before every frame, so that both land in the same frame. With OSC monitoring off in Settings > OSC, or blocked by a firewall (UDP 6250), it waits 0.1 s instead, and about one hand-over in fifty shows a frame of the old picture with the new transforms. An AutoPlay clip keeps its transforms back until the clip in front ends. A mixer item (Fill, Opacity and so on) works on what is on air when you play it, so play it after the clip, not before. Extract Transforms puts its rows below the item for the same reason
- **EaseOutInBack.** A clip, still or mixer item with this curve was refused by the server and did not play at all. It plays now
- **The Embedded Transform section.** It now shows a small picture of where the item will be on the screen, shows only the numbers of what is ticked, starts each item from the defaults instead of the numbers of the item before, and has an arrow to put a value back. Ticking Rotation or Anchor no longer moves the picture
- **The File Recorder's time.** The recorder row showed the number of frames recorded as seconds, so its time ran 25 or 50 times too fast. It now shows the time recorded
- **FROZEN after Clear Output.** A clip that was playing when Clear Output cleared its channel was marked FROZEN three seconds later. A cleared clip is no longer watched

---

## Nestable Groups

Groups can now contain other groups, up to 2 levels deep. An outer group can hold inner groups, but inner groups cannot nest further.

### Creating Inner Groups
- Select items inside a group and use Group (right-click or shortcut) to wrap them in an inner group
- Drag a top-level group into another group to make it an inner group
- Copy/paste groups into other groups

### Moving Items
- Move-into-group works for both items and groups (with depth validation)
- Move-out-of-group promotes items one level: depth 2 items move to the outer group, depth 1 items move to top level
- Ungroup dissolves the selected group, promoting children to the parent level

### Autoplay with Inner Groups
- **Expanded inner group**: Children are flattened into the parent group's autoplay queue — they play sequentially as if they were direct children
- **Collapsed inner group**: All children execute at once as a single batch, then the outer queue advances to the next item
- Video-to-collapsed-group transitions defer to end-of-clip for clean handoffs
- Loop rebuild handles inner groups the same way as initial queue building

### Depth Enforcement
- Groups are allowed at depth 0 (top level) or depth 1 (inside a group)
- Non-group items are allowed at depth 0, 1, or 2
- All operations (group, ungroup, move, paste, drag-drop) enforce these limits
- Context menu disables "Group" when nesting would exceed the maximum depth

---

## Visual Overhaul

### Channel Badges
Every rundown item now shows a **36px channel badge** with a unique color per channel, replacing the old plain color strip. Colors use golden-angle hue rotation with a 120° offset for maximum visual separation: Ch1 blue, Ch2 orange, Ch3 cyan, Ch4 purple. The formula is centralized so badges, active animations, and activity entries all use identical colors.

### Active Animation
When an item is triggered, it flashes from white to the channel-specific color instead of the old red-to-green flash.

### Color Palette
The entire color system has been replaced with 30+ semantic RGBA colors organized by hue. Old named CSS colors like "Sienna" and "OliveDrab" are gone — everything uses translucent RGBA values with consistent opacity levels.

### Menu Margins
All menus (top menubar dropdowns, right-click context menus, and hamburger/panel menus) now have consistent left padding. Previously only the hamburger menus had left margins.

### Duration Labels
All item types now show human-readable duration labels:
- Movies and Audio: "1m23s" format instead of timecode
- Stills and Templates: duration with stopwatch icon
- Aware of delay/duration unit (frames vs milliseconds) and actual channel FPS

### Delay Display
Delay indicators now use an hourglass icon and show human-readable values ("1s" instead of "1000").

### Inspector Unit Toggles
The delay and duration fields in the inspector each have a toggle button ("ms" / "fr") to switch between milliseconds and frames independently. Clicking the button converts the value using the channel's FPS. Items without a CasparCG channel (Group, GPI, OSC, HTTP, Playout Command) are locked to milliseconds.

### Duration Format Setting
A "Duration format" setting in Settings > General lets you choose between:
- **Human Readable** (default): "1m23s" style
- **Timecode (HH:MM:SS)**: legacy "00:01:23" style

Changing the format updates all rundown item labels immediately.

---

## AutoPlay System

### Top-Level Chaining
Items can chain automatically between groups using autoplay. Movies preload via LOADBG AUTO, stills chain when their duration expires. Video-to-still transitions use deferred routing to ensure clean handoffs.

### AutoPlay on Stills
Stills now have an AutoPlay toggle in the inspector, allowing them to participate in autoplay chains.

### Group Loop & AutoPlay
Groups have loop and autoplay properties with visual indicators. Loop causes the group to restart after the last item finishes; autoplay chains to the next group.

### Live Loop Toggle
Toggling loop on a playing movie sends a live CALL LOOP command to CasparCG — no need to stop and restart.

### Per-Item Auto-Loop with Countdown
Movies, stills, templates, and groups now have a per-item **Auto-Loop** toggle. When enabled, the item fires, then re-fires after a configurable delay (in seconds), and continues looping until the toggle is turned off. Auto-looping a group re-plays the whole group (including its AutoPlay chain) each cycle.

- Set delay and toggle Auto-Loop in the item's inspector, or right-click the item → **Auto-Loop** for quick presets (5s / 10s / 30s / 60s / Custom…).
- Each item runs its own countdown — multiple items can loop independently.
- A distinct **LOOP** row appears in the Activity panel per looping item, with a progress bar counting down to the next fire.
- Delay and enabled state persist with the rundown XML (`<autoloop>`, `<autoloopdelay>`).
- The loop cancels on any manual Stop or Clear of the item, on disabling the item, and when a Clear Output item wipes its channel — it never re-fires after you've stopped it.
- New **Stop All Auto-Loops** tool item (Library → Tools, or right-click → Other): fire it to instantly kill every running auto-loop countdown in one go — a panic button for loops. It fires immediately, ignoring any item delay.

---

## Simple Mode

A new operator-focused interface, toggled via **View → Simple Mode**, aimed at prebuilt projects where the full rundown UI is more than the operator needs.

### Button grid instead of the rundown
- The center area becomes a **streamdeck-style grid of buttons** — one per rundown item flagged with the new **"Show as button"** checkbox in the inspector's new **Simple Mode** section (flag persists in the rundown XML).
- Clicking a button **selects** the item (same semantics as clicking a rundown row) — all playout hotkeys (F1/F2/…) then act on it, exactly like the normal interface.
- **Square, Companion-style keys** in a fixed slot grid — empty slots render as numbered dashed placeholders so the full grid is always visible. Buttons whose sub-buttons need more room stay grid-aligned by spanning extra slots vertically. Cells size themselves to fill the panel width; labels word-wrap to fill the key face; the selection border wraps the whole key including its controls.
- Per-item **Next** control on the button face (checkbox under "Show as button") alongside the readable ▶/■ controls. The ▶/■/⏭ controls are **true squares** — each control's height matches its share of the key width, so they read like real hardware keys.
- **Dropdown groups**: tick **"Treat as dropdown"** on a group (inspector → Simple Mode) and that group becomes a chooser instead of a container. Its Simple Mode key shows the group name, the **armed choice as a sub-label**, and a dropdown of the group's children, and **Play / F2 fires only the selected child** — as do Stop, Next and PVW. Build the list the normal way: make a group, put the items in it, tick the box. The selection is remembered in the rundown XML (`<treatasdropdown>`, `<dropdownindex>`), and picking from the dropdown also selects that key so the hotkeys land on it. The redirect happens in the central playout path, so it applies to hotkeys, buttons and OSC triggers alike.
- **Preview (PVW) control** on each key, toggled in Settings → Simple Mode. It plays the item — or the whole group — on the device's **preview channel**, leaving program untouched. It sits in the same square control row as ▶/■/⏭ and shrinks them evenly to keep every control square.
- **Taking a previewed item to program clears its preview layer**: pressing Play (button or hotkey) on an item that is sitting on the preview channel clears **only that item's layer** there — other items parked on other preview layers stay up. The client tracks the preview layers it lit (per device/channel/layer), so nothing else on the preview channel is ever touched.
- **Arrow-key grid cursor**: the arrow keys walk a cursor over the whole grid, empty slots included (Companion-style). Landing on a button selects it — same as clicking it, so the playout hotkeys immediately act on it; an empty slot under the cursor shows a light border. Clicking anywhere in the grid puts the cursor there too.
- **Two-step move, Companion-style**: select a button, press **Move**, then click a free slot (free slots highlight blue) — buttons never overwrite or displace each other. **Remove** takes a button off the grid by clearing its flag; the rundown item itself is untouched and keeps its slot for re-flagging. Slots are saved per item in the rundown XML (`<simplemodeslot>`), so arrangements travel between clients.
- Optional **▶ / ■ controls** on each button face for mouse-only operation (Settings → Simple Mode).
- **Explicit key size** in the button's right-click menu (**Button Size**): **Width** single or double, **Height** auto / single / double. Auto height grows only as far as the content needs; an explicit height is honoured exactly. Double-width keys occupy two columns and never straddle the grid edge or overlap a neighbour — moving one still refuses any placement that would overwrite. Persists per item in the rundown XML (`<simplemodewidth>`, `<simplemodeheight>`).
- Keys only span a second slot when their content genuinely needs it: the row calculation mirrors the rendered key exactly — the same widgets, heights and spacing, with the label's wrapped height measured from the real text — instead of a padded estimate. Adding an **icon**, a dropdown or a couple of invoke sub-buttons no longer pushes a key to double height unless it truly doesn't fit.
- **Grid dimensions (columns × rows)** are set directly in the bottom bar (1–12 each, persisted); cells scale dynamically so the configured grid fills the panel in both directions while staying square.
- Item colors (Colorize Item) carry over as button colors; the selected button shows a green border.
- Each key carries a **tally strip** along its top edge that lights while that key is the **last thing fired** on its channel — the same moment and the same per-channel rule the rundown uses for its own active marker, and the same active colour (including a custom one). The strip always occupies its height, so lighting up never moves anything on the key.
- Each key carries a **channel badge** directly under its control row, showing channel and layer, coloured by the same channel-colour logic the rundown badges use — so a channel reads the same everywhere in the client.
- **Keys hold their place.** Positions are written down as soon as a key is drawn, so removing a button — or deleting its item from the rundown — leaves every other key exactly where it was instead of sliding up to fill the gap. Changing the grid width translates saved positions through their row and column, so keys stay put there too. A position is written only the first time a key is drawn, so a key temporarily displaced by a neighbour that grew keeps its saved home and returns to it — resizing the window can never permanently rearrange the surface.

- All of these live in one **Simple Mode** section in the inspector — "Show as button", "Show next button", "Show invokes on group button" and "Treat as dropdown" — collapsed by default like Embedded Transform, so it stays out of the way until you need it.

### Labeled invokes as sub-buttons
- The Invoke section in the normal inspector gains a **Label column** per invoke row (persisted in the rundown XML).
- New **Discover Functions** button in the Invoke section: scans the template's HTML for its JavaScript function declarations (webcg lifecycle functions — play, stop, next, update, remove, init, data — are skipped) and offers them as **dropdown choices on each Function field** (still free-typeable). The dropdowns also refresh automatically for the selected item's template when switching rundown items. Fill the Label column for the invokes that should appear as Simple Mode sub-buttons.
- In Simple Mode, template buttons show a sub-button per **labeled** invoke — the label is what the operator sees; unlabeled invokes are hidden there. Each sub-button spans the **full width** of the key, so long labels stay readable; the key grows downward into extra slots to fit them.
- **Invokes on group buttons**: a template inside a group can publish its labeled invokes onto the *group's* button via **"Show invokes on group button"** (inspector → Simple Mode). The group key then shows those invokes as sub-buttons and firing one hits that child template on its own channel/layer — so an operator can drive a whole group from one key. Persists in the rundown XML (`<simplemodegroupinvokes>`); works for templates nested one group deep.
- Invoke rows in the inspector have a **drag handle** (grip at the left of each row) — drag a row up or down to reorder the invokes. The order is what Simple Mode's sub-buttons follow and what gets saved to the rundown XML; the F7 default marker stays with its row.

### Own layout
- Simple Mode has a completely **independent panel layout** (own column order and panel assignments), edited in **Settings → Simple Mode** — same editor as the normal layout, empty by default. Any panel can be placed, including the new **Simple Inspector**.

### Simple Inspector
- A stripped-down inspector panel showing only: **label, channel/videolayer, and the template's key/values** with an **Update** button that pushes edited values to the on-air template.
- Header matches the full template inspector: **Update, + and −** sit right-aligned above the data table (same tool-button style); rows are edited — including their mode (text/integer/decimal/boolean/color/cycle) — by **double-clicking**, via the same dialog as the full inspector.
- The panel carries the **standard panel menu** (hamburger): move between panels, size mode, anchor, collapse.

### Button context menu (right-click)
- **Label Size** (Small → Huge) and **Set Icon...** per button — the icon picker offers a glyph/emoji grid plus free text, stored as text in the rundown XML so icons travel between clients with no image files. Both persist per item (`<simplemodelabelsize>`, `<simplemodeicon>`).
- **Remove from Grid** is also available in the menu (clears the flag; the rundown item is untouched).

### Update button in the full inspector
- The normal template inspector's Import Fields row now also has an **Update** button — both inspectors share the same look, and template data can be pushed to air from either.


---

## Dialog Positioning Fix

The key/value add/edit dialogs (template data, HTTP GET/POST data) position themselves near the cursor — they are now clamped to the visible screen area, so they can no longer open off-screen when the inspector sits near a screen edge.

---

## Sheet-Bound Templates

A template that lives off a Google Sheet row can now say so, and the inspector resolves it — the operator sees real names and numbers instead of the ids used to fetch them.

### What a template declares
Alongside the two objects that already exist, a template adds three more. Same rules: flat, quoted strings, inline.

```js
window.debugData      = { "name": "Amine Gouiri", "number": "9" };
window.debugDataModes = { "number": "integer" };

window.debugDataTab   = "LINEUP";                              // which tab
window.debugDataKey   = "f0";                                  // column identifying a row
window.debugDataMap   = { "name": "NAME", "number": "NUMBER" }; // template key <- sheet column
```

### What the item stores
Only which row it is. The tab, the key column and the mapping all come from the template, so the same binding never has to be described twice. Persists in the rundown XML (`<sheetrow>`, `<sheetresolvedat>`).

### In the inspector
- A **Sheet** row appears — and only appears — for templates that declare a source. It shows the tab and key column, a row picker, a **Resolve** button, and when the values were last read.
- Resolve fills the mapped keys and stamps the time. The picker then lists every row, showing the id alongside the first mapped column so the list reads as names rather than ids.
- **Bound values are read-only**, tinted and flagged, since the sheet owns them. Clearing the row binding hands them back for editing by hand.
- A missing row or a renamed column says so rather than sending blanks.

### Sheets strain meter
The Performance panel gains a **Sheets** row whenever something touches a sheet: a meter showing reads in the last minute against the per-minute budget (60 by default, configurable). It counts this client's own reads exactly and estimates template reads from the plays it fires, since a sheet-driven template reads the sheet every time it renders and that traffic happens inside the graphic where the client cannot see it. Green under half, amber past half, red past three quarters; the tooltip splits the two figures. The row stays hidden on shows that never touch a sheet.

### Publishing strain outward
One client can never see the whole picture: it counts its own reads exactly, but reads made inside a graphic happen where it cannot look. So it publishes what it does know and lets something with a wider view do the totalling.

Set **Settings → Sheets → Report to URL** and the client POSTs a small JSON body every ten seconds, broken down per spreadsheet because the budget belongs to the API key rather than to the client:

```json
{
  "source": "casparcg-client",
  "host": "GALLERY-PC",
  "windowSeconds": 60,
  "limitPerMinute": 60,
  "at": "2026-09-02T12:00:00Z",
  "sheets": [
    { "spreadsheetId": "1AbC...", "clientReads": 3, "templateReadsEstimated": 9 }
  ],
  "note": "clientReads are exact; templateReadsEstimated is inferred from plays of sheet-driven templates"
}
```

Nothing is sent when the field is empty, or when no sheet has been read in the last minute. The same tab now also exposes the **cache service URL** and the **per-minute budget**, which previously had to be set in the database by hand.

A collector to receive it (`strain_server.php`, sits beside `local_server.php`) accepts these reports, and also accepts a one-line tick from a template each time it reads the sheet:

```
GET strain_server.php?tick=1&spreadsheetId=<id>&source=<template>
```

Ticks are counted rather than inferred, so where templates report for themselves their own count **replaces** the client's guess about them instead of being added to it. `GET strain_server.php` then returns the total per spreadsheet, flagged `counted` or `estimated`, with stale sources listed but excluded — one URL for the Salvo connector to poll.

### Hosting the cache in the client
The client can now be the cache service, so the PHP one beside it becomes optional. **Settings → Sheets → Host the cache in this client**, pick a port (3000 by default) and a folder.

It answers on the parameters rather than on a path — any request carrying `spreadsheetId` and `sheetNumber` is a cache request — so a template still asking for `local_server.php` reaches it untouched. File names match the PHP service too, so an existing `sheets_data` folder can be used as it stands.

| | |
|---|---|
| `GET …?spreadsheetId=X&sheetNumber=N` | cached rows, or 404 |
| `POST …?spreadsheetId=X&sheetNumber=N` | store rows |
| `GET /strain` | reads in the last minute, totalled |
| `GET /strain?tick=1&spreadsheetId=X` | a template reporting one read |
| `GET /bypass?on=1` / `?on=0` | throw the switch from anywhere |

**Bypass** now lives where it is quick to reach: **Other → Sheet Cache Bypass**, the settings tab, or that URL. Reads answer 404 so graphics go live to the sheet; writes still land, so the cache stays warm for the moment it is switched back on.

Because a template warming the cache has already paid Google for that read, a `POST` is counted as a read — which means **strain becomes counted rather than estimated with no change to any template**. The client's own warm writes carry `via=client` and are skipped, since the read behind them was already counted on the way in. Where counted reads exist for a spreadsheet they replace the play-based guess instead of adding to it.

`GET /strain` returns the same body the client POSTs outward, so the Salvo connector can either be pushed to or poll — whichever suits it.

### Warming, driven by demand
Nothing is warmed on a schedule. A tab is refreshed because something asked for it — a template went to air, the inspector resolved a row, the cache came back empty — and then only if what is held has gone stale (30 s by default). The traffic stays proportional to the show rather than to the clock, and a show that touches nothing generates nothing.

A play is the strongest signal there is, so it refreshes the tab it used: not for the play that just happened, but for the next one.

Refreshes read through the **keyless proxy** named as `mainurl` in the project's `project.js` — the client parses it now — so they cost nothing against the per-minute budget, and the rows come back already in the shape the cache holds. Without a proxy a refresh has to come out of the budget, so it is skipped once the budget is half spent: the show's own reads come first.

Several tabs wanted at once trickle rather than burst, spaced 1.5 s apart. Both numbers live in **Settings → Sheets → Warming**. Proxy reads are reported separately in the strain figures, as traffic that is not budget.

Rows also stay in memory for ten seconds, so walking a list of them is not a request apiece.

### A row picker built for Simple Mode
The full inspector's version is a data source with a resolve step. This one is a list of names: pick one and the values follow, in a single click. It appears only for bound templates, loads its list on selection without being asked, and shows the sheet and the last resolve time in its tooltip rather than spending a row on them. Values the sheet owns are tinted and not editable by hand, the same rule as the full inspector.

### Duplicated items keep their settings
`clone()` is written once per item type and only ever knew about that type's own command, so anything shared by every command had to be repeated forty-odd times — and was not. A duplicated item silently lost its Simple Mode button settings, and a template lost its sheet binding.

Duplication now goes through one seam that carries those across, so the fix holds for properties added later too. The one thing deliberately not copied is the button's **slot**: a slot holds one item, so a copy settles into the first free place instead of fighting the original for its own.

### Seeing what the sheet returned
The inspector shows only the columns a template declares, which is the right amount to work with and the wrong amount to debug with: a blank value could be a renamed column, an empty cell, or a row that resolved somewhere unexpected, and they all look the same.

A **Data** button beside Resolve (and the same button in the Simple inspector) shows the whole row as it came back:

- Mapped columns first, in the order the template declares them, each with the template key it feeds
- Unmapped columns after, dimmed — what the template *could* read next
- A declared column the sheet does not have is marked in red as **(no such column)**, and a column that exists but is blank reads **(empty)** — the distinction that is otherwise invisible
- **Copy** puts the row on the clipboard as JSON

If nothing has been read yet the button reads the row first and opens on the answer, so it means the same thing whether or not you resolved.

### Switching a project between cache and live, from inside the client
**Settings → Sheets → Template Projects** lists every discovered project with a checkbox. Ticked writes `local = true` into that project's `project.js`, so its templates read the cache at localhost:3000; unticked writes `false`, which is a relative path that fails inside CasparCG and sends them straight to Google.

The flag is written into the project's own `project.js` rather than kept as a second copy here, because that file is what the templates actually read. Only the value is rewritten — comments, spacing, line endings and the keyword in front of it are left exactly as they were. A project without a `local = true/false` line is listed but not switchable; nothing is invented in a file we do not own.

Templates pick the change up the next time they load.

### The key/value table sizes itself
It is now as tall as the keys in it plus one free row, so there is always somewhere obvious to add the next key and no empty space when there are only two. Applies however the rows arrived — typed, imported, resolved from a sheet, or undone. Past twenty rows it stops growing and scrolls, so a large template does not turn the inspector into one long scroll.

### A light for the cache in the Server Status panel
The hosted cache now sits with the playout servers, in the same shape as a device row — name, light, button — because it answers the same question: is this thing responding right now, and can I change that from here.

- **Green** — listening and serving. The button reads **Bypass**.
- **Amber** — listening, bypassing. Deliberately serving nothing while writes still land, so it is amber rather than red: a red light here would read as a fault every time somebody went live on purpose. The button reads **Serve**.
- **Red** — enabled but not listening, which almost always means the port already belongs to something else. The tooltip says so, and names the port.

The row is hidden entirely when the client is not hosting the cache.

The button is the bypass switch, so throwing it mid-show does not mean going looking for a menu. The light is read back from the server every couple of seconds rather than remembered from the last click, so it stays right when bypass is flipped from the menu, the settings or over HTTP.

### Strain reporting works both ways
The client already published what it was spending. It now also accepts what other applications are spending, so whichever end does the adding up has the whole picture instead of its own corner of it.

```
POST /strain          a windowed report from another application
GET  /strain?tick=1&spreadsheetId=X[&count=N]   one read, or N of them
GET  /strain          everything, totalled
```

The body is the same one the client publishes, so a client can report to another client with no translation:

```json
{ "source": "dataconnector", "host": "SALVO-PC", "windowSeconds": 60,
  "sheets": [ { "spreadsheetId": "1AbC…", "reads": 12 } ] }
```

`reads` is the plain way to say it; a report carrying `clientReads` and `templateReads` instead is added up the same way, which is what makes the client's own output valid input.

Reported reads appear as `externalReads` per spreadsheet, counted into the total and kept separate as well, so it stays clear which part of a total was not seen first-hand. They also feed the Performance meter, whose tooltip names them only when somebody is reporting.

A report describes a window, not a running tally, so a reporter that stops fades out after ninety seconds rather than holding a number up forever. `GET /strain` lists every reporter with its age and whether it has gone stale, so a total can be trusted or not on the evidence.

The `?tick=` form now takes an optional `count`, so an application batching its own reads can say so in one request instead of one per read.

Reports are read for numbers and identity and nothing else: no field of one reaches a file path, a URL or a command, source and host are length-capped, and a reporter that keeps renaming itself cannot grow the table without bound.

### Clearing the cache
**Settings → Sheets → Host the cache** gains a **Clear cache** button, which carries the count and size of what it would remove — so it states a fact about the cache rather than being a lever with an unknown effect. It disables itself and reads *(empty)* when there is nothing to clear, and re-counts when the folder is repointed.

Clearing asks first, naming the folder and how many files. Nothing is lost that a read will not fetch again: each tab goes back to the sheet the next time something asks for it, so this costs reads rather than data — which the confirmation says.

Only files named the way this service names them (`<spreadsheetId>_<sheet>.json`) are touched, because the folder is meant to be shared with the PHP service and with whatever else is kept beside it. A file that will not delete is reported by name rather than passed over quietly.

### The Sheets panel joins the picture
The panel predates the resolver and was fetching the API directly with its own network stack, which meant two things nobody could see: its reads did not appear in the strain meter, and — because it polls, as often as every ten seconds — it was quietly the most regular reader in the client while showing as nothing at all.

Both of its calls now declare themselves, so the meter counts them like any other read.

More usefully, a poll now **warms the cache**. The call to Google was already paid for, so the rows are reshaped the way the cache holds them and written back on the way past. A panel left open on a tab keeps that tab warm for the templates and the inspector for free, and the warmer stops asking for what the panel is already fetching.

### Expected result, and one declaration instead of two
A template that reads a sheet says so, in the form the templates already carry:

```js
window.sheetConnection = { "tab": "LINEUP", "key": "homelineup" };
```

`tab` is the sheet tab; `key` names the template's own data field whose value picks the row. That value is an **index into the rows**, not a column to match on, because `functions.js` resolves it as `data[key]` — the client resolves it exactly the same way, or it would answer confidently with the wrong row.

Below the key/value table, any template that declares a connection gets an **expected result** box: headed `TAB → key`, showing how many rows came back and the resolved row column by column, with a **Refresh** that re-reads the tab on demand. `row = 4` is not an answer until you can see who row 4 is. It re-resolves as the key is typed — no read, it already holds the tab — and only goes back to the sheet when Refresh is pressed. A template that declares nothing gets no box rather than an empty one, and that silence is meaningful: the connector-driven templates have no sheet at all.

**The earlier declaration is gone.** `debugDataTab` / `debugDataKey` / `debugDataMap` described a different architecture — one where the client resolved a row and filled the template's fields, which is why bound values were read-only — and no template ever carried it. With it go the sheet row picker, the Resolve and Data buttons, the read-only field marking, the row dialog, and the `<sheetrow>` / `<sheetresolvedat>` item properties. One declaration, the one that is actually deployed, shared with what `preview.html` already reads.

### Where the box's rows came from, and how old they are
The box was already filled from the cache — `fetchRows` reads the cache before it spends anything on the API — but silently, so a copy read a second ago and one left over from last week looked identical. Both facts are now on screen beside the row count:

- **live** — straight from the sheet
- **cache · 4m old** — served from the cache, with the age of that copy
- **proxy** — read through the keyless proxy
- **cache · age unknown** — a cache that does not say when it stored what it served

Grey under an hour, amber past one, red past a day: a cached copy is the normal case and not a problem in itself, so the colour follows the **age** rather than the source. A day-old row may be describing last week's match.

For the client to know the age, the cache has to say. The client's own service now sends both `Last-Modified` and an ISO `X-Sheet-Cached-At` on every cache read, taken from the file it is serving. The PHP service sends neither, and that reads as *age unknown* rather than as a guess.

A memory hit reports the age of the underlying copy rather than the age of our copy of it, so glancing twice does not make stale rows look fresh.

### Simple Mode first in the inspector
The **Simple Mode** section now sits at the top, above Output. It is the section reached for on every item while building a button surface, where the rest are reached for when something specific needs changing. Still collapsed by default, and the toggle still sticks for the session.

Under the hood the section is still declared last, so the hundred and twenty places in the inspector that name a section by its declared index keep meaning what they say. A single helper resolves declaration order to display order — renumbering them by hand is how one missed line ends up quietly hiding the wrong section.

### Undo works in Simple Mode
Moving, removing and resizing a button could not be taken back, while the rundown those buttons live in could. Every grid edit now goes on the rundown's own undo stack, reachable with **Ctrl+Z** from Simple Mode:

- Move a button — *Move Simple Mode Button*
- Remove one, from the move bar or the right-click menu — *Remove From Simple Mode*
- Change its width or height — *Change Button Size*
- Change its label size or icon — *Change Label Size*, *Set Button Icon*

A grid edit is an edit to the rundown, so it belongs on the same stack rather than a private one: the snapshot the rundown already takes carries every Simple Mode property, because they are persisted with the item. Undo restores them and the grid redraws itself, which is what the structure-change notification added in build 128 was for.

A move captures the positions of the *other* buttons too. Placing one is what fixes everything else in place, so undoing it has to put those back as well or the surface would come back subtly rearranged.

The dropdown group's current selection is deliberately not undoable — it is an operational choice like selecting an item, not an edit to the surface.

### NDI tiles come back on their sources
The panel already carried tile assignments across a layout change: it snapshots what each viewer is showing, rebuilds, and puts them back. That snapshot is taken from the live viewers, so at startup there is nothing to take it from — and although every change was written to `NdiOutputConfig`, nothing ever read it back. The grid returned in the right shape with every tile empty.

It is read now, and the saved set stands in for the snapshot when there are no viewers to take one from.

Discovery is the awkward part: it runs well after the panel is built, so a saved name almost never matches anything on the first attempt. Those names are held and applied as sources appear — `NdiManager::sourcesChanged` had no listener until now — and dropped once satisfied. A tile the operator has already filled by hand is left alone.

**Settings → NDI → Reconnect NDI sources on startup** turns it off. Reconnecting on launch is a decision about the network rather than about this window, so it is a switch rather than an assumption.

### Fixed: the inspector handed every section the wrong widget
Moving Simple Mode to the top of the inspector in build 140 introduced a helper that maps a section's declared index onto its display row. The helper assumed Simple Mode already occupied row 0 — but it was inserted at the *end* of the constructor, long after all forty-one sections had been built through that helper.

So during construction every section was handed its neighbour's widget, and the last one was handed nothing at all. On screen the section headers stacked at the top with their contents below them.

Simple Mode is now inserted before the first use of the helper, which is what makes its assumption true. Present in 140 through 142.

### One budget per API key
Each project reads with its own key, and Google's per-minute budget belongs to the key rather than to the spreadsheet — so two projects on separate keys are two budgets, and adding their reads together said "60/60" when neither was half spent.

Strain now groups by key. The meter shows the key **closest to its own limit** and names the project it belongs to, because "48/60" is only an answer once you know whose sixty it is. A sheet whose project cannot be resolved is counted on its own rather than folded into somebody else's budget.

The key itself is never published. `GET /strain` reports a `keyId` — six hex characters of a digest — which is enough to group sheets that share a budget and useless to anyone who does not already hold the key. Each sheet entry also carries its `project` name.

### Editing a project's API key
**Settings → Sheets → Template Projects** now shows each project's key beside its cache checkbox, and writes it into that project's `project.js` as you type. Only the value between the quotes is replaced; the declaration keyword, spacing and any comment around it are left as they were.

As you type means as you type: a half-typed key is a half-typed key on disk, and a template loading mid-edit reads what is there. If the file refuses the write the field is outlined and the reason goes to the status bar, rather than the field quietly looking saved.

### A meter per key
The Performance panel now draws one Sheets row per API key instead of one overall, since that is what the budget belongs to. Each row carries the project name, its own meter against its own sixty, and its own colour.

Busiest key first, so the one nearest its limit is the one at the top. A row is created when its key is first seen and kept afterwards — a project that falls quiet shows zero rather than vanishing, because a panel that reshuffles itself every time something pauses is harder to read at a glance than one with a quiet row in it.

A spreadsheet no discovered project claims still gets its own row, labelled with the key digest, rather than being folded into somebody else's budget.

`GET /strain` already carries `project` and `keyId` per sheet, so an outside collector can group the same way.

### The expected-result box reads the declaration the templates actually carry
The box showed nothing for any template, and the reason was in the parser, not the data. All thirty-eight templates declare their sheet like this:

```js
window.sheetConnection = { "tab": "LINEUP", "homelineup": "12", "awaylineup": "12" };
```

`tab` is the tab; every other property names one of the template's own fields whose value picks a place in the sheet, and the number is **how many lines are read from there**, header line included. The calendar takes six, a lineup side twelve. The client was looking for a `"key"` property that none of them has, found nothing, and hid the box — silently.

It now reads every field and its line count, accepts the documented `"key": "row"` form as one line, and shows **the whole block**, line by line. A block that comes back short is flagged in amber — `homelineup = 1 · 11 of 12 lines` — because eleven names where twelve were asked for is a set the sheet has not finished, and that is worth seeing before air. A field the operator has not set is said so; one out of range is said so in red. The raw `f0` stands in for a named field, as the doc allows.

Two things stop it going quiet again. A declaration that exists but has no `tab` is **shown as broken** rather than hidden. And **Refresh re-reads the declaration** as well as the rows, so a template corrected while the client is running does not need a restart to be believed.

One honest limit, stated in the heading's tooltip: the client cannot run template code, so it never calls a template's `getNumberForRow()`; it always counts from the field's value as a row index. For a template whose set id is not its row number the block may start elsewhere than the preview stand shows. The stand stays the authority for those.

### The box places a block the way the template does
Build 145 read the declaration correctly and then placed every block the same way — counting from the field's value as a row index — with a note that this could be wrong for templates that place sets by their own arithmetic. That note has been retired. Every template in both packs places a value one of three ways, and each is chosen from the declaration alone, so nothing has to run:

- **One line, no `sets`** — the row whose `ID` column equals the value, else the value as a 1-based position. This is the templates' own `findRow()`, and it is what all fourteen single-line templates do. `row = 1` is the row with ID 1, not the second row.
- **Several lines, no `sets`** — base row `(value − 1) × lines`. This is `getNumberForRow()`: calendar and results at 6, standings at 21. The stride was checked against each template's `ROWS_PER_SET` in both packs.
- **`sets` declared** — the value-th run of member rows, the row above the run being its header. This is `findTeams()`, which the lineups use, and it is the one case a count cannot express: the sets are only as long as their runs, and the lineup tab is found by looking, not by multiplying.

`sets` is a new declaration keyword naming the member-row test — `"NUMBER:digit"` for the lineup rule, `"COLUMN"` for a filled cell — and the heading's tooltip now says which rule is in use. The only templates that need it are the two `lineups_column.html`; the doc on the Desktop carries the exact line. Without it the client falls back to the stride rule for them and says so.

### Fixed: the expected-result box was never built
Since build 138 the box under the key/value table had been declared, wired and documented — and never constructed. Its builder asked the table's parent widget for its layout and cast the result to a `QVBoxLayout`. The table sits in `verticalLayoutData`, which *is* a `QVBoxLayout`, but nested inside the section's grid; the parent widget's layout is the grid, the cast failed, and the builder returned before creating anything. Every later feature on the box — blocks, staleness, the placement families — was correct code attached to a widget that did not exist.

The nested layout is generated by name, so it is now taken by name. Eight builds of "does not give me the values back" came down to one cast.

Also gone: a stray **"Sheet"** label left behind when the earlier binding row was removed. It was created with the section as its parent and never placed in a layout, so it painted at the section's origin.

### The expected-result box: sheet order, fallback keys, and where things sit
Four changes now that the box exists:

- **Columns in the sheet's order.** `SheetRow` is a `QMap`, which sorts its keys, so the box showed ID, QUESTION, REFERENCE where the sheet says ID, REFERENCE, QUESTION. The header order now travels with the rows from wherever they were read — the API's header row, or the first object's key order read off the cache text, since `QJsonObject` sorts too.
- **Fallback keys by position.** The doc says the raw `f0` stands in for the named field, and the box only ever looked at `f0`. The templates read them by position — lineups take `f0` as home and `f1` as away — so the *n*th declared field now falls back to `f(n−1)`.
- **Update and Import Fields sit between the table and the result**, where they act on the table they follow.
- **The option rows moved below the result.** Use stored data, uppercase, trigger on next, send as JSON and newline behaviour are set once per template and left alone; the table and its result are what an operator works in. Auto-play and Auto-loop stay last.

### The result answers a key the moment it is added
Adding a key through the **+** dialog inserts a finished row, so the table's model reports `rowsInserted` and never `dataChanged` — and the result box was only listening for the latter. A freshly added `row` key went unanswered until the item was reselected. Insert, remove and reset now re-resolve the box as an edit does, and the tree's own `itemChanged` is listened to as well, so an inline edit committed through the value delegate is caught even where the model signal is coalesced.

The per-block header line is now shown only when it says something the status line does not: a set of several lines, a set that came back short, or a failure. A single line that resolved cleanly no longer spends a row repeating `row = 1`.

### Template Settings, a section of its own
The option rows — use stored data, uppercase, trigger on next, send as JSON, newline behaviour, auto-play, auto-loop — are set once per template and then left alone. They now live in their own inspector section, **Template Settings**, directly under Template and **collapsed by default**, like Embedded Transform and Simple Mode. The Template section keeps what an operator works in: the key/value table, Update and Import Fields, and the expected result.

Nothing about the controls changed. They are still owned and wired by the Template widget; it lays them out in a panel it hands to the inspector, which mounts the panel as the section. Shown and hidden together with Template, so a non-template item shows neither.

### No more dead space in the Template section
The gaps above and below the result box were the section being taller than its content. An inspector row keeps the height it was first given, and the grid inside spreads any excess between its rows — so as the table shrank to fit its keys and the option rows moved out, the slack showed up as empty bands.

The Template section now raises `contentChanged` whenever its height changes — the table resized, the result box shown, hidden or re-rendered — and the inspector re-reads its size hint on the next turn of the loop, the same arrangement the Invoke section already had. The result box is pinned to a fixed vertical policy so it cannot absorb slack, and whatever remains lands in an empty stretch row at the very bottom rather than between rows. The Template Settings row is sized from its panel the same way.

### The last of the dead space
The Template section's `.ui` gave it a minimum height of 480 px with a `MinimumExpanding` policy — fine when the table was a fixed 200 px block and every option row lived inside, wrong once the table shrinks to its keys and the options have a section of their own. The section had to be at least 480 px tall, and the grid inside had to put the difference somewhere.

Where it put it was instructive. The result box carried a `Fixed` vertical policy, which only stops a layout *asking* a widget to grow; when a cell is forced taller regardless, the widget is still stretched into it, and the slack landed in the box's header row — a status line and a button centred in eighty pixels. The floor is gone from the `.ui`, so the section is now exactly as tall as its content and there is nothing to distribute.

Three belts against it coming back: the box's layout is pinned with `SetFixedSize`, so the widget itself can never exceed its content; it is top-aligned in its cell; and the result tree's height is counted from the rows actually added, which removes the empty line that appeared under a single-line block once its header became lazy.

### The result box is full width again
`SetFixedSize` pins both dimensions to the size hint, so build 152 left the box exactly as wide as its longest value. The constraint is gone; the box expands to the row, and its **height** is pinned by hand at the same moments its content changes — shown, hidden, rendered, or a tab-only read — which is the half of `SetFixedSize` that was wanted.

### Pushing template packs from a dev machine
A small tool, **CasparCG Template Push**, built beside the client. It holds a folder of packs, a list of clients, and a button. **Compare** asks each client what it has and reports what would change without writing anything; **Push** sends only the files that differ.

The receiving half is two endpoints on the HTTP server the client already runs for the sheet cache, so there is no second service to start:

```
GET /templates              the packs on that client
GET /templates/<PACK>       every file with a digest, for comparing
PUT /templates/<PACK>/<path>   install one file
```

**It is off until switched on, and every request carries a token.** A template is HTML that CasparCG executes, so an open install endpoint on a playout machine is a way to run code on it. **Settings → Templates** has the switch, a Generate button for the token, and the folder to install into — left empty, that is the template path of the first device that has one. An unset token never matches, so turning the feature on without setting one leaves the endpoint shut rather than open.

**`project.js` and `extensions.json` are never written by a push.** The client itself edits the first (the API key and the `local` flag) and the Sheets panel writes the second, so a push that replaced them would quietly undo operator settings. The rule is enforced on the client, not just avoided by the pusher.

Paths are taken apart segment by segment and the result checked against the folder it must sit under, so nothing escapes a pack. Files are written whole or not at all: a template half-replaced while CasparCG has it open is worse than one that was not updated.

### File-level review before anything is written
Push is now two steps and always in that order. **Compare** reads every ticked pack on every ticked client and lists each file with what it found; **Push ticked** sends the ones still ticked. Nothing is written until the list has been seen, which is the right default when the far end may be on air.

Unchanged files were never being sent — both halves compared by digest from the start — but there was no way to see that. They are now listed too, dimmed and unticked, so the list is the evidence rather than a promise. New is green, changed is amber, and either can be unticked to hold it back; an unchanged one can be ticked to force it.

A row says what happened to it after a push, and a sent file unticks itself so a second press cannot send it twice. **Tick all** and **Tick none** are there for a big pack.

The templates-folder tooltip now says what it wants: the folder that *holds* the packs, not a pack itself. Pointing it at `...\templates\SEVILLE` would have read `webcg` and `font` as packs — and now the file list would show that before anything was written.

### Push across networks: identify, deadlines, and keeping probes out
Groundwork for a pusher that is not on the same network as the client it is pushing to.

**Identify** asks each ticked client who it is — machine name, OS, where its packs live, how many it has — and answers the question a push should not be the first to ask: can I reach it, and is my token right. It writes nothing.

**Every request now has a deadline** of twenty seconds. On a local network that never fires. Across the internet it is the difference between a slow push and one that has silently died with the queue behind it.

**Repeated wrong tokens from one address are refused outright** for five minutes, because a wrong token is the shape a probe takes and an endpoint that can be reached from the internet will be probed. One correct token clears the count, so an operator who mistyped it four times and then got it right is not treated as an attack. The pusher names that refusal, along with a switched-off endpoint and a bad token, rather than reporting a transport error to decipher.

### A relay, so the venue opens nothing
Pushing straight at a client works on one network and is the better option there. Across the internet it asks a playout machine to accept an inbound connection on an endpoint that writes HTML CasparCG will run, and that is not a port anyone should open at a venue.

So the direction is turned around. `tools/php/relay/relay.php` is a single file that drops on any PHP host from 7.4 up. The dev machine uploads a pack to it; each client asks it what is there and fetches what it does not already have. Both ends make outbound connections only, and neither has to know where the other is.

```
  dev machine  --upload-->   relay.php   <--poll & fetch--  client
                             (your host)                    client
```

**Two tokens, deliberately not the same one.** The dev machine holds the upload token; the clients hold the download token. A client that is stolen reads only what it was already going to install, and cannot put a template on the relay for the other clients to pick up.

**The pusher treats a relay as one more row.** Anything typed into Host : Port with a `://` in it is a relay rather than a client, so the table, Identify, Compare and Push all work unchanged and a relay and a direct client can be pushed to in the same pass. Identify says which relay answered and whether that token can actually upload, which is how the download token being pasted in the wrong box gets caught.

**Settings -> Templates -> Pull Packs From A Relay** is the receiving half. An address, the download token, how often to check, and optionally the packs this client owns so one relay can carry every venue while each client takes only its own. **Test** reaches the relay and writes nothing; **Check now** polls immediately. A client also checks a few seconds after it starts, because a machine that was switched off is the one most likely to be behind.

**A pull never deletes.** A file removed from the relay stays on every client that already has it. Taking a template off a machine that may be on air is not a decision worth making from the other side of the internet.

**The bytes are checked against what the manifest promised.** A client hashes what it fetched and refuses to install it if the digest does not match, so a body that changed in transit is never written where CasparCG would run it. `project.js` and `extensions.json` are refused by the relay *and* by the client, and paths are checked at both ends, so neither end depends on the other being careful.

**Put the relay behind HTTPS.** The tokens travel in a header and the templates travel as bytes. That is the one part the PHP file cannot do for itself, and `tools/php/relay/README.md` says so in the install steps.

### Windows device names are refused as filenames
`con.html`, `nul`, `lpt1.js` and the rest of the reserved names are device names on Windows with or without an extension, so writing one opens a console or a port instead of a file. Both the relay and the client's installer now refuse them by name, rather than leaving a confusing write failure to be discovered on a playout machine.

### Retrying the failures that are worth retrying
Over the internet a dropped connection is the ordinary case, not the interesting one. A single blip used to fail a file outright: the pusher moved to the next one, and a client waited out the whole poll interval before trying again.

Both ends now try a file three times, backing off two seconds and then four. **Only failures that could plausibly succeed next time are retried** - a connection that went away, or a 5xx from a host under load. A 401, 403, 409 or a throttle is an answer and will be the same answer next time, so retrying one would only waste the operator's time and hammer the far end. The log says which file is being retried, why, and which attempt it is on.

The client retries its manifest read too, because the next poll may be a quarter of an hour away and a blip there costs the whole interval.

### The relay has a light in the Server Status panel
Whether templates are arriving was only visible by opening Settings, which is not somewhere anyone goes mid-show. The relay now has a row next to the sheet cache, the same shape and the same reason: is this working right now, and can I do something about it from here.

Green with how long ago it last checked, amber while it is checking, red if the last check failed, and grey when it has not run yet - grey rather than red on startup, because nothing has gone wrong. The tooltip carries the address and what the last check actually did. A **Check** button polls immediately. The row is hidden entirely on a client that does not pull.

### The upload leg is checked too
A client already hashed what it fetched from the relay and refused to install anything that was not what the manifest promised. The other leg had no such check: whatever arrived at the relay, or at a client over a direct push, was written.

The pusher now sends the digest of what it read off disk, and **both a relay and a client refuse a body that does not match it**, with a 422 and nothing written. An existing file is left exactly as it was rather than replaced by something that changed on the way. The header is optional, so an older sender still works, but the current one always sends it.

### Files that exist only at the far end are visible now
Neither a push nor a pull deletes anything, which is the right default when the far end may be on air. The cost is drift: rename `calendar.html` to `schedule.html` and every client keeps the old one forever, and the relay keeps serving it.

Compare now lists the other direction too. A file the far end has that the pack no longer does shows as **only there**, in its own colour, and the log says how many there are and what they mean. It is information first: nothing acts on those rows by itself.

**Clear** takes ticked "only there" files off a **relay**, and asks before it does. Clients are never touched by it - they have no delete endpoint on purpose, and a relay's own remove leaves whatever a client already installed exactly where it is. Ticking an "only there" row never sends anything either: Push skips them entirely, so the one checkbox cannot mean two things at once.

### Templates from a private GitHub repository
A second way to reach clients on a network you do not control, and for most people the easier one. It costs nothing to run, does the authentication and the HTTPS for you, and keeps the history of every template you have shipped as a side effect. A bad template can be reverted.

Write `github:owner/repo` where a relay address would go, on a client and in the push tool alike. Add `@branch` for anything other than the default. Each folder at the root of the repository is one pack; root files and dot folders are ignored.

**One request lists the whole repository with a digest per file.** Those digests are Git blob hashes, so a client hashes its own files the same way and fetches only what differs. A pack that has not changed costs a single request for the whole estate. Each file is then fetched **by its digest rather than its path**, so a branch that moves mid-poll cannot hand a client a different file than the one it was told about, and the bytes are hashed again on arrival.

**On the dev machine you may not need the tool at all.** Clone, copy the pack in, commit, push, and every client picks it up on its next poll. The push tool is there if you want the same review-before-you-send flow: Compare lists what differs, Push commits the ticked files one at a time with a message naming each, and Clear removes leftovers as commits, so nothing is ever really lost.

Clients, relays and repositories sit in the same table and can be pushed to in one pass. Identify names the repository, its default branch, and says loudly if it is **public**, because templates in a public repository are readable by anyone.

Tokens are fine-grained and scoped to the one repository: read-only on every client, read and write only in the push tool. A venue machine that goes missing cannot then change what the rest of the estate installs. `tools/php/relay/GITHUB.md` has the setup.

A repository too large for a single tree listing is refused rather than guessed at, because a truncated listing looks exactly like a repository missing files and would be reported as "up to date" while being wrong.

### The relay knows which clients have caught up
Uploading to a relay was uploading into a void: you heard that the relay took the file, and never learned whether the venue actually pulled it. Before a show that is the only question worth asking.

Clients now check in after each poll, reporting their machine name and the version they have of each pack they follow. `?action=clients` answers with the estate, each machine marked current or behind and named per pack. A client's own token cannot ask that question - it reports about itself and nothing more - and a hostile machine name cannot escape the folder it is written into.

That endpoint shipped in build 160 with nothing calling it on either side. Both ends exist now.

**A client reports after every poll**, naming each pack it follows and the version it reached. A pack that had a file fail is left out of the report rather than claimed: being absent is honest, being listed as current would not be. Nothing about the check-in is retried and nothing is said when it works, because bookkeeping for somebody else's benefit must never be the reason a poll looks failed.

**Identify now shows the estate.** Point it at a relay and, under the relay's own line, every machine that has checked in with when it last did and which packs it is behind on. Naming the pack matters: whether a stale MARSEILLE is a problem depends on tonight's show.

It only reads that list when the token can upload, so a dev machine holding the wrong token is told that rather than shown an empty estate.

**The GitHub route deliberately has no equivalent.** A report back would mean giving every venue machine write access to the templates every other machine installs, which is a bad trade for a status line. `tools/php/relay/GITHUB.md` says so where somebody choosing between the two will read it.

### Fixed: the client would not have compiled
`RelayClient.h` declared a method taking a `QNetworkRequest&` while only forward-declaring `QNetworkAccessManager`. Six errors, and the first thing a build of 154 through 161 would have hit. It is one line, and it had been sitting there since the GitHub work landed.

### A syntax check, so a build break is found before the build
`tools/syntax-check.py` parses and type-checks changed files without building anything: no object files, nothing written to the build folder, no linking. It is not a build and does not replace one.

```
python tools/syntax-check.py                 files changed since the last commit
python tools/syntax-check.py a.cpp b.cpp     just these
python tools/syntax-check.py --all-mine      everything changed on this branch
```

It runs uic over the .ui files and moc over every `Q_OBJECT` header the named sources need, and compiles the moc output too, which is where a signal with a type that does not exist shows up. Visual Studio, the Qt kit and the dependencies the build fetches for itself are all found by looking rather than by being told, so a version bump does not turn every check into a complaint about a missing header.

It will not catch anything that only fails at link time, such as a slot declared and never defined.

It does now. It reads each header for members declared and never given a body anywhere, which is the classic link error: the compiler is happy, moc connects the slot by name, and the link fails. Tuned against the real tree until it reported nothing on code that already links, then checked that it still catches a member deliberately left undefined.

### The relay can check its own deployment
`?action=selftest`, with the upload token. It asks the questions whose answers are silent when they are wrong.

- a token still on the shipped default, or both tokens the same, which collapses the read/write split
- storage sitting under the web root, which on nginx or IIS means every template is downloadable without a token, because the `.htaccess` beside it only binds Apache
- plain HTTP, where the token and the templates cross the network readable
- an upload limit smaller than the one the relay advertises
- errors that would be printed into responses

It answers `200` when nothing is wrong and `500` when something is, so it can go in a monitor.

### Two real faults it found immediately
**PHP's `post_max_size` is 8 MB by default, under the 32 MB the relay advertised.** A body over that limit does not arrive short, it arrives empty, and the relay would have written an empty file over a working template and reported success. Uploads now compare what arrived against the declared `Content-Length` and refuse a body that did not come whole, naming `post_max_size` as the cause. `ping` reports the limit that actually applies rather than the one in the source.

**A PHP warning printed in front of a JSON answer breaks every client.** On a host with `display_errors` on, one deprecation notice is enough, and the symptom gives no hint of the cause. The relay now turns display errors off for itself and discards anything that reached the output buffer before it answered, including on the raw file download where a warning would have corrupted the bytes.

That is not the whole fix: some warnings are emitted at request startup, before any code in the file runs. A `.user.ini` and an `.htaccess` now ship beside `relay.php` to cover that, and **they have to be deployed with it** - they are dotfiles, so check your upload tool is not hiding them. The self-test reports it as a problem if they were not.

### A venue can now say why it is stuck
A client that falls behind was a phone call: nobody can open the log on a machine at someone else's venue, and "behind on SEVILLE" does not say whether the disk is full, the token is wrong, or a file will not write.

The check-in now carries what the last poll actually did, and Identify prints it beside the machine that is behind. A client that is current is not made to repeat itself.

**A client reporting failures is never shown as current.** One that could install nothing reports no packs at all, so judging by the pack list alone called it up to date. It reads **FAILING** now, on both ends, and the reason comes with it. The reported text is capped, like everything else a client can send.

### Measured: the network timeouts are inactivity timeouts
Both halves set a transfer timeout, and it mattered whether that is a deadline or a gap. If it were a deadline, a large template on a slow venue link would be killed while it was transferring perfectly well, and every retry would do the same.

Measured against Qt 6.5.3 rather than assumed, because the documentation does not say. A transfer delivering a byte every two seconds for eighteen seconds completed under a five second timeout. A transfer that stopped delivering was cut at 5.0 seconds.

So it is a gap, the current values are right, and neither needs raising for a big file. Both are now commented to say so, because raising them would only mean waiting longer to notice a dead connection.

### The path rules are tested now, not argued about
Everything that reaches a client - a direct push, a relay, a GitHub repository - ends at the same function, and that function writes HTML CasparCG will execute. If a path could escape its pack, anyone who reached any of those routes could write anywhere the client can write. Until now that was a careful reading of the code rather than a fact.

`tools/test-paths.cpp` builds and runs against the real `TemplateInstaller`, with the three database calls stubbed because the rules under test never touch it. **60 checks, all passing.** Among them:

- parent traversal, plain and after a segment, forward slash and backslash
- absolute paths, drive letters, drive-relative paths, UNC paths
- NTFS alternate data streams, `a.html:hidden.exe` and `a.html::$DATA`, which hide a second file behind the first
- Windows device names with any extension, while `console.html` still installs normally
- trailing dots and spaces, which Windows strips, so two paths become one file
- embedded nulls, newlines, tabs, and a right-to-left override that makes a filename read backwards
- both protected files in every capitalisation, and near misses like `project.json` that must not be caught
- Git blob digests against values git itself produces, and that two files of the same length do not share one

**It was checked against a regression, not only against success.** Removing the device-name rule produced six failures; removing the backslash handling produced two. A suite that only ever passes proves nothing.

That second one corrected a misunderstanding of my own. The backslash traversal cases had been passing for the wrong reason - the character allowlist rejects a backslash whatever else happens - so they were not testing the normalisation at all. The rule is what lets `css\site.css` install to the right place; it is not what stops `..\evil.html`. Two cases were added that actually exercise it.

### Hardened: the second line of defence did not cover pack names
`installFile` checks the finished path against the folder it must sit under, described in its own comment as being there because the rules "should" have made an escape impossible and should is not a guarantee. Testing it showed the backstop was narrower than that.

It compared the destination against the **pack** folder, and the pack folder is built from the pack name. A pack name that climbed out of the templates folder took the prefix with it, so the check compared an escaped path against an escaped prefix and agreed with itself.

This was never reachable: the pack-name rule refuses those names, and that rule is tested. But a backstop that only works while the thing it backs up is working is not a backstop. It now compares against the templates root as well.

**Measured both ways.** With the pack-name rule switched off, the old code let two files land outside the templates root entirely. With the same rule switched off and the new check in place, nothing escapes at all.

### installFile is tested end to end
`tools/test-install.cpp` runs the real function against a real folder, because between the rules and the disk sit a path join, a `cleanPath`, a prefix check and a `QSaveFile`, and any of those could undo the answer the rules gave. **30 checks.**

It installs plain, nested and Windows-style paths and reads the bytes back; replaces a file and confirms none of the old content survives; refuses traversal in the path and in the pack name, absolute paths, drive letters, device names and data streams; refuses both protected files in any capitalisation while letting a nested `webcg/project.js` through as ordinary template code; accepts a matching digest, refuses a wrong one, and confirms a refused write leaves the existing file untouched.

Then it asks the question that actually matters. It sweeps the whole sandbox and asserts that **nothing landed outside the templates root**, and that the pack holds exactly the files it should and no others. That assertion, not the return codes, is what found the gap above.

### The digest map and the throttle are tested too
Two more things the whole system leans on, neither of which had ever been run.

**The digest map is what every GitHub comparison is made against.** A client lists the repository, hashes its own files the same way, and fetches what differs. If the keys did not look exactly like the paths in a tree, nothing would ever compare equal and every client would re-download every file on every poll, forever, with no error to show for it. On Windows that is a plausible way to be wrong, so the keys are now asserted to use forward slashes, at every depth, with the git-style and plain digests each checked against the value they claim to be.

**The throttle is what stops an install endpoint being guessed at.** Blocking after five wrong tokens is the obvious property. The one that matters more is that it blocks the address that got them wrong and nobody else: keyed on the wrong thing, a single probe would lock every venue out of its own updates. Both are tested, along with a correct token clearing the count rather than the count carrying over.

**Both were checked by breaking them.** Native separators in the digest keys produced five failures. Pointing the throttle at one shared bucket instead of one per address produced three, the isolation check among them.

That is 111 assertions across the two suites now, all passing.

### The HTTP parser is driven over a real socket now
The sheet cache server is hand-rolled HTTP on a `QTcpServer`, and it is the one part of this that listens. Whatever arrives on that port arrives as bytes off a network, from something that may not be a client at all, and every request is taken apart by code written here rather than by a web server somebody else maintains. It was the last piece with no test at all.

`tools/test-server.cpp` starts the real server on a spare port, points the installer at a temporary folder, and connects real sockets to it. **25 checks.**

The ordinary path first, including a template installed over TCP and verified on disk, which is the whole direct-push route in one assertion. Then the token: wrong, missing, and a header name in the wrong case, because HTTP header names are case-insensitive and a client that sends one in lower case is not wrong.

Then rubbish. An empty request, a request line with no target, one with no HTTP version, a header with no colon, binary noise, a negative content length, a length of 999999999, a length of the word banana, and a repeated token header. Each has to produce an answer or a refusal, and each is followed by a check that **the server is still listening**, because a crash here takes the client with it.

Two behaviours turned out to be worth asserting on their own. A request split across two packets with a real gap between them must be held until the rest arrives rather than acted on half-read. And a body longer than its declared length must be cut to that length, or a sender could append to somebody else's file.

**Both were confirmed by breaking them.** Removing the truncation produced one failure; removing the wait for the rest of a split request produced five, including an ordinary request afterwards.

That is 136 assertions across three suites. Every part of the template route that can be exercised without launching the client now is.

### The pull route runs end to end
This is what the whole exercise was for: a client on one network fetching templates from a host on another, with nothing reaching in to it. Every piece of that had been tested except the piece that does it. `RelayClient` reads a manifest, works out what differs, fetches it, checks the bytes, installs them and reports back, and none of that had ever run.

`tools/test-pull.cpp` starts a real PHP relay on a spare port, seeds it with two packs, points the installer at a temporary folder, and pulls. **17 checks.** It needs PHP; without it the test says so and stops rather than pretending to have passed.

- a first pull installs a template and a nested one, with the bytes compared
- the pack this client does not follow is left where it is, which is what lets one relay carry every venue
- a second pull fetches nothing and says it is up to date
- a file changed at the relay is fetched again, and the new bytes replace the old
- the check-in reached the relay, named only the pack this client holds, and reads as current with nothing failed
- a wrong token is reported as a token problem rather than as a transport error
- a relay that has stopped ends the poll instead of hanging, does not claim to be up to date, and leaves everything already installed exactly where it is

**Confirmed by breaking it.** Ignoring the pack filter cost two checks, including the one that says a venue does not take another venue's packs. Never recognising a file as unchanged cost the check that a second poll is quiet, which is the difference between a client that costs one request an hour and one that re-downloads everything forever.

That is 153 assertions across four suites. The route this was all built for now has a test that runs it.

### GitHub Enterprise Server, and the test it made possible
A self-hosted GitHub answers the same API at its own address, usually `https://github.example.com/api/v3`. The client addressed `api.github.com` directly, so anyone on one could not reach their own repositories at all.

The client takes a database setting, `RelayGitHubApi`. There is no field for it in Settings on purpose: almost nobody needs one, and empty means github.com. The push tool takes the whole thing in the address instead, `github:https://github.example.com/api/v3/owner/repo`.

That also removed the reason the GitHub route had no test. It could only ever be checked against the live API for the shape of its answers; the logic that reads a tree, works out which pack a path belongs to, compares Git blob hashes and fetches by digest had never executed.

`tools/test-github.cpp` runs it against `tools/mock-github.php`, which answers the three calls a client makes in the shapes github.com actually uses, including the directory entries a real tree carries and the token and user-agent rules it enforces. **23 checks**: a first pull with the bytes compared, a pack this client does not follow left alone, a second pull that fetches nothing, a changed file fetched again, a truncated tree refused rather than guessed at, a refused token named as one, and an unreachable API that ends the poll without claiming to be up to date or disturbing what is installed.

**One of those checks was worthless until it was tested.** The assertion that a repository's own `.github` is not installed as a pack passed with the rule that prevents it switched off, because the pack filter was keeping it out anyway. A section that follows every pack was added, and only then did removing the rule produce a failure. Refusing a truncated tree cost two checks when switched off, one of them the client reporting itself up to date while being wrong.

That is 176 assertions across five suites.

### How an address is read, and every URL built from one
The push tool was the last part with no test at all. One text field decides whether a push goes to a client on the next rack, a relay on the internet, or a Git repository, and the three are told apart by how the address is written. Misread it and a push goes somewhere it was not meant to, carrying a token in a header the far end was not expecting.

`tools/test-target.cpp` runs that. **53 checks**, no network and no files.

- `host:port` is a client, a missing port means 3000, and every endpoint on it is built from that
- an address with a scheme is a relay, so a URL is never split on the colon in `https:` and read as a host of "https"
- a relay URL that already carries a query gets its action added rather than a second question mark that would break it
- `github:owner/repo`, with and without a branch and a trailing slash
- `github:https://github.example.com/api/v3/owner/repo`, where only the last two segments are the repository, with and without a branch after it
- spaces are encoded in a path while the separators are not, on all three kinds
- each kind gets its own authentication and **not** the others': a client's push token never leaves as a bearer token, and a relay's upload token never goes out in a client's header

**Both address rules were checked by breaking them.** Not recognising an Enterprise address cost six checks; not telling a relay from a client cost fourteen.

### One Git hash function instead of two
The push tool links Qt and nothing else of this project, so it carried its own copy of the Git blob hash. Two identical copies today are two copies that can disagree later, and the symptom would be every client deciding every file had changed, on every poll, with nothing to show for it but traffic.

There is one now, in a header both include. It is the same function the tests already check against `git hash-object`.

That is 229 assertions across six suites.

### A push, driven through the buttons
Everything either side of a push had a test and the middle did not. Comparing a pack against a client, listing what would change, sending only the ticked rows, stamping each with the digest of what was read off disk, and the client checking that digest before writing: none of it had ever run together.

`tools/test-push.cpp` runs it the way an operator does. The window is built but never shown, the fields are filled in, and **Compare** and **Push ticked** are clicked. Nothing is invoked behind the interface, so the wiring is under test as much as the code. The receiving end is the real client server on a spare port with its templates in a temporary folder. **20 checks.**

- Compare lists both files as new, and never offers `project.js` at all
- Push puts them on the client with the bytes compared, and the rows say sent
- Compare again lists them as unchanged rather than sending them twice
- an edit on the dev machine shows as changed while the file beside it stays unchanged, and pushing replaces the old bytes
- a wrong token lists nothing rather than guessing, and the client keeps what it already had

**The tool's saved settings are redirected to a temporary file before the window is built**, so running the test never touches the operator's own list of clients.

**Three ways of breaking it, three sets of failures.** Offering protected files cost the check that `project.js` stays put. Never recognising a file as unchanged cost three. Sending a wrong digest cost five, and those five are the interesting ones: the file simply never arrives, because the client refuses to write bytes that are not what the sender said they were. The two halves are genuinely checking each other rather than both assuming.

That is 249 assertions across seven suites. Every part of this now has a test that runs it.

### One command to check the lot
Seven suites and a syntax checker meant eight commands, each taking about a minute, and knowing which of them needed PHP. That is a thing nobody runs.

```
python tools/check-all.py           everything, about four minutes
python tools/check-all.py --fast    no network needed, under a minute
python tools/check-all.py --list    what it would run, and why
```

It type-checks what changed, builds and runs every suite, adds up the assertions and exits non-zero if anything failed, so it can sit in a hook or a task. Results print as each finishes rather than in a lump at the end, because a four-minute run that shows nothing looks like a hang. A suite that needs PHP and cannot find it is reported as **skipped**, never as passed.

`tools/README.md` says what each piece is for, and carries the two habits this work earned:

**Break the thing you are testing and watch the test fail.** Twice here a check passed for a reason that had nothing to do with what it claimed to cover. Once a character rule rejected the input before the rule under test saw it; once a filter was quietly keeping a file out. Both looked fine until the code they were meant to guard was switched off and nothing happened.

**Assert on the result, not the return code.** The check that found the worst problem in this work was not "did that call return 400". It was a sweep of the whole sandbox asking whether any file had landed somewhere it should not have.

### Fixed: the window could end up taller than the screen
Dragging a panel tall stores its height, and that height is applied as a fixed one, which a panel cannot shrink below. Stacked in a column those heights become a floor the whole window cannot go under. There was already a guard setting a maximum size, but in Qt a layout minimum always beats a maximum, so it did nothing: the window was taller than the display and could not be dragged back.

It happened after dragging a panel tall on a large monitor and opening the client on a smaller screen, which is why it seemed to come and go.

Each column is now measured before anything is given out, and if it does not fit, every panel in it is reduced by the same proportion so the relative sizes survive. Nothing is touched when the column already fits, and nothing is touched when the screen height cannot be read. On a 1080p screen a real layout gives up three to four per cent; above about 1200 px nothing is reduced at all.

### The NDI panel had two names for one setting
Everything about the panel is keyed `NDI`, except the header colour overrides, which said `Ndi`. Those two agreed with each other so the feature worked, but under a key nothing else in the panel system would look for. They now match, any colour already chosen is carried across, and a stale height setting left by an older build is cleared out.

### Deciding centrally which machine gets which packs
One relay or repository already carried every project, and each machine took a subset. But that subset was set on the machine, so moving a project between venues meant getting to the venue.

The source now carries the answer, and **Assignments...** in the push tool is a grid for it: machines down the side, packs across the top, a tick where one takes the other. The `*` row is what a machine gets when it is not listed, which is how a shared pack reaches an estate without naming every box in it.

Rows come from three places, because none is complete on its own: machines that have checked in, machines already named in the file, and anything added by hand for a venue that does not exist yet. A machine named but never heard from is greyed, because a typo in a machine name looks exactly like a machine that is switched off.

**Nothing is written until Save**, and Save asks first when a row has nothing ticked, because that means those machines take nothing and it is one tick away from a venue quietly never updating again.

Precedence: a machine set to decide for itself always does, then the source when it names that machine, then the machine's own Packs field. A source that says nothing about a machine cannot change what that machine already does, so turning this on breaks nothing that already works. **Ignore what this machine is assigned** in a client's own settings takes that one machine back out of central control.

### Settings that are not squashed together
The group boxes built in code set four pixels between rows and no margins, so the first row of each started where the title already was and the two crowded each other. All nine now have room under the title and air between rows.

The Templates tab also says where a GitHub token comes from, under the Token field rather than in a tooltip nobody hovers, including that a client wants a read-only one and the push tool a second one with write.

### Somewhere to start
`tools/php/SETUP.md` is a walkthrough from nothing to a template arriving at a venue, for somebody who has not done this before. It picks a route, goes step by step, and every step ends with what you should see, so a step that quietly did not work is found there rather than five steps later. It ends with a table of symptoms and what each usually means.

The README also has a Getting started section for a fresh install: what a server is, where its media and template paths come from, and why the client has to be told the same two folders.

### Two panels that had never been written down
Both have been in the client since the panel system landed, and neither was ever described here. An audit of every commit since the fork against this document found them.

**The Http Log panel** shows what came back. Every HTTP GET and POST item the rundown fires is listed with its method, the address, the status code and the body that came back, and every playout action beside them with its device, channel and layer. When a template does not appear, this is where you find out whether the request went out, what answered, and what it said. It is a panel like any other: add it from the layout settings.

**Timed channel locks.** A locked channel refuses playout, which is what you want while somebody is working on air. A timed lock is the same thing with an end: set a duration and the channel unlocks itself when it runs out, counting down on the button so anyone looking at it can see how long is left. It saves the mistake that matters, which is locking a channel to protect a segment and then leaving it locked into the next one.

Every source touched between builds 154 and 161 now passes it, along with the generated moc for each.

`/templates/info` sits behind the same token as everything else: it says where templates are installed on that machine, which is not something to hand out unauthenticated.

### Where the data comes from
The resolver reads the **local cache service first** — the same one the templates race against — and falls back to the Sheets API when the cache has nothing, which is exactly what a cache miss means there. Any answer it gets from the API is written back to the cache in the shape the templates expect, so a resolve leaves the cache warmer than it found it. The project (spreadsheet id and key) is inferred from the template's own folder, so there is nothing to configure.

---

## Google Sheets Panel

A new **Google Sheets** panel (add it via the layout editor) connects to the same spreadsheets your standalone HTML templates use — and turns sheet data into operator buttons.

### Connection
- Scans every device's template path (and direct subfolders) for `project.js` — the same connection file the templates use (`spreadsheetId` + `apiKey`). Each folder found becomes a selectable project.
- Lists all tabs of the connected spreadsheet; opening a tab shows its actual rows — the operator sees real data (player names, numbers), not the row ids used to reference it.
- Manual refresh plus a selectable auto-refresh interval in the toolbar (10s / 30s / 1m / 2m / 5m / Off, persisted); the status label shows the last fetch time.
- **Show/hide columns per tab** (hamburger → **Columns**): tick the columns you want visible for the selected tab. Each project+tab keeps its own selection, so a wide sheet can show just the few columns the operator needs. Hiding is display-only — `{COLUMN}` placeholders in button data still resolve from hidden columns.

### Field modes from templates (debugDataModes)
Import Fields in the template inspector now also reads an optional `window.debugDataModes = { "f0": "integer", "align": "cycle:left|center|right" }` object from the template HTML — imported rows arrive with their edit mode (integer/decimal/boolean/color/cycle) and cycle values already set, so the operator gets the right controls without configuring each row. See `CLIENT_INTEGRATION.md` in the template project folder for the template-side contract.

### Operator buttons (extensions.json)
- Per-tab button definitions are edited in the panel (hamburger → **Edit Actions...**) and stored in `extensions.json` next to `project.js` — so they travel with the project folder, like everything else.
- **Row buttons** appear next to every data row. `{COLUMN}` placeholders in the label and data resolve per row — e.g. a 🟨 button per player sending `name={NAME},number={NUMBER},card=yellow`. Rows whose placeholders all resolve empty (set headers, spacers) get no buttons.
- **Standalone buttons** render once above the table — e.g. a VAR bar with `toggle` action (play on press, stop on second press, lit while on air).
- Actions: `play`, `stop`, `update`, `toggle`. Buttons fire CG commands directly on the project's device (channel/videolayer per button; templates always use flash layer 1), send data as componentData XML, and report into the Activity panel and playout log.
- The action editor's Template field is a dropdown of the client's template library (still free-typeable), and the panel's size mode is configurable in Settings → Layout → Panel Sizing (resizable by default).
- Toggles are exclusive per channel/layer: pressing a different row's toggle while one is on air **stops the current template first** (out animation plays) instead of overwriting it — press again to play the new one. Plain play/stop buttons on the same layer clear any stale lit toggle state.

---

## Gateways

Three gateway types for routing playback, focus, and commands across the rundown. Each gateway has an **entrance** and one or more **exits**. Place them anywhere in the rundown tree to create jump points.

### AutoPlay Gateway (Teal)
Routes autoplay chains to a different location. When playback reaches the entrance, it jumps to the items after the selected exit and continues the autoplay queue from there.
- Entrance shows exit selection buttons — choose which exit to jump to
- Exit shows a "Return" button for focus navigation back to the entrance
- First movie after exit uses direct PLAY, subsequent items use LOADBG AUTO
- Works across tabs if the exit is in a different rundown pane

### Focus Gateway (Purple)
UI-only navigation — jumps visual focus in the rundown tree without executing any playback commands.
- Entrance jumps focus to the selected exit
- Exit jumps focus back to the entrance
- Supports time-based conditional branching (same as other gateways)
- Works across tabs

### Command Gateway (Orange)
Relays playout commands to items after the selected exit. Supports **time-based conditional branching**: configure a time condition to automatically choose a different exit based on the current clock.
- Entrance evaluates the time condition and relays the command to the item after the matching exit
- Time condition operators: after, before, at or after, at or before, exact time
- If condition is false (or disabled), falls back to the default selected exit
- Works across tabs

### Time Conditions (All Gateways)
All three gateway types support time-based conditional branching on entrance items:
- Enable "time condition" in the inspector to choose a different exit based on the current clock
- Operators: "is after", "is before", "is at or after", "is at or before", "equals"
- Time includes hours, minutes, and seconds (HH:MM:SS)
- Inspector shows which exit is currently active (bold "Then use:" or "Else use:" label)
- Rundown entrance buttons highlight the effective exit in real-time, updating every 30 seconds
- Multi-line inspector layout: "If time at gateway" → operator dropdown → time spinboxes → Then/Else exits

---

## Trigger Banks

Nine configurable trigger banks (B1-B9) for quick item access:
- Assign any rundown item to a bank via the inspector
- Bank badge overlay shows the assignment on items
- Ctrl+1 through Ctrl+9 to trigger the assigned item
- Bank status displayed in the Trigger Banks panel
- All hotkeys are reconfigurable

---

## Linked Clones

Items can be "linked clones" — change a property on one clone and all siblings update automatically:
- Right-click > Create Linked Clone to link items
- Right-click > Unlink Clone to break the link
- Blue link badge on cloned items
- When a group drops to one member, it auto-unlinks
- Cut (Ctrl+X) and paste (Ctrl+V) preserves clone links
- Ctrl+Shift+V pastes copied items as new linked clones of the originals
- Regular copy/paste (Ctrl+C / Ctrl+V) creates independent items
- File save/load preserves links

---

## Preview Panel — Video Playback and Zoom

The Preview panel now supports local video playback and content zoom:

### Video Playback
- When a video item is selected and the server has a **Media path** configured, the preview plays the actual video file locally
- Transport bar at the bottom: play/pause button, seek slider, and time display (M:SS / M:SS)
- Transport bar only appears when a local video file is found — otherwise falls back to the static thumbnail
- Pauses at the first frame on load — click play to start

### Media Path (Per-Device Setting)
- New **Media path** field in the server configuration dialog (alongside the existing Template path)
- Points to the folder where CasparCG media files are stored (local or network path)
- The client resolves CasparCG media names to actual files by scanning for matching filenames with common video extensions (.mov, .mp4, .mxf, .avi, .mkv, etc.)
- Optional — without a media path, the preview works as before (static thumbnails only)

### Content Zoom
- **Double-click** the preview content to zoom in to 150%
- **Double-click again** to return to fit-to-panel view
- When zoomed: **drag to pan** the view, blue "150%" badge in the corner, blue border around the content
- Works for both video playback and still thumbnails

---

## Preview Mode

Two ways to preview items on a separate channel:
- **Hold modifier key** (Shift, Ctrl, or Alt — configurable) while pressing any playout hotkey to redirect to the preview channel
- **Toggle PVW button** in the Server Status panel for persistent preview mode (green when active)
- Affects Play, PlayNow, and Load commands on Movies, Stills, Audio, and Templates
- **Clean override**: Preview channel override is temporary — it does not affect the inspector display, saved rundown files, or subsequent OSC-triggered playback. Manually changing the channel in the inspector clears any lingering preview override

**Settings:** Preview modifier key selector in Hotkeys tab, configurable toggle hotkey (default Ctrl+P). Preview channel is configured per server in the device settings (requires restart).

---

## Autostep Mode

Global toggle that automatically advances selection to the next item after pressing Play (F2) or Play Now:
- **STEP button** in the Server Status panel (dark purple when active, grey when inactive)
- **Configurable hotkey** (default Ctrl+Shift+N) to toggle on/off
- **Purple background highlight** on the autostep item, alongside the normal green selection indicator
- Works on all item types — not limited to groups
- Group-aware stepping: expanded groups step into first child, collapsed groups stay selected
- Show/hide STEP button toggle in Settings > General

Replaces the old per-group AutoStep checkbox which has been removed.

---

## Layout System

### Dynamic Panel Placement
The interface is divided into configurable columns. Each panel widget can be placed in any column via the **Layout Editor** in Settings > Layout:
- Drag panels between columns to rearrange
- Available panels: AudioLevels, Library, Preview, Live, NDI, iNews, StatusBar, Clock, ServerStatus, Activity, TriggerBanks, Inspector
- Up to 4 side panels plus the main rundown area
- All 4 panels always visible in the editor — empty panels are automatically hidden at runtime

### Panel Sizing
Every panel has a **Size Mode** with three mutually exclusive options:
- **Fixed**: Panel uses its natural fixed height
- **Resizable**: Drag handle appears below the panel for manual height adjustment — custom height persists across restarts
- **Expanding**: Panel stretches to fill all remaining vertical space in its column

Change settings instantly via the hamburger menu on each panel (Size Mode submenu), or configure all panels at once in Settings > Layout > Panel Sizing. Changes apply immediately without restart.

Default: Library/Inspector/Activity are Expanding, Preview/Live/NDI are Resizable, all others are Fixed.

### Per-Panel Anchor
Each panel has its own anchor setting (Up or Down) in its hamburger menu. Setting a panel to "Down" inserts stretch above it, pushing it and any panels below it to the bottom of the column. Default is Up for all panels.

### Live Panel Reordering
Panels can be moved via the **Move** submenu in their hamburger menu — no restart needed:
- **Up/Down**: Reorders the panel within its column
- **Left/Right**: Transfers the panel to an adjacent side panel column, skipping the main window area
- Actions are disabled when the move isn't possible (e.g. no panel to the left, already at top of column)

### Panel Span
A panel can span across multiple adjacent side panel columns, never crossing the main window area. The span is incremental — each "Span More" click adds one column, "Span Less" removes one. Direction is automatic: expands right first, then left if right is exhausted.
- **Span**: Start spanning into the next available column (right preferred, then left)
- **Span More**: Expand span by one more column
- **Span Less**: Shrink span by one column
- **Unspan**: Remove all spanning (shown when span is exactly 1 column)
- Non-span widgets stay in their original sub-columns above and below the spanning widget
- Spanned panels support all size modes including Resizable — the drag handle appears below the full-width span widget
- Move Left/Right is disabled while a panel is spanning

### Collapsible Panels
Every panel has a hamburger menu (≡) in its header with collapse/expand, size mode, anchor, and move options. Click collapse to fold a panel down to just the tab bar (25px).

### Library Panel
Expands to fill all available vertical space in its column by default. Filter bar and device filter sit below the media list.

---

## Clock Widget

Dual-timezone clock displayed as two side-by-side or stacked cards with LCD segment-style digits:
- Each card uses QLCDNumber with flat segment rendering and shadow digit outlines (matching the iNews countdown style)
- GMT offset label above each clock (e.g. "GMT+1", "UTC"), updates dynamically for DST — labels can be hidden
- Clock 1 and Clock 2 digit colors and shadow color are configurable in Settings
- Side-by-side or stacked layout (configurable in Settings)
- Collapsible to just the header bar

**Settings:** Two timezone dropdowns in Settings > Layout with descriptive labels (e.g. "Europe/Amsterdam (GMT+1)"). Defaults to Local and UTC.

**Quick timezone change:** Right-click the clock panel → "Clock 1 Timezone" or "Clock 2 Timezone" to change timezone on the fly (Local, GMT-12 to GMT+14). Takes effect immediately without restart.

---

## Status Bar

Foldable message log at the bottom of any panel:
- Shows the latest status message by default (single line)
- Click the arrow to expand and see the last 10 messages with timestamps
- Error messages highlighted in red
- Messages auto-clear after their timeout

---

## Status Panel

### Server Status
Shows each connected CasparCG server with:
- Device name, connection status dot (green/red), media availability dot
- Connect/Disconnect button per device
- Channel lock grid for locking specific channels per device or globally
- Device names truncate when the panel is narrowed

### Activity Monitor
Live "now playing" display with:
- Progress bar per video with countdown timer
- Type badges (VIDEO, IMAGE, TEMPLATE, etc.) with color coding
- Loop and pause indicators
- Channel grouping with headers
- Automatic cleanup of stale entries
- Static entries for non-video items (stills, templates)
- Text labels truncate gracefully when the panel is narrowed — badges stay fixed size

### Activity Panel Auto-Grow
The Activity panel now auto-grows to fit its content by default (matching the Trigger Banks panel behavior), instead of always expanding to fill available space. The Size Mode menu (Fixed/Resizable/Expanding) is still available for users who prefer the old behavior.

A **"Show No Activity"** toggle in the Activity hamburger menu shows a placeholder label when there are no active entries, preventing the panel from collapsing to zero height.

### Minimum Height (Activity & Trigger Banks)
Both the Activity and Trigger Banks panels now have a **Minimum Height** setting in their hamburger menu, with presets (None, 30px, 50px, 80px, 100px). This sets a floor height that the panel won't shrink below, even when empty. The minimum height is respected across collapse/expand, layout rebuilds, and all size modes.

### Trigger Banks Display
Shows current bank assignments (B1-B9) with item name and channel badge. Bank icons light up orange when assigned. Text labels truncate when the panel is narrowed instead of forcing a minimum width.

---

## Split View Rundowns

The rundown area supports horizontal or vertical splitting:
- Secondary tab widget for the split pane
- Double-tap arrow key to switch focus between panes
- Drag tabs between panes
- **Ctrl+]** / **Ctrl+[** to cycle between tabs in the active pane

---

## Configurable Hotkeys

All playout actions can be remapped in Settings > Hotkeys:
- Each action has a primary and alternate hotkey
- Default F1-F12 mapping: Stop, Play, PlayNow, Load, PauseResume, Next, Update, Invoke, Preview, Clear, ClearVideoLayer, ClearChannel
- Bank triggers: Ctrl+1 through Ctrl+9
- Preview toggle: Ctrl+P
- Autostep toggle: Ctrl+Shift+N
- Restore defaults button to reset all hotkeys

---

## Settings Options

### General
| Setting | Default | Description |
|---------|---------|-------------|
| Start Fullscreen | Off | Launch in fullscreen mode |
| Theme | Flat | Visual theme (Flat or Curve) |
| Font Size | 12 | UI font size |
| Drop Frame Notation | Off | Use drop-frame timecode format |
| Auto Refresh Library | Off | Periodically refresh the media library |
| Refresh Interval | 60s | How often to auto-refresh |
| Thumbnail Tooltips | On | Show media thumbnails on hover |
| Reverse OSC Time | On | Count down instead of up |
| Polling Rate | 200ms | How often OSC data is batched and dispatched to the UI (50–1000ms). Lower = smoother audio meters, higher = less CPU |
| Disable In/Out Points | On | Ignore in/out point markers |
| Mark Used Items | Off | Visually mark items after they play |
| Freeze on Load | Off | Show first frame when loading |
| Preview Border | On | Show border on preview channel |
| Duration Format | Human Readable | Display format for duration/delay labels (Human Readable or Timecode) |
| Show STEP Button | On | Autostep mode toggle in Server Status |
| Show PVW Button | On | Preview mode toggle in Server Status |
| Show Servers | On | Device connection rows in Server Status |
| Show Channel Locks | On | Per-channel lock grid in Server Status |
| Show Channel Headers | On | Channel group labels in Activity |
| Show Bank Icons | On | B1-B9 quick-status row in Trigger Banks |
| Disconnect Mode | Ask | Confirm before disconnecting (ask/hidden/direct) |
| Template Preview Freeze | Off | Load template without playing on F8 preview |
| Activity Grow Mode | Grow | Activity panel fills space (grow) or fits content (fit) |
| Show No Activity | On | Show "No Activity" placeholder when the Activity panel is empty |
| NDI Outputs | 1 | Number of NDI viewer outputs in the NDI panel (1-9) |
| Show Second Clock | On | Display second clock in Clock widget |
| Clock Timezone 1 | Local | Primary clock timezone |
| Clock Timezone 2 | UTC | Secondary clock timezone |

### Layout
| Setting | Default | Description |
|---------|---------|-------------|
| Layout Editor | — | Visual drag-and-drop panel arrangement |
| Panel Sizing | — | Per-panel sizing mode (Fixed, Resizable, Expanding) for all 12 panels |
| Per-Panel Anchor | Up | Each panel can independently anchor Up (top) or Down (bottom of column) via its hamburger menu |
| Panel Move | — | Move Up/Down/Left/Right in the hamburger menu for live reordering without restart |
| Panel Span | Off | "Span Right" in hamburger menu to span a widget across two adjacent side panel columns |

### Customization
Status panel visibility toggles grouped in their own section below the database path:
- Show PVW/STEP buttons, Servers, Channel Locks, Channel Headers, Bank Icons
- Disconnect Mode, Activity Grow Mode
- Show Second Clock, Clock Timezone pickers

**Channel Colors:** Four sliders to tune the channel color formula — Color spacing (golden angle), Color offset, Saturation, and Lightness. Five preview boxes show Ch1-Ch5 colors in real time as you adjust.

**Interface Colors:** Seven color pickers to customize accent colors throughout the UI:
- PVW button active color
- STEP button active color
- Preview mode window border color
- Autostep item highlight color
- Active play indicator color (overrides channel-based coloring when set)
- Library section line color (the green indicator under the open Library section header)

**Header Colors:** Three customizable color properties per panel — Line (border under tab bar), Block (selected tab background), and Text (selected tab text color):
- Master row sets default colors for all panels
- Active Rundown row overrides the master for the Rundown tabs
- "Customize individually" checkbox reveals per-widget rows for the remaining 9 panels (Library, Inspector, Audio Levels, Preview, Live, Clock, Server Status, Activity, Trigger Banks)
- Each row has 3 clickable color swatches (Line, Block, Text) — click to open color picker
- Changes apply live — no restart needed
- Database version 233: migrates old WidgetHeaderColor/TabColor keys to the new Header{Line,Block,Text} system

**Clock:** Three color pickers and two toggles for the clock widget:
- Clock 1 digit color, Clock 2 digit color, Shadow digit color
- Show/hide timezone labels above each clock
- Stack clocks vertically or keep side-by-side

### Hotkeys
All playout actions with primary + alternate bindings (see Configurable Hotkeys above).

---

## Database

Current version: **236**. All settings are stored in SQLite and persist across restarts. Migration scripts handle upgrades from any previous version automatically.

- **Device addition error feedback**: Adding a device now shows a warning message if the database insert fails, instead of silently closing the dialog with no device added

---

## Multi-Row Template Invoke

The template inspector's invoke field now supports multiple invoke labels, and lives in its own collapsible **Invoke** section in the inspector (between Output and Template):
- **Separate inspector section**: Invoke has its own collapsible tree item, keeping it visually distinct from template data fields
- **Add/remove rows** with [+] and [-] buttons
- **Column headers** ("Function", "Call", "Key") label the text field, play button, and F7 radio columns
- Each row has a **text field**, a **play button** that triggers that specific invoke immediately, and an **F7 radio button** to select the default
- The radio-selected invoke is used for **F7 hotkey** and **OSC invoke** commands
- **Backward compatible**: old rundowns with a single invoke load as one row; new format saves as a list

---

## Template Data Edit Mode

Each row in the template key-value table has its own **data edit mode**, set via the Mode dropdown in the add/edit dialog:
- **Text** (default): Values are plain text — no interaction column
- **Integer**: Up/down arrows increment/decrement by 1. Zero-padded values (e.g. "007") automatically preserve their padding width
- **Decimal**: Up/down arrows increment/decrement by 0.1
- **Boolean**: Toggle indicator in the interaction column — click to switch between "true" and "false"
- **Color**: Color swatch in the interaction column — click opens a color picker, stores the value as "#rrggbb"
- **Cycle**: Up/down arrows cycle through a pipe-separated list of values (e.g. "left|center|right"). The values are configured via a "Values" field that appears in the edit dialog when Cycle mode is selected

The interaction column is narrow (20px) and separate from the value text, so clicking never accidentally opens the edit dialog. The mode is saved per-row in the rundown file and is not sent to CasparCG.

**Import Fields merges instead of replacing**: importing from `window.debugData` keeps the rows you already have — existing keys keep their current value and position (declared modes refresh from the template), and only missing keys are appended. Deleting a key and importing again simply brings that key back.

---

## Template Newline Behavior

Per-item dropdown in the template inspector ("Newline behavior") controls how newlines in template data values are encoded when sent to CasparCG:
- **Ignore**: Strips newlines from values — no line breaks in output
- **innerText**: Encodes newlines as `&#10;` XML entities — works with templates that use `innerText` to render values
- **innerHTML** (default): Replaces newlines with `<br>` tags — works with templates that use `innerHTML` to render values

The setting persists in rundown files. Default is innerHTML for maximum compatibility with common HTML templates.

---

## NDI Panel

A new NDI (Network Device Interface) panel replaces the old VLC-based Live stream panel as the default video monitor. NDI provides low-latency video over the local network directly from CasparCG's built-in NDI output.

### Multi-Output Grid
The NDI panel supports up to 9 simultaneous video outputs in a configurable grid layout:
- Choose 1–9 outputs via the hamburger menu or Settings > General > NDI Outputs
- Select from valid grid arrangements (e.g. 1x1, 2x2, 3x2, 3x3) via the Layout submenu
- Each viewer connects independently to any discovered NDI source

### Source Discovery
NDI sources are discovered automatically on the local network:
- Right-click any viewer > Set Source to see all available NDI sources
- Sources update in real-time as CasparCG servers come online or go offline
- Source assignments persist across restarts

### Audio
Each viewer receives and plays audio from its NDI source:
- Audio plays through the default system output device
- Per-viewer mute toggle via right-click context menu
- Mute All / Unmute All in the hamburger menu

### Connection Status
Visual overlay indicators show the current connection state:
- "Connecting..." while waiting for the first frame from a source
- Source name overlay once video is received — it auto-hides after 5 seconds to keep the picture clean (status/error overlays always stay visible)
- "Signal Lost" with red background when the NDI source goes offline
- Automatic recovery when the source comes back — no need to reconnect manually

### 16:9 Grid Scaling
The viewer grid maintains 16:9 aspect ratio per cell, scaling to fill the available panel space while centering the grid. Changing the layout or resizing the panel recomputes the grid to use space optimally without stretching. Old stretch factors are properly cleared when switching layouts so viewers always fill their cells correctly.

### Performance Settings
Three configurable quality settings to reduce CPU and network usage, accessible from the hamburger menu (Quality submenu) and Settings > General:
- **Bandwidth**: High (full quality) or Low (reduced resolution from the NDI sender) — biggest single performance win
- **Frame Rate Limit**: Off / 30 / 15 / 10 / 5 fps — skips frames in the capture loop
- **Scaling**: Smooth (bicubic) or Fast (nearest-neighbor) — reduces CPU cost of display scaling

Bandwidth changes reconnect the viewer; FPS limit and scaling apply instantly. Combined Low + 15fps + Fast can reduce CPU ~70-80%.

### Panel Features
- Collapsible to just the header bar (same as other panels)
- Resizable height via drag handle at the bottom edge
- Movable to any panel column via the Layout Editor in Settings
- If NDI Runtime is not installed, shows a clear error message with download link

### Requirements
- Install the free [NDI Runtime](https://ndi.video/for-developers/ndi-sdk/) on Windows
- Configure CasparCG server with an NDI consumer per channel

The old VLC-based Live panel remains available in the Layout Editor but is hidden by default.

---

## Activity Progress Bars for Stills and Audio

The Activity panel now shows progress bars for stills (with duration) and audio items, not just movies.

- **Stills with duration**: When a still image plays with a duration set, a timer-based progress bar counts down in the Activity panel, matching the configured duration
- **Audio files**: CasparCG sends real-time playback position via OSC for audio files. The Activity panel now subscribes to this data and shows a live progress bar with countdown, just like movies
- **Type badges**: Each progress entry displays the correct type badge (IMAGE, AUDIO, VIDEO) with its own color, rather than always showing VIDEO

---

## Performance Panel

A new Performance panel shows real-time system statistics in 3 compact rows, updated every 2 seconds:
- **Client** — Combined CPU usage and RAM of the CasparCG Client process, shown as "X.X% | XXX MB" with individually colored values
- **Server** — Aggregated CPU and RAM across all running CasparCG server processes, in the same format. Always visible (shows "--" when no server is detected)
- **System** — Combined system memory and CPU usage, shown as "XX% | XX.X%" (memory | CPU) with individually colored values. Tooltip labels each percentage

All values are color-coded independently: green (normal), yellow (moderate), red (high). The panel is collapsible, resizable, and movable to any column via the Layout Editor.

---

## Embedded Transforms

Content items (Template, Movie, Still, Audio, HTML, Image Scroller) can carry their own MIXER transform properties directly on the item — no more separate transform items and visual jumps on-air.

### How It Works
- Select any content item and open the **Embedded Transform** section in the inspector (it starts collapsed to keep the inspector compact — click its header to expand; the toggle sticks for the session)
- Check any transform property to enable it: Fill, Opacity, Rotation, Anchor, Crop, Clip, Brightness, Contrast, Saturation, Volume
- On play, all enabled transforms are sent as `MIXER ... DEFER` commands, then `MIXER COMMIT`, then the content plays — fully atomic, no visual jumps
- Optional **Entrance Animation**: animate a property (e.g. fade opacity from 0 to 1) after the content appears

### Rotation & Anchor
- Enabling Rotation automatically enables Anchor (pivot point, default center 0.5/0.5)
- Anchor is always sent before Rotation; if Rotation is set without an explicit Anchor, center is used automatically

### Absorb & Extract
- **Right-click > Absorb Transforms**: reads sibling standalone transform items on the same channel/layer into the content item's embedded transforms, removes the absorbed items
- **Right-click > Extract Transforms**: creates standalone transform items (with defer=true) + a Commit item from the embedded transforms, then clears them

### Compatibility
- All 19 standalone transform items remain fully functional — zero changes
- Old rundown files load without changes
- Embedded transforms are serialized, cloned, copy/pasted, and undo/redo'd through the existing property pipeline

---

## HTTP Response & Playout Log Panel

The Log panel displays HTTP responses and playout actions in a unified timeline.

### HTTP Responses
- Timestamp, HTTP method (GET/POST), request URL, and HTTP status code
- Response body (truncated to 500 characters for long responses)

### Playout Action Log
- Every playout action (Play, Stop, Load, Clear, etc.) is logged with timestamp, action type, item label, device, channel, and video layer
- OSC-triggered and bank-triggered actions are tagged with "(OSC)"
- Clear commands (F10/F11/F12) are logged even on groups
- **"Log Playout Actions"** toggle in the panel hamburger menu — enabled by default, persisted to DB

The panel auto-scrolls, is collapsible, resizable, and movable to any column

---

## Audio Meters Per Channel

The Audio Levels panel now shows separate tabs per CasparCG channel:
- Each tab displays 8 audio level meters for one channel
- Tab label shows "CH 1", "CH 2", etc. (or "DeviceName CH1" with multiple servers)
- Blue selected-tab indicator matching the main window style
- Automatically rebuilds when devices connect/disconnect

---

## Rundown Lock Toggle

Any rundown tab can be locked to prevent accidental edits. Repository rundowns are locked automatically on load.
- **Lock Rundown** checkbox in the main menu bar (Rundown > Lock Rundown) and the rundown hamburger menu — both stay in sync
- When locked: drag-and-drop, delete, paste, cut, group/ungroup, and move operations are all disabled
- Copy and playback commands still work on locked rundowns
- Locked tabs show a lock icon (🔒) prefix in the tab title for quick visual identification
- Lock state is per-tab and syncs correctly when switching between tabs or panes
- **Override repository auto-lock**: Manually unlocking a repository rundown overrides the auto-lock — it stays unlocked even when repository events fire
- **Channel locks respect OSC triggers**: OSC-triggered and bank-triggered playout commands now check channel locks before executing

---

## Rundown Search

Press **Ctrl+F** to open a search bar above the rundown tabs. Search spans **all open rundowns** across all tabs and both split-view panes.
- Searches item names and labels (case-insensitive) across every open tab
- Match counter shows "1 of N" with ▲/▼ buttons to cycle through results
- Each match is selected and scrolled into view automatically
- Automatically switches to the correct tab and pane when navigating results
- Press Enter for next match, Escape to close the search bar
- Searches inside groups (children are included in results)
- Results refresh automatically when split view is toggled or closed

---

## Library Channel/Layer Selector

Channel (CH) and Layer (L) spinboxes at the top of the Library panel set the default channel and video layer for items dragged into the rundown. Positioned just below the tab header for quick access.

---

## Panic Button

Press F1 rapidly twice within 500ms to trigger a panic clear — stops all items on all channels across all connected devices. A single F1 press still works as normal Stop.

---

## Server Process Management

New **Server path** field in the device configuration dialog. Points to the CasparCG server executable for optional process management features.

---

## Light Theme

A new Light theme option alongside the existing Flat and Curve themes. Lighter backgrounds and adjusted contrast for daylight environments.

---

## UI Polish

- **Fixed-height panels**: Clock and StatusBar no longer grow to fill available column space when expanded — they take only the height they need
- **Narrower device filter**: Library device filter dropdown reduced from 120px to 90px, giving the search bar more space
- **What's New dialog timing**: The What's New dialog now appears after the interface has fully rendered, instead of showing over an unloaded window
- **Settings General tab dynamic layout**: The General tab now uses a grid layout instead of absolute pixel positioning. All settings flow naturally — adding or removing an option no longer requires shifting every coordinate below it
- **Resizable Preview & Live panels**: Content (VLC stream / thumbnail) now scales to fill the panel size while maintaining aspect ratio, instead of being locked to a fixed 287x161 box. A subtle resize handle bar at the bottom edge provides a visual drag indicator
- **Template inspector button sizes**: The [+], [🗑], [▶], and [F7] buttons in the template inspector are now 40px wide instead of 28px, making them easier to click. The Import Fields button properly sizes to fit its text
- **Aligned bottom row columns**: Rundown items with device/channel info use a fixed 5-column layout on the bottom row (device, layer, delay, duration, UID). Columns align vertically across different item types
- **Status icons overlay**: Status icons (GPI, Disconnected, AutoPlay, Thumbnail, OscTime) now float as an overlay on the right side of rundown items instead of taking layout space
- **Removed flash layer**: The unused flash layer property has been removed from the template widget
- **Smooth scroll**: The rundown tree now scrolls pixel-by-pixel instead of jumping item-by-item
- **Paste Properties (No Data)**: New context menu option that pastes command settings but preserves existing template data
- **Drop indicator line**: A blue horizontal line shows the exact drop position when dragging items
- **Last action in statusbar**: Optional setting to display the most recent playout action in the statusbar
- **Group channel badge**: Group items show a channel color badge reflecting their children's channel (single = color, mixed = neutral dark)
- **Audio panel blue tab indicator**: Selected channel tab in audio levels has a blue bottom border
- **Library CH/L selectors at top**: Channel and layer spinboxes positioned below the tab header
- **Panel collapse persistence**: Collapsed panel state survives layout rebuilds and restarts
- **Window size constraint**: Application window clamped to available screen geometry on startup and after layout changes
- **Panel resize handle clamped**: Drag handle stops at the window bottom edge
- **Inspector channel spinbox**: Allows values up to the item's current channel even before server reports formats
- **Inspector channel reliability**: Channel, videolayer, delay, and duration changes always write to the primary command directly
- **Audio panel tab style**: Selected channel tab uses the same full blue background as rundown tabs
- **Library "Default" label**: Channel/layer selectors at top of library have a "Default" label
- **Inspector delay/duration minimum**: Clamped to minimum 0 — negative values no longer possible
- **Solid color fix**: SolidColor command handles both #AARRGGBB and #RRGGBB formats correctly
- **Wheel-safe inspector inputs**: spin boxes, dropdowns and sliders in the inspector (and the Simple Inspector) only react to the mouse wheel after being clicked — scrolling the inspector page no longer changes values by accident; the wheel scrolls the page instead

---

## Performance

- **OSC subscription registry**: Replaced broadcast-based OSC message delivery with a centralized routing registry. Previously every OSC message was delivered to every subscription object in the application (up to 16,000 with large rundowns), where each one performed a string comparison. Now a QHash-based registry does O(1) path lookup and notifies only matching subscribers. Eliminates ~99.9% of per-message overhead.
- **OSC subscription memory leak fix**: Fixed a memory leak where changing a rundown item's channel or video layer would disconnect old OSC subscriptions but not delete them. The leaked objects continued to receive and process every OSC message. Now properly deleted before creating replacements.
- **Lightweight active animation**: The play animation (white flash to channel color) now uses QPalette instead of setStyleSheet. Previously each animation frame triggered full CSS parsing and style recalculation on the widget. QPalette directly sets the background color with no parsing overhead.
- **Configuration cache**: Frequently-read database settings (DelayType, MarkUsedItems, UseFreezeOnLoad, ReverseOscTime, ShowThumbnailTooltip) are now cached in memory. With 500 items, this eliminates ~1,500 SQL queries during rundown load. Cache auto-refreshes when settings change.
- **Pixmap cache**: GPI connection status pixmaps (GpiConnected/GpiDisconnected) are loaded from resources once and shared across all widgets, instead of being re-decoded from PNG on every state change.
- **Preview border no longer causes UI slowdown**: Activating PVW mode (via button or modifier key) no longer degrades GUI performance. The border now uses a lightweight overlay frame instead of applying a stylesheet to the root widget, which had forced Qt to recalculate styles for every child widget on every repaint.
- **Color cache**: All custom color settings are cached in memory at startup, eliminating repeated database reads during active animation, autostep highlighting, and clock rendering.

---

## Stability Fixes

- **Fixed crash on group selection**: OscSubscription pointers were not nulled after deletion, causing double-free / heap corruption. Fixed across all 40 rundown widget types.
- **Fixed ActiveAnimation use-after-free**: Animation target widget pointer changed from raw pointer to QPointer.
- **Clone sync signal cascade reduced**: Signals blocked on sibling commands during property sync.
- **AutoPlay null guard**: Added null checks in the autoplay handler for source widget and dynamic_cast results.
- **Fixed active color indicator**: Switched from QPalette to setStyleSheet for compatibility with global CSS rules.
- **Fixed device add dialog**: Adding a server no longer fails with "parameter count mismatch" when the ServerPath column is missing.
- **Fixed preview channel override leak**: Preview override no longer leaks into inspector display, saved files, or OSC-triggered playback.
- **Fixed OSC trigger channel override**: OSC/bank triggers clear any lingering preview override before executing.
- **Fixed crash editing template key/values after the item changed**: the template, HTTP GET/POST and Simple inspectors kept a raw pointer to the selected item's command; if that item was deleted or rebuilt (move, undo, reload), the next click in the key/value table dereferenced freed memory and crashed the client. All cached command pointers are now QPointers that auto-null, with guards on every write-back path.
- **Fixed Activity panel keeping rows after Clear CH / Clear VL**: clearing a channel (F12) or videolayer (F11/F10) now broadcasts the clear, so the Activity panel removes every row on the affected channel/layer — play rows, progress rows and auto-loop countdowns alike. The same broadcast also stops other items' delayed auto-loops on the cleared channel, matching the Clear Output panic item's behavior.
- **Fixed spanned panels not collapsing correctly**: a spanned panel's height lives on its layout-grid row, which never followed the panel's collapse. Collapse/expand on a spanned panel now rebuilds the layout: collapsed rows shrink to the compact header (resize handle hidden), expand restores the saved span height.
- **Fixed a crash after deleting rundown items or pressing undo while Simple Mode is open.** The grid held pointers to tree items that had been destroyed — deletion frees them, and an undo rebuilds every item from scratch — so pressing a key could dereference freed memory. Both paths now tell the grid, which drops the stale pointers and rebuilds (or defers the rebuild if it is hidden).
- **Fixed Simple Mode keys not updating when items are deleted from the rundown.** The removed item's key now disappears, and the remaining keys keep their positions.
- **Fixed invoke dropdowns showing the previous item's functions**: the Function dropdowns kept the functions discovered for the previously selected template. They now re-scan the selected item's own template on every selection.

---

## Auto-save and crash recovery

A rundown is a file, and nothing was ever written to it without being asked. A
crash took whatever had not been saved with it.

The client now keeps a **recovery copy** of every rundown with unsaved changes,
in `~/.CasparCG/Client/AutoSave`, rewritten on a timer. It is offered back at the
next launch only if the client did not shut down cleanly — a normal quit already
asked about unsaved work, so the copies are thrown away with it.

- **Your own rundown files are never written to by this.** A recovered rundown
  opens marked unsaved, pointing at the file it came from, and nothing reaches
  that file until you save.
- The restore prompt **names the rundowns** rather than counting them, so you can
  see whether the one you care about is in there before deciding.
- Declining is a decision, not a deferral: the copies go, and you are not asked
  again at every launch about work you already said you did not want.
- Each copy is written to a temporary name and renamed into place, so a crash
  during a write can never leave a half-written recovery file.
- Empty rundowns and repository rundowns are skipped — there is nothing in one to
  recover, and the other is not ours to save.

**Settings → General → Rundown**: turn it off, or change the interval (1–60
minutes, 3 by default).

## Shell Command items

A rundown item that runs a program on this machine. It is for the kit CasparCG
does not talk to: a router, a projector shutter, a telnet box, a script that does
the part no protocol covers.

It behaves like any other item — delay, channel badge, trigger banks, GPI, OSC
remote triggering, clone support — and adds four fields of its own:

- **Command** — program and arguments, quoted the way you would in a terminal, so
  a path with a space in it works.
- **Run in** — an optional working folder.
- **Trigger on next** — fire on Next rather than Play.
- **Wait for it** — hold the rundown until the program exits, with a timeout
  (1–300 s) after which it is killed. Off by default, because a rundown should not
  stall on a program that decides to take its time.

**Every run is logged to the Http Log panel** with its exit code and whatever the
program printed, stdout and stderr together, so a program that failed can say why.
Stop on a running item kills it.

### It is off until you turn it on

A rundown is a file that gets shared, and one arriving from somewhere else should
not be able to run a program on your machine by being opened. So:

- **Shell Command items are refused unless this client has been told to allow
  them** — `Settings → General → Rundown → Allow Shell Command items to run`, off
  by default.
- A refused item **says so on the row and in the inspector** rather than failing
  silently at air time, and the refusal is logged like any other run.
- The gate is checked when the item fires, not when it is edited, so a rundown can
  be built and moved between machines and only the machine that has been told to
  allow it runs anything.

## Preview that plays instead of freezing

*(Built earlier; documented here because it was never written down.)*

The stock client's preview loads the first frame and stops. This fork sends **any
playout hotkey to the preview channel** instead of the program channel, so what
you get is the thing actually playing.

- Set a **Preview Channel** per server in `Settings → Servers`.
- Hold the **preview modifier** (`Settings → Hotkeys`: Shift, Ctrl, Alt or None)
  and press any playout key — F2, F7, whatever — and it goes to the preview
  channel.
- Or latch it with the **PVW** button in the Server Status panel, and every key
  goes to preview until you turn it off.
- The selected item's channel badge shows the preview channel while the modifier
  is held, so there is no guessing about where the next key will land.
- Taking an item to program clears only the preview layer that item lit.

`Settings → General → Preview` also has **Load template without playing on
preview (F8)** for the old behaviour, and a preview-mode border you can turn off.

---

## The Preview panel shows the thing, not a thumbnail of it

The panel used to show a small database thumbnail for stills, play the local file
for movies, and nothing at all for anything else. It now previews what is
actually selected, **with no CasparCG server running**: everything it needs comes
off local disk, using the Media path and Template path already set per server.

**Images** load from the real file rather than the database thumbnail. The
thumbnail is small, and it only exists once a server has scanned the media — this
panel now works before that has ever happened.

**Videos** keep the timebar and gain a stop button. Drag the bar to scrub.

**Templates render.** The panel loads the template's own `.html` and shows it
running, with four buttons that call what a CasparCG template understands:

| Button | What it calls |
|---|---|
| Play | `update()` with the template's own `debugData`, then `play()` |
| Next | `next()` |
| Update | `update()` with the template's own `debugData` |
| Stop | `stop()` |

Update feeds the template the sample values it already carries in
`window.debugData` — the same block the Inspector reads to build its typed
fields — so the preview shows a populated graphic without anything being typed.
A rundown item is previewed under the template name **on the item**, not the one
it was dragged in with, so retyping it in the Inspector changes what you see.

**Audio meters** are drawn over the picture, one bar per channel. Qt cannot tap
what the player is playing, so the levels are decoded from the file separately
and held on a timeline the meter reads by position. That is better than metering
the stream, not a workaround for it: the meters cannot drift out of sync,
**scrubbing moves them**, and a paused frame keeps showing what that moment
sounds like. Peaks are taken instantly and the fall is rate-limited, so a
transient is never under-reported and the bars can still be read.

### Settings → General → Preview

- **Start playing a video as soon as it is selected** — off, because selecting an
  item during a show should not start making noise on its own.
- **Show audio meters over the picture** — on.
- **Render templates in the Preview panel** — on, where the build can.
- **Legacy preview (thumbnails only, as before)** — puts all of it back exactly
  as it was. The other three switch off with it.

### One build note

Rendering a template needs **Qt WebEngine**, which is a large component that
minimal Qt installs do not carry. It is optional on purpose: a build without it
compiles and runs unchanged, and the panel says so where the template would be.
Everything else here — images, video, the timebar, the meters — needs nothing
extra.

---

## OGraf graphics

[OGraf](https://ograf.ebu.io/) is the EBU's open specification for HTML broadcast
graphics: a graphic is a folder holding a `*.ograf.json` manifest, a Javascript
module whose default export is a Web Component, and its resources. Any compliant
renderer can play any compliant graphic, which is the point of it.

**The Preview panel renders them.** Point a server's Template path at a folder of
graphics and select one, and the panel loads the module the manifest names,
puts the component in the page, and drives it through the spec's own API:

| Button | What the spec calls |
|---|---|
| Play | `playAction({ goto: 0 })` |
| Next | `playAction({ delta: 1 })` — the OGraf step model |
| Update | `updateAction({ data })` |
| Stop | `stopAction({})` |

`load()` runs first with the graphic's initial state and is awaited before any
action, which is how the spec says to avoid the race in load-then-play.

**A graphic previews populated, not empty.** OGraf carries sample values as JSON
Schema `default`s in the manifest's `schema` field, and those are read and handed
to the graphic. This is the standard version of the `window.debugData` convention
this fork already reads for CasparCG templates — same idea, but one every OGraf
tool speaks. A default of `""`, `0` or `false` is kept: those are real values a
graphic may rely on, and dropping them is the easy bug here.

Both shapes of storage are accepted: a name pointing straight at
`<name>.ograf.json`, or a name that is a folder holding exactly one manifest. A
folder with several manifests is ambiguous by design — the spec allows it, so
those graphics have to be named individually.

**A manifest is a file that arrives from somewhere else**, so `main` and every
thumbnail path is refused rather than sanitised if it could reach outside the
graphic's own folder, and an `id` containing a slash is refused outright.
A graphic that fails to load says why, in the panel, with the error from the
manifest or the stack from the module.

### Key discovery reads OGraf too

The Inspector's **Load fields** already builds typed rows from a template's
`window.debugData` and `window.debugDataModes`. That is a convention this fork
invented and nothing else speaks. OGraf says the same thing in a standard way, so
key discovery now reads that as well: point it at a graphic and it builds the
same typed rows from the manifest's JSON Schema.

Types come from the schema plus [GDD](https://ograf.ebu.io/)'s `gddType`, which
is how OGraf says "this string is a colour" rather than leaving every field a
text box:

| In the manifest | Row becomes |
|---|---|
| `gddType: "color-rrggbb"` or `"color-rrggbbaa"` | colour picker |
| `gddType: "select"`, or any plain `enum` | cycle, with the choices in schema order |
| `type: "integer"`, `gddType: "duration-ms"` | integer |
| `type: "number"`, `gddType: "percentage"` | decimal |
| `type: "boolean"` | boolean |
| everything else, including `single-line`, `multi-line` and file paths | text |

A plain JSON Schema `enum` is treated as a choice whether or not GDD named it
one, so a graphic from a tool that never heard of GDD still gets its dropdown.

**Nested groups flatten onto rows.** A CasparCG template's data is a flat set of
key/value pairs and an OGraf schema may nest, so `home: { score }` becomes a row
keyed `home.score`. The schema's `title` becomes the row's tooltip, which is
worth having once keys are dotted paths.

**Defaults are rendered for a text table**, so a boolean arrives as `true`, not
as `1`, and a whole number as `2` rather than `2.0`. A default of `""`, `0` or
`false` is kept — those are real values a graphic may rely on.

**Rows are merged, not replaced.** A key already in the table keeps its row and
whatever has been typed into it; only its declared type is refreshed, because the
manifest is the authority on that and nothing else is.

### Two limits worth knowing

**It needs Qt WebEngine**, like the template preview it is built on. A build
without it says so in the panel and everything else works.

**Browsing for graphics still needs a server.** The panel previews whatever is
selected, and it needs no server to do it — but the Library that lists what you
can select is still filled by a server scan. Graphics already in a saved rundown
preview with nothing running.

---

## Named layouts

A layout is not one setting. It is the columns and their order, which panels sit
in each, and for every panel its size mode, height, span, span direction,
collapsed state and anchor — a couple of dozen rows. Rearranging all of that for
a different job and then rearranging it back was a long manual job, so it did not
get done.

**Settings → Layout** and **Settings → Simple Mode** each now have a **Saved
Layouts** row: pick a name, and **Apply**, **Save As...**, **Rename...** or
**Delete**.

- **The two modes keep their own lists.** The normal arrangement and the one
  Simple Mode uses are separate, and a layout saved in one is never offered in
  the other. A Simple Mode layout also carries its button grid — columns, rows,
  and whether the play/stop and preview buttons show.
- **Applying one changes nothing else.** A preset owns a fixed set of layout
  keys and writes only those, so loading a layout cannot disturb a server
  address, a hotkey, a token or any other setting. A preset that has been edited
  by hand to carry something outside that set has the extra ignored.
- **Applying writes every key the layout owns**, including the ones the preset
  has nothing for. Those go back to their defaults, because that is what they
  were when the layout was saved — leaving whatever is there now would give an
  arrangement matching neither the preset nor the screen.
- **Saving over a name asks first**, and names are compared without regard to
  case, so "Studio" and "studio" are the same layout rather than two rows nobody
  can tell apart.
- The settings dialog redraws itself when a layout is applied, so the editor and
  the Panel Sizing list show what was just loaded rather than what was there a
  moment ago.

### One limit

Panel sizing keys are not separated by mode in this client — Simple Mode reads
the same `PanelSizeMode_`, `PanelSpan_` and height settings as the normal layout.
So they belong to the **normal** layout, and a Simple Mode preset carries the
column arrangement and the button grid rather than panel sizing. Separating them
would be a change reaching well past this feature.

---

## Missing media is marked in the rundown

The stock client half-told you this: open a broken item and the Inspector's
target field is blank, because the name it holds matches nothing. That only helps
if you open the item. A rundown of two hundred rows can carry a handful pointing
at clips that were renamed on the server last week, and nothing on screen said so
until one of them went to air.

**Opening a rundown now sweeps it**, and any item whose media was not found gets
a **warning mark** on its row. Hover it and it says what was not found and where
it looked.

Movies, stills, audio, templates and image scrollers are checked, under the media
path or the template path as appropriate, trying the extensions a server would
have accepted since CasparCG names carry none. Everything else — gateways, mixer
items, playout commands — names no file and is never marked.

### The part that decides whether it is worth having

A marker that appears on rows which are perfectly fine teaches you to ignore it,
and then it is worse than nothing. So the question this asks is not "does the
file exist" but **"do we know enough to say it does not"**:

- **Two sources can vouch for an item** — the server's library, and the media or
  template folder on this machine. **Either one is enough.** They disagree
  constantly and legitimately: a library scanned before a file was added, or
  media that lives somewhere only the server can see.
- **When neither source could have known, nothing is claimed.** A client that has
  never connected to a server has an empty library; a media path pointing at the
  server's own `C:\` means nothing on a different machine. Neither counts as
  having looked, so those items are left unmarked rather than all flagged.
- **An item nobody has filled in yet is not broken**, so a freshly dragged-in row
  with no name is never marked.

The status bar says how many of how many were found wanting, once, on load.

**Settings → General → Rundown → Mark items whose media is missing when a rundown
opens** turns it off.

### How it is built

The marker is added from outside the item widgets rather than inside them — every
rundown item already has a frame to hang it on — so no item type needed changing
and a type added later gets this for free. The library is read once per sweep
rather than once per item, because a two hundred row rundown would otherwise be
two hundred queries every time one is opened.

---

## Dragging between two rundowns, and the lock that was not there

Two rundowns can sit side by side in split view, and items can be dragged from
one into the other. **That already worked** — it arrived with split view itself.
What did not arrive with it was the other half of the lock.

A locked rundown — a repository rundown, whose content belongs to somebody else —
refuses key presses and refuses to be dragged *from*. Nothing refused a drop
*into* one. The lock held every door but that one, and the second pane put a new
door right beside it: drag a few items across and they went straight in.

Now a locked rundown refuses them, and **says so** rather than quietly doing
nothing. The cursor refuses on the way in too: a "yes" cursor over a target that
then ignores the drop reads as the client having lost the drag.

A drag from another application is still ignored in silence, locked or not.
Dragging a file across the window is not something to interrupt an operator
about.

---

## The Tab Drag Crash, Actually Found

232 said the tab drag crashed because a drop closed the split from inside the
drag. That was a real hazard and it stays fixed, but it was not what happened:
the crash came within a second of the drag starting, before any drop. A local
reproduction and the disassembly at the fault offset — the same code in the
field record from 229 and the local one from 231 — put it in the drag branch of
the event filter, on the line that logs which widget the drag entered. A drag's
events arrive first on the window, which is not a widget, and that line read
through a null pointer. **Every tab drag since 226 died on its first
DragEnter.** It now steps aside for the window's copy of the event and handles
the widget's, which is the one it was written for.

Two lessons kept: a crash record's offset is worth a disassembly even without
symbols — the imports around it named the line — and from 232 every release
carries a `.pdb`, so next time it is a line number outright.

## A Tab Drag Could Take The Client Down

A production client died on build 229 with an access violation in the client
itself, five seconds after the log's last line: *Tab drag started from
secondary, tab 0*. That is the tab drag from 226, and the fault was in how it
ended: the drag's object belonged to the tab bar it came from, and a drop that
emptied that pane closed the split — deleting the pane, the bar and the drag —
while the drag was still running. Fixed: the drag belongs to the rundown widget,
a drop only moves the tab, and the split closes once the drag has finished.

This was the first bug report collected with **Help → Collect a Bug Report**,
and it named the build, the module and the offset within minutes. What it could
not do was turn the offset into a function, because no release build carried
symbols. **From this build every release carries a `.pdb`**, kept in the release
folder and out of the zip venues download, so the next fault in the client's
own code is a named line rather than a number.

The same log showed a smaller thing, fixed here too: the Simple Mode badge on a
rundown row was connected to its Inspector tick with a form of connection Qt
refuses outright, and warned about, on every rundown load. The badge followed
the first sweep and never a tick after it. It follows now.

## Help → Collect A Bug Report

After every crash an operator was sent a line of PowerShell to gather the log,
the database, the Windows crash record and the error-report folder. The client
does it now. **Help → Collect a Bug Report…** writes one folder on the desktop
and zips it: today's and yesterday's log, a copy of the database, the Windows
crash records for the client, the newest Windows Error Reporting folder for
it, and `about.txt` — the build, Qt, Windows, the machine, the servers, the
preview and template settings, and the largest templates on the machine, which
is the fact that found the last hang. A dialog says where it went and opens the
folder. Nothing is sent anywhere; you send the zip.

**Tokens, API keys and passwords are removed from the database copy** before
it is written — the relay, push, update and template-push tokens and every
Sheets key — and if that removal cannot be done the copy is left out rather
than included. The rule is tested against every secret the client stores.

## NDI Input, Go To Top, Upstream Fixes

- **NDI Input item.** Plays an NDI source on a layer, the way DeckLink Input plays a card's input (upstream #290). Library > Tools, or right-click > Other. The Inspector's NDI Input section lists the sources the item's server can see (Find asks again), and a name can be typed for a source that is not up yet. Choosing a source names the row after it while the row still has its default label. Low bandwidth and the usual transition are there too. Shadow servers get the same command. Needs CasparCG Server 2.4 or newer with the NDI runtime on the server machine.
- **Go to the top or bottom of the rundown.** Two small buttons at the ends of the rundown's scrollbar select the first or last item and scroll to it (upstream #220). Also Rundown > Go to Top (Ctrl+Home) and Go to Bottom (Ctrl+End), the OSC paths /control/top and /control/bottom (with Allow Remote Triggering on, like /control/up and /control/down), and two new choices on the Playout Command item. The buttons sit inside the scrollbar, so a rundown short enough not to scroll has neither.
- **Time left on a clip with Seek and Length.** A clip played with Seek or Length counted down from the end of the whole file, and the end-of-clip autoplay fired early (upstream #272). The server reports the in point and the length that plays, measured on 2.5; the row's countdown, its progress bar, its length and the Activity panel's bar now use the part that plays.
- **A clip's length follows its target.** Changing a clip's target in the Inspector now updates the length on its row (upstream #285); it kept the old clip's length until the rundown was reopened.
- **Dropping into an empty group.** The lower half of an empty group's row now drops inside the group, from the Library, from the rundown and with Ctrl-drag clones (upstream #224). The line is drawn under the group's header, as for an open group. Until now the only way in was Ctrl+Right.
- **OSC control without the wait.** Commands to /control/... over OSC are carried out as they arrive instead of every 400 ms, so a group fired over OSC starts when the message arrives instead of up to 400 ms later, and a second press within that time is no longer lost (upstream #195).

## Live Panel Picture And Delay

- **The Live panel shows a picture with a 2.5 server.** The server sent datagrams that split the stream's packets in two, and the Live panel's player never got in step, so it stayed black (upstream #316). The client now asks for whole-packet datagrams. Measured: nothing before, 25 frames a second after.
- **Less delay.** The player's network cache is 300 ms instead of 1000, so the Live picture is about half a second behind the server's output instead of 1.2 s, at the full frame rate. Changed only where the setting was still the old default; Settings > Control > Live Stream > Network cache.
- **VLC stays.** Replacing the Live panel's player with Qt Multimedia (upstream pull request #326) was measured side by side and not taken: it ran 1.4 to 1.7 s behind the server with no way to shorten it in this Qt, and took 7 to 8 seconds to pick up a stream that was already running, against about 1 s.

## Upstream Fixes, Live Stream Format, Exit Crash

- **The Live stream plays everywhere.** The server was sending H.264 in 4:4:4, which many players cannot decode (upstream #333), and its stream headers only once, at the start - a viewer that started late or lost those packets showed nothing (#316). The stream is now plain 4:2:0 with its headers repeated and a key frame every second, so it plays in any decoder and a late start shows a picture within a second. Checked by decoding the stream from a 2.5 server; the CPU cost is unchanged.
- **No crash on exit with OSC Web Socket off.** With "Enable OSC Control through Web Socket" switched off, the client crashed every time it closed (upstream #334).
- **Upstream's fixes since the fork.** The GPI code moved off parts of Boost that newer Boost versions removed, so the client still builds when a build machine moves to Boost 1.90. The build now checks its downloads with SHA-256, builds on Ubuntu 24.04 as well as 22.04, and builds for macOS on a runner that exists.

## Live Panel CPU

- **The Live panel costs the server about half the CPU.** Measured against a 2.5 server on a 1080p25 channel: the cost was the scaler, not the encoder. The stream now uses a cheap scaler and at most 25 frames a second - about 3% of a 12-core machine instead of 6% for the panel. On a 50p channel the frame cap halves the work again.
- **The Live window is lighter too.** It sent the full 1080p picture (about 13% of the machine and 6.5 Mbit/s); it is now 1280 wide with the channel's shape kept (about 8% and 3.6 Mbit/s).
- **The old settings are still there.** Settings > Control > Live Stream > Try: has "Original (up to build 317)" for a server that will not take the new default, and "Lowest server CPU" at 12.5 frames a second. Custom parameters are untouched.
- **Presets that did not deliver are corrected.** "Video only, small packets" is gone: on a 2.5 server that stream never arrived. The mpeg2video preset now says it was hardly cheaper than x264.
- **A fix in the client.** Two of the Live player's start-up options (log level, network caching) were read from memory that had already been freed.

## Watch Folders

- **A group that fills itself from a media folder.** Select a group, and in the Inspector tick Watch Folder: choose the server and a folder inside its media (INCOMING, say), and the channel and layer for new items. Every new clip, still or audio file that appears there becomes an item at the end of the group.
- **Works with any server.** It reads the server's own media list, so a server on another machine works the same as one on this one. Watched servers are asked every 15 seconds (Settings > Rundown > Watch folders check every); a Library refresh counts too.
- **Nothing surprises the operator.** Additions go to the end of the group, never move the selection and are not undo steps. An item you delete is not put back. A file that disappears leaves its item where it is, marked missing. A locked rundown is left alone.
- **Already there.** "Also add the files already there" decides whether the folder's current files are added when the watch starts; off, only files that arrive from then on.

## Settings: One Save Rule, Restarts, Defaults

- **OK and Cancel for everything.** Cancel - or Esc, or closing the window - puts every setting back as it was when Settings opened, in every section; OK keeps them. Before, some sections saved as you typed and others only on OK. The server, GPI and OSC output lists still save as you change them, and the window says so.
- **A restart when one is needed.** Settings read only at startup are marked * (theme, OSC, the Server Status options, client log days). When OK changes one, the client offers to restart; unsaved rundowns are asked about first.
- **Changed settings in blue.** A setting that differs from a new installation's is shown in blue, with the default in its tooltip.
- **Reset Section to Defaults.** Puts the settings of the section on screen back to a new installation's, then opens Settings on it again. Hotkeys keeps its own Restore Defaults.
- **One home per setting.** Delay and duration units are in Settings > Rundown as well as behind the Inspector's fr/ms buttons. The new-server-release notice is in Settings > Servers only; a panel's Size Mode menu says it is also in Settings > Panels > Layout.
- **Custom colours at startup, fixed properly.** Build 313's fix set the colours in the program's own copy of them, not in the one the panels read, so channel and button colours still appeared only after Settings had been opened. They are now loaded where the panels read them, before the panels are made.

## Settings By Task, With Search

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

## Settings For Values That Were Fixed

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

## Settings Fixes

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

## Loudness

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

## Edit Many Items At Once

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

## Find And Replace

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

## Notes And Pictures On Keys And Shotbox Rows

- **Simple Mode keys and Shotbox rows show an item's reference picture and
  operator note when hovered**, as rundown rows already do. A key that has one
  carries a small mark in its top right corner (a framed picture, a pencil, or
  both); a Shotbox row carries it before its name.
- Changing the note or picture in the Inspector updates the key's hover at once.
  A Shotbox row is a copy taken when the item was dropped in, so it keeps the
  note and picture it had then.

## Presenter View On A Channel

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

## Keep The Machine Awake, A Quieter Log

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

## Presenter View

- **A presenter view of the live run sheet.** Open `/runsheet?view=presenter`,
  or tap Presenter view at the top of the page: what is on air in large type
  with its countdown and end time, and what comes next with its note - for a
  confidence monitor or a tablet on the desk.
- Next is what the operator has selected in the client, or the item after the
  one on air. With several items on air, the one ending soonest is shown big.
- The countdown turns amber in its last 30 seconds and red in its last 10; with
  a hard out, the time left to it is at the top.

## A Live Run Sheet For Phones

- **A live run sheet for phones.** Settings > General > **Serve a live run sheet
  on the network** makes every open rundown a page anyone on the network can
  open at `http://<this machine>:3000/runsheet` - floor manager, producer,
  presenter.
- What is on air is at the top with a large countdown to its end and the time it
  ends: clips from the server's own time, other items with a Duration from when
  they were fired.
- Below, the whole rundown with lengths, back-timed start times and notes; a tab
  per open rundown. Read-only, updated every second. Off by default.

## Run Sheet As A PDF

- **File > Export Run Sheet...** writes the open rundown as a PDF for whoever is
  not at the client: a floor manager, a presenter, a producer.
- One line per item, groups indented, with its type, server and channel-layer,
  length, start time, operator note and reference picture.
- Lengths and start times come from the timing bar, so the sheet and the bar
  agree. With a hard out, start times are back-timed to it; without one, they
  are counted from the top.

## Items That Fire At A Time Of Day

- **Items can fire at a time of day.** Type a time in **Fire at** in the
  Inspector - `19:59:50`, or `19:59` for the top of the minute - and the item
  plays at that time every day, as if Play were pressed on it.
- **Only while Rundown > Arm Time Triggers is on**, which is off at every start:
  nothing fires by the clock until someone arms it.
- The row shows the time and the countdown, amber when armed and grey when not.
  Disabled items never fire. Saved in the rundown as `<fireat>`.

## Frozen Output Pointed Out

- **A frozen clip is pointed out.** When a playing clip's time, as the server
  reports it, has not moved for three seconds, its channel's button in the
  Server Status lock grid flashes red, the row shows **FROZEN**, and the status
  bar names the clip.
- It clears by itself once the time moves again, or the clip is stopped or
  paused.
- A paused clip, and one that has reached its end and is holding its last frame,
  are not frozen. It relies on the server's OSC: without OSC monitoring, nothing
  is flagged.

## The Log In The Client

- **Help > Show Log...** shows the client's own daily log in a window: choose the
  day, show everything, warnings and errors, or errors only, and search for any
  word.
- With **Follow** on, today's log grows in the window as the client writes it -
  no more finding `%USERPROFILE%\.CasparCG\Client\Logs` to see what it said.

## Rundown Versions

- **Rundown versions.** Each save that changes a rundown keeps the file as it
  was, in a folder beside it - `Show.xml versions` for `Show.xml` - the newest
  ten.
- **File > Rundown Versions...** lists them: **Open in a New Tab** to look at one
  or copy items out of it, or **Put Back...** to make it the rundown again (the
  current save is kept as a version first, so that can be undone too).
- Saving without a change keeps nothing, and only the client's own version files
  are ever removed from that folder.

## Notes On Rundown Items

- **Notes on rundown items.** The Inspector has a **Notes** box for a note to
  whoever runs the rundown - "wait for the applause", "only if the guest is
  late".
- Hovering the row shows the note, beneath its reference picture when it has
  one. A small pencil mark on the row says it has a note.
- Notes are saved in the rundown file (`<note>`, only when there is one), travel
  with it, and an edit can be undone like any other Inspector field.

## Reference Pictures From Preview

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

## Check Before Going Live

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

## New Server Releases Pointed Out

- **New CasparCG Server releases are pointed out.** Once a day the client reads
  CasparCG's release list. When a newer stable server is out than one of yours
  reports, that server's ≡ button in Server Status turns orange and its menu
  says "CasparCG Server 2.5.1 is out (this server runs 2.5.0)".
- It only tells. Nothing is downloaded or installed - Download Server Build...
  does that, when someone chooses it. A server on a nightly of the next version
  is not marked as behind.
- **Tell Me About New Server Releases**, in the same menu, turns the daily check
  off, for machines with no internet or none allowed.

## Panic Keeps Locked Channels

- **The panic clear leaves locked channels alone.** A channel locked in Server
  Status - on one server, on all of them, or for a time - is not cleared by Esc
  twice, and the status bar names the channels it kept. Locking a channel is how
  you say nothing may touch it.
- **Held playout keys show what will fire** (with Settings > Hotkeys > Fire
  playout hotkeys when the key is let go). The bar at the bottom now names the
  item - "Play 'Lower third John' to PROGRAM" - and each row that will fire gets
  an outline, red for program and green for preview. Both move if the selection
  changes while the key is down.

## Debug Symbols With Every Release

- **Every release carries its debug symbols** as
  `casparcg-client-<tag>-symbols.zip`. A crash dump from a venue only says where
  a crash happened when it is read with the exact files of that build - the
  production machine that crashed on 289 had none. The update window never
  downloads them.
- **Reading a crash dump is one command:**
  `tools\read-crash-dump.ps1 -Dump <file.dmp> -Build <n>` fetches that build's
  symbols and prints where it crashed, by function and line.

## Safe Start And Crash Dumps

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

## Every Value Starts Known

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

## Panic Clear Is A Setting

- **The double-Esc panic clear is now a setting, and it is off.** Settings >
  Hotkeys > **Esc twice clears every output (panic)**. Until it is ticked,
  pressing Esc twice does nothing special. **On a machine that relied on it,
  tick it again after updating.**
- On, it works as before: Esc twice within half a second clears every channel on
  every connected server, from any window of the client.
- Off, Esc is an ordinary key again: it closes the Server Config and Download
  Server Build windows and the rundown search box.
- Restore Defaults on the Hotkeys tab switches it off.

## Playout Hotkeys On Key Release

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

## Startup Crash Fixed

- **Fixed: the client could close at startup**, right after its window appeared,
  on some machines (Windows reports 0xC0000005 in Qt6Core.dll). Builds 281 to 288
  handed the Inspector undo a panel that was not made yet. Whether that crashed
  depended on what was left in the computer's memory, which is why one machine
  started fine and another never did, with or without its settings.

## Edit The Server Config

- **Edit a server's casparcg.config in the client.** A server's ≡ menu in Server
  Status has **Edit Server Config...**. Every setting the server reads is there,
  with a list to choose from wherever the server only takes certain values: video
  modes, keyers, colour spaces, log levels and so on.
- On the left: the settings pages (General, Folders and logging, Media scanner,
  OSC, HTML templates, FFmpeg, NDI, System audio, Flash), then the AMCP ports, OSC
  clients, the channels with their outputs and producers, custom video modes and
  Flash template hosts. **Add**, **Remove**, **Up** and **Down** work on them.
  Moving a channel renumbers the ones after it.
- Every output type: Screen, DeckLink (keyer, latency, pixel format, colour space,
  subregion, HDR metadata, VANC, ports in sync), NDI, System audio, FFmpeg,
  Art-Net with its fixtures, Bluefish.
- **Settings of server version** chooses which settings are shown: 2.4, 2.5 or
  2.6/master. It starts on the version the server reports. A setting a server
  does not read is shown only when the file already has it, and is marked.
- **Problems** lists what the server would make of the file before you save:
  - what would stop it from starting (an unknown video mode, a producer without
    a layer, two AMCP ports on one number, Art-Net fixtures past DMX channel 512);
  - which outputs it would skip (a second NDI output on one channel, NDI on a
    16-bit channel, an Art-Net output without fixtures);
  - what it would ignore.
- The video mode list holds the 41 modes the server really has. The example in
  the shipped casparcg.config names dci1080p and dci2160p modes that do not
  exist; the editor lists the real 4kDCIp ones and says so when a file uses the
  wrong ones.
- **Nothing it does not know is lost:** unknown elements, comments (including the
  reference block at the end of the shipped config) and newer settings stay
  where they were. **File as it will be saved** shows the exact text.
- **A setting on Default is left out of the file, never written empty.** The
  server reads an empty setting as empty rather than as its default, and for
  some settings that stops it.
- **Every save writes a dated backup** beside the file first
  (`casparcg.config.2026-10-20.bak`; a second one the same day adds the time).
  **Save and Restart Server** saves, then restarts the server and its scanner,
  which read the config only when they start.
- A server folder with no casparcg.config gets a working one to start from: one
  channel on screen, AMCP on 5250.

## Download A CasparCG Server Build

- **Download a CasparCG Server build from the client.** A server's ≡ menu in
  Server Status has **Download Server Build...**. It lists the stable releases,
  the pre-releases (tick *Show pre-releases*) and the newest five nightly builds
  of every branch (master, v2.5.x, v2.4.x). Choose one to read its release notes.
- **Every build goes into a new folder of its own**, beside the current one:
  `CasparCG Server 2.5.1`, `CasparCG Server master 2026-10-15 fe19ac0`. Nothing
  is replaced, so the running server is untouched and going back is a matter of
  pointing the server at the old folder again.
- **Checked before it is unpacked.** A release is checked against the SHA-256
  GitHub publishes for it. Nightlies have no published checksum, so they are
  checked for their full size and for being a zip. A download that fails a check
  is thrown away.
- **Keep this server's casparcg.config** (ticked when there is one): a dated
  backup, `casparcg.config.2026-10-20.bak`, is written beside the original
  first, then the config is copied into the new folder. The new build's own
  config is kept there as `casparcg.config.shipped`, to look up new options.
- Relative media, template, data and font paths in the carried config are
  pointed at the old folder, where their files are, and the window lists each
  one it changed. Absolute paths and everything else stay exactly as written.
- **Point the server at the new folder** (ticked by default) changes the server
  folder in Settings. If the old server is still running, the client then asks
  whether to stop it and its scanner and start the new ones. Nothing is stopped
  without that answer.
- The download runs while you keep working, and can be stopped by closing the
  window. Windows only.
- A server folder changed in Settings is now followed by the server menu without
  restarting the client.

## What's New In The Update Window

- **The update window says what is new.** Choose a newer build and the text
  under the list starts with **What's new**: every change since the build you are
  running, newest build first, so an operator a few builds behind sees all of it
  before installing.
- It is written when a build is published, from the changelog entries added
  since the previous published build. Builds published before this one have no
  What's new, and show their install notes as before.
- Rolling back to an older build shows that build's notes, not a What's new.
- The notes are shown formatted, with headings and lists, instead of as raw text.

## Reference Pictures On Rundown Items

- **Give a rundown item a picture of what it puts on air**, and hover over its
  row to see it. Useful for telling a run of lower thirds apart at a glance.
- **Two ways to add one:** **Choose...** in the new **Reference** row of the
  Inspector, or drop a picture file (PNG, JPEG, BMP, GIF) from Explorer onto the
  row in the rundown. **Clear** removes it.
- Rows with a picture show a small picture mark, so you can see which ones are
  worth hovering.
- **Every hover is the same size**: the picture is fitted into one 384 x 216
  frame, so a full-frame grab fills it, other shapes fit inside it undistorted,
  and small pictures are enlarged to match.
- The picture is saved inside the rundown file, so it travels with the rundown to
  any machine. It is scaled down to fit 480 pixels, about 30 to 60 KB each, and
  pictures with transparency keep it.
- Adding or clearing a picture can be undone. Undo keeps each picture once
  however many steps it is in, so a rundown full of pictures does not fill the
  memory.

## Codec And Resolution In The Inspector

- **A Media line in the Inspector** for a movie or still in a rundown: the codec,
  resolution, frame rate and scan, whether it has alpha, the audio, and the
  length. For example "Apple ProRes 1920x1080 25 fps · PCM 24-bit stereo 48 kHz
  · 0:30", or "PNG 1920x1080 · alpha".
- **It comes from the server's media scanner**, which already examines every
  file with ffprobe. The client opens no file itself, and a server on another
  machine works the same as a local one.
- The scanner has to be reachable on port 8000 of the server's address; if it is
  not, the line says so. A clip whose scan is not known shows its rate as "fps",
  and one with a known scan as "25p" or "50i".
- Answers are remembered for ten minutes, and forgotten when the Library is
  refreshed, so a clip replaced under the same name is described again.

## Rundown Timing And Back-Timing

- **A timing bar under every rundown.** It shows how long the rundown runs in
  total, and how much is left from the selected item to the end.
- **Type a hard out**, such as 21:00, and the bar shows when the rundown will
  end if it runs from the selected item now, and how far over or under the hard
  out that is, in red or green. The hard out is saved with the rundown. Clear
  the field to turn back-timing off. A hard out after midnight works for a show
  that starts before it.
- **Groups show their length** on the second line of their row. A group with its
  own Duration typed in shows both, for example "4:05 of 5:00".
- **What counts:** a movie or audio clip counts its length, or the Length set on
  it, less where it starts. Any other item counts its Duration setting. A group
  counts its own Duration if one is typed, which stands for the planned length
  of the segment, otherwise the items in it. Disabled items count nothing, and
  an item with no length or duration counts nothing either.
- The bar only works while its rundown is on screen, so rundowns in background
  tabs cost nothing.

## Undo For Inspector Edits

- **Inspector changes can be undone.** Ctrl+Z undoes a change made in the
  Inspector or the Simple Inspector, one field at a time: typing in a field is
  one step until you move on, and a click on a checkbox, list or arrow is a step
  for that field. The Undo menu names the item, for example "Undo Edit Opener".
- **Adding an item from the Library or the Add menu can be undone**, like a
  paste already could.
- Work on a field ends when you click another field, select another item, or
  start another rundown change such as a move or a delete. A list's popup or a
  data window opened from a field still counts as that field.
- Undo inside a text field you are typing in still undoes the text first, as it
  always has.

## As-Run Log

- **A record of what went to air.** Every play, stop, next, clear, pause,
  template play, update and invoke sent to a server is written down the moment
  it is sent, with the date and time to the millisecond, the server, channel,
  layer, and the clip or template name.
- **Nothing slips past it.** It is taken from the commands the servers receive,
  so it includes autoplay, items in groups, items with a delay (at the time they
  actually went), remote triggers, trigger banks, the Shotbox, Simple Mode and
  the Sheets panel. Shadow servers get their own lines.
- **One CSV file a day**, in the AsRun folder beside the client's logs, kept for
  30 days. It opens straight in a spreadsheet.
- **File > Export As-Run Log...** picks a day and saves a copy wherever you want
  it.
- A clip queued to follow the one playing is logged as "Queued" when it is sent;
  it goes to air when the clip before it ends, which the server decides.

## Four Fixes From The Gap Review

- **The manual and the Help window list the right keys.** Both had the function
  keys from F3 to F9 one place off: Load is F3, Pause/Resume F4, Next F5, Update
  F6, Invoke F7 and Preview F8, and Play Now has no key until you give it one.
  They also said Ctrl+D duplicates; it disables an item, and Ctrl+Shift+D
  duplicates. The Help window listed Alt+1 to Alt+5 for tabs, Ctrl+I/Ctrl+E for
  import and export, and Ctrl+F for fullscreen, none of which the client does.
- **Rotation items with "Trigger on Next" fire on Next.** With the box ticked,
  the item answered neither Play nor Next and did nothing. It now waits for Next
  like Opacity, Fill and Perspective do, and the setting is saved with the
  rundown; it was lost on every save.
- **Simple Mode keys go dark when their item is stopped or cleared.** A stop lit
  the key like a play did, so the tally showed the last key pressed rather than
  what was up. Clearing a whole channel darkens its key too.
- **Updating on macOS and Linux says what it can do.** Install and Restart used
  to be offered after the download and then fail, because it runs a Windows
  script. On those systems the window now checks and downloads, and says to
  install the file by hand.

## Shotbox Panel

- **A new panel for the normal layout**: add **Shotbox** in the layout editor.
  It holds up to eight items, each on a row with its own **Play**, **Stop** and
  **Next** buttons.
- **Drag items in** from a rundown or from the Library. The rundown keeps its
  items: the Shotbox takes its own copy, with the item's settings at the moment
  it was dropped. Editing or deleting the rundown item later does not change the
  Shotbox.
- **One Shotbox for the whole client.** It is the same whatever rundown is open,
  and it is still there after a restart.
- **Buttons behave like the rundown's.** A locked channel is refused, preview
  mode sends the item to the preview channel, the action is logged, and the
  Activity panel shows it. Next does what the item's own Next does, and nothing
  for an item that has none. A playing row is shown green until you press its
  Stop.
- Drag a row up or down to reorder it; right-click a row to remove it; **Clear
  Shotbox...** in the panel menu empties it.
- Groups and gateways cannot go in, because they only work inside a rundown.
  The status bar says so, and says when the Shotbox is full.

## Log Files Are Kept For 30 Days

- **The client's daily log files no longer pile up.** The client writes one log
  file a day and never removed any. Files older than 30 days are now deleted
  when the client starts and at midnight. Only the client's own daily logs are
  touched; anything else in the log folder stays.

## The Log Panel Keeps The Last 2,000 Lines

- **The HTTP and playout log panel no longer grows without end.** It kept every
  line since the client started - each HTTP response with the first 500
  characters of its answer, and a line for every playout action - so a client
  left running for days used more and more memory and drew the panel more
  slowly. It now keeps the last 2,000 lines and drops the oldest. Clear Log and
  "show last only" work as before.

## Rundowns With Linked Items Load Faster

Round 28 of the performance work.

- **A linked item copies itself to its partners once, instead of once per
  setting.** Loading a linked item sent its whole set of properties to every
  item it is linked with about twenty times over, each time writing them out
  and reading them back. That work is now done once, from the item's finished
  state, so linked items end up exactly as they did. Editing a linked item
  still updates its partners straight away.
- **A slow rundown open is written to the log.** If building the items of a
  rundown takes longer than 150 ms - opening a file, pasting, dropping, or
  undoing - the log records how long it took and how many items it was, so a
  slow open on a real show can be read back rather than guessed at.
- **Startup time is written to the log.** Every start records how long the
  client took to appear and how much of that was building the window, and the
  Inspector records how long its sections took when that is 100 ms or more. It
  says where a slow start actually goes.

## Movie, Audio And Recorder Rows Load Faster

Round 27 of the performance work.

- **Opening a rundown with many movie rows is quicker.** While a movie, audio or
  file recorder row loaded, each setting it read - channel, layer, trigger id -
  made it set up its time and progress display again from scratch, about four
  times per row. Measured at 500 movie rows, that was 180 ms where 35 ms does.
  The row now sets it up once, with its final settings.
- Checked and left as it is: every movie row on a layer hears that layer's
  playback updates, not only the one playing. Measured at 100 movie rows on one
  layer, that costs under a millisecond per second.

## Start And Stop Servers From Server Status

- **Each server in Server Status has a menu button beside Connect.** It starts,
  stops and restarts that server's CasparCG server and its scanner, and says
  which of the two are running right now.
- **It works on a server however it was started** - a shortcut, a startup
  script, or the client. A running server is recognised by the folder it runs
  from, so a second installation in another folder is never touched. The old
  Start and Restart buttons only worked on a server the client had started
  itself, and closing the client stopped it.
- **Starting or restarting the server starts its scanner too**, when the
  scanner is not already running. The scanner also has its own Start, Restart
  and Stop.
- Stopping and restarting ask first. The window keeps responding while a server
  stops; Restart used to freeze it for up to five seconds.
- **A server this client cannot control says so.** A CasparCG server started
  by another user, or running as a Windows service, appears in the process list
  but cannot be inspected or stopped by a client running as a normal user. The
  menu now says that instead of calling it "not running", and does not offer to
  start a second one on the same channels.
- The menu needs the server's executable, or its folder, set in Settings >
  Servers. Finding and stopping a running server works on Windows only, for now.

## Channel Locks Line Up

- The channel lock buttons in Server Status now sit in even columns under their
  channel numbers, on every server's row and on the All row.

## Server Messages That Clear Themselves

- **A server's error message goes away by itself once the server is fine.** A
  message like "501 CLS FAILED" used to stay up until something refreshed the
  library - a restart, a reconnect, Ctrl+R - and automatic library refresh is
  off by default. While a message is showing, the client now asks that server
  again every thirty seconds for the list it could not give, and the message
  clears as soon as the list comes back. Nothing extra is sent while no message
  is showing, or to a server that is not connected.
- **Each server's messages are its own.** With more than one server, a good
  answer from one used to clear a message about another that was still failing.
  Messages are now kept per server and cleared only by that server, and the
  message says which server it is about.
- The message shown is now always the newest one; with several standing, an
  older one could be shown instead.

## Thumbnails Arrive In Minutes, Not Half An Hour

- **New clips get their Library thumbnails much sooner.** The client asked the
  server for one thumbnail every two seconds whether or not the last one had
  come back, so a folder of a thousand new clips took more than half an hour to
  fill in. It now asks for the next one a quarter of a second after each answer.
  A thumbnail the server does not answer for is still given up on after two
  seconds, as before, so nothing is slower than it was, and the server is never
  asked more than four times a second.

## Template Preview That Shows The Template

The Preview panel's template rendering - turned on with Show templates in the
Preview settings - did not work properly. Four things were wrong with it:

- **It showed a corner of the graphic.** A template is laid out for its channel,
  1920x1080 almost always, and was shown at the size of the panel. The page is
  now laid out at the channel's size and scaled down to fit the panel, whole and
  centred.
- **Its data never reached the template.** Play and Update gave the template its
  data as a JavaScript object, but a CasparCG template's update() is written for
  what the server sends - a string of XML or JSON - so it could not read it and
  quietly did nothing. The data is now sent as a string.
- **It was not the item's data.** The preview used the sample values written into
  the template, not the fields filled in on the rundown item. It now sends the
  item's own fields, built the way they are sent on air: JSON or XML as the item
  is set, with its uppercase and line-break choices, or the stored data if the
  item uses it. A template selected from the Library, or an item with no fields,
  still gets the template's sample values.
- **Buttons pressed while the page loaded did nothing.** Play, Next, Update and
  Stop now wait until the page has finished loading, then run in order.

OGraf graphics are unchanged.

## One Click, One Inspector Update

Round 25 of the performance work.

- **Clicking a rundown item updates the Inspector once, not three times.** A
  single click told the Inspector, preview, meters and Simple Mode about the
  selection when the mouse went down - twice - and again when it came up, and
  each of them redid all of its work every time. The client's log showed one
  click taking three rounds of 120 to 180 ms. Repeats of exactly the same
  selection are now dropped, so a click does that work once. Selecting a
  different item, selecting several, choosing something in the Library, or
  switching panes always updates the Inspector as before.

## Dropping A Big Template Into A Rundown No Longer Stalls

Round 24 of the performance work.

- **Selecting a large template for the first time is quick.** The client's own
  log showed a pause of up to a second each time one of the big rolling
  graphics was dropped into a rundown. Those files are 18 to 28 MB, and all but
  about 2 KB of that is images embedded in the page - yet the client read and
  searched all of it to find the template's functions and its sheet connection.
  It now leaves the embedded images out of that search, which finds exactly the
  same things in a fraction of the time. Reading field defaults from a template
  still reads the whole file.

## Gateways Redraw Only When Something Changed

Round 23 of the performance work.

- **Gateway items no longer rebuild their buttons for nothing.** An AutoPlay,
  Focus or Command gateway threw away and recreated its exit buttons - and made
  the whole rundown lay itself out again - every time anything was pasted or
  dropped, as it loaded, and every thirty seconds when it had a time condition,
  even when its buttons would come out exactly the same. It now only rebuilds
  when its exits, its selection, its place or its width change.

## Rundown Rows Restyle Only What Changed

Round 22 of the performance work.

- **Opening, pasting and undoing restyle less.** As each rundown row was built
  it set its channel badge colour twice, its label's disabled look, and its
  server name's colour - almost always to exactly what they already were, and
  each one costs a small restyle. Those are now skipped when nothing changes,
  which adds up to a noticeable share of the time to open a large rundown.

## Quieter Clicks And Progress Bars

Round 21 of the performance work.

- **Clicking a template that reads a Google Sheet no longer searches the disk.**
  Every such click went through every template folder looking for sheet
  projects, reading each project's settings file twice. The projects already
  found are used now; the folders are searched again only for a project not
  seen before, or when Refresh is pressed.
- **Activity progress bars redraw only when they move.** A playing item's bar
  redrew for every frame of the clip, even when the filled part had not moved a
  single pixel. It now redraws when it visibly changes, and still glides.

## Small Things That Added Up

Round 20 of the performance work.

- **A server name that does not resolve no longer stalls the client.** With a
  server entered by name rather than address, and no DNS to answer, every item
  in a rundown asked again and waited for the answer. A failed lookup is now
  remembered for thirty seconds before it is tried again.
- **Status messages stay up for their full three seconds.** Each message
  started its own timer to clear the line and earlier ones kept running, so a
  message that arrived just after another could vanish almost at once.
- **Auto-save writes each rundown once, and only when it changed.** It worked
  the rundown out twice every time, and rewrote a recovery copy that was already
  up to date.

## Rundowns Load With Fewer Database Queries

Round 19 of the performance work.

- **Servers and video formats are read from the database once.** Every
  rundown item looked up its server and that server's video format - to show
  delays and durations in frames - two to four times while a rundown opened,
  and a still with a duration did so five times a second while it played. With
  a large rundown that was thousands of queries per open, paste or undo. The
  answers are now remembered, and read again as soon as a server is added,
  changed or removed.

## Less Going On In The Background

Round 18 of the performance work.

- **The Performance panel only measures while it is on screen.** It took a
  snapshot of every process on the machine every two seconds for the whole
  session, whether or not the panel was part of the layout.
- **Pressing Connect on a server that is down no longer piles up retries.** Each
  press started another loop retrying every five seconds, all running at once
  until the server came back. A server now has one pending retry at most. The
  same goes for newsroom connections.
- **A machine without a GPI box stops hammering its serial port.** The client
  tried to open the port three times a second for as long as it ran. It now
  waits longer between tries, up to five seconds, and still picks the box up
  when one is plugged in.

## Adding A Server Leaves Other Rundown Items Alone

Round 17 of the performance work.

- **Adding or reconnecting a server only touches the items that use it.**
  Every item in every open rundown reacted to every server being added - at
  startup, and whenever closing Settings brought a server in - by re-checking
  its connection and rebuilding its OSC subscriptions, and resetting its time
  display while it did so. With several servers and a large rundown that was
  thousands of rebuilds, and a playing item's progress display could jump. Now
  an item only reacts to its own server.
- **Opacity items no longer multiply their work on a flaky connection.** Each
  time a server connected or disconnected, an Opacity item doubled the number
  of times it would handle the next change. It now handles each change once,
  like every other item.

## NDI Viewers Off The Interface Thread

Round 16 of the performance work.

- **NDI viewers no longer tie up the interface.** Every frame from every NDI
  source was resized to fit its tile by the part of the client that also
  handles clicks, keys and redraws - about 5 ms a frame, so four viewers at
  full frame rate used most of its time and the client felt sluggish with the
  NDI panel open. Each viewer now resizes its frames on its own background
  thread, and the interface only puts the finished picture on screen. The
  picture is the same.

## A Big Media Server Refreshes Without Freezing

Round 15 of the performance work.

- **Refreshing a library with thousands of clips no longer freezes the client.**
  On every refresh the client compared the server's list of media, templates,
  stored data and thumbnails against its own library by checking every item
  against every other item. With 10,000 clips that took about fourteen seconds,
  with the whole interface frozen, for each server, on every refresh. It now
  looks names up directly and takes a few milliseconds. What is added, removed
  and updated is exactly the same.

## A Lighter Activity Panel

Round 14 of the performance work.

- **Finished items fade out without keeping the client busy.** When an item
  finishes, its row in the Activity panel fades to grey over twenty seconds and
  then away. That fade was redrawn sixty times a second, re-rendering the whole
  row each time - measured at about ten percent of the interface's time with a
  handful of rows fading together. It now moves in small steps five times a
  second, which looks the same and costs about a twelfth as much.

## Sheet Data Through An Internet Outage

- **The last rows read from each sheet tab are kept, and used when the internet
  is gone.** Build 249 let those copies go after ten seconds; 250 keeps each
  tab's last copy for 24 hours. And they now do the job they are kept for: when
  the cache service and the sheet both fail to answer, the Inspector shows the
  last rows it had for that tab, if they are under 24 hours old, instead of
  "Sheet unreachable" - labelled as a cached copy, with how old it is.
- The cache on disk that templates read through was never affected: it is only
  emptied by the Clear button in Settings.

## No More Memory Pile-Ups From NDI Or Sheets

Round 13 of the performance work.

- **NDI viewers can no longer fill memory with waiting frames.** Every video
  frame from an NDI source was copied in full - about 8 MB for HD - and queued
  for the screen, with no limit on how many could wait. Whenever the client
  was busy for a moment, frames piled up by the hundred megabytes. A viewer
  now skips a frame while the previous one is still waiting to be drawn, so
  at most one frame waits and the picture is always the newest one the
  screen can keep up with.
- *(Build 249 also released old sheet copies after ten seconds. That was
  undone in 250: those copies are there for internet outages - see below.)*

## Quieter When Nobody Is Looking

Round 12 of the performance work.

- **Hidden audio meters stop animating.** Each meter worked out its fall 25
  times a second even when its panel was collapsed, not placed or behind
  another tab. The timer now pauses while the meter is hidden; when it comes
  back it shows the level it would have fallen to, because the fall is timed by
  the clock rather than counted.
- **Firing from Simple Mode restyles only the keys that changed.** Every key's
  tally light was restyled on every fire; now only the key that lights up and
  the one that goes dark are.

## The Missing-Media Check Stops Asking Twice

Round 11 of the performance work.

- **Opening a rundown looks at the disk less.** The warning for missing media
  checks each item against the server's Library and against the media folder.
  It looked in the folder even when the Library already had the item - up to
  thirteen file lookups for a clip name without an extension, per item, which
  on a network share adds up to a noticeable pause on a big rundown. The folder
  is now only checked for items the Library does not have. Which items get the
  warning, and what it says, is exactly the same.

## NDI Only When The NDI Panel Is Used

Round 10 of the performance work.

- **A layout without the NDI panel no longer loads NDI.** The panel started the
  NDI runtime and a network search for NDI sources as the client started,
  whether or not the panel was placed anywhere, and kept searching for the
  rest of the session. It now starts the first time the panel appears. With
  the panel in the layout nothing changes; without it, NDI is never loaded.

## A Sheets Panel That Stays Where You Left It

Round 9 of the performance work.

- **The Sheets panel no longer redraws a sheet that has not changed.** On every
  poll it cleared the table and rebuilt every row and every row's buttons, even
  when the sheet was exactly the same - and clearing the table scrolled it back
  to the top and dropped the selection, every few seconds. Now an unchanged poll
  leaves the table alone, so it stays where it was scrolled; a real change in
  the sheet is drawn as before, and so is anything done in the panel itself.

## Channel Changes Touch Only What Is On Screen

Round 8 of the performance work.

- **Changing an item's channel no longer refreshes every open rundown.** Each
  tick of the Inspector's channel box rebuilt the group summaries and layout of
  every rundown tab, including the ones hidden behind others. A hidden tab now
  catches up when it is shown, so with several rundowns open, scrolling through
  channels stays smooth.
- **Group channel badges only restyle when they change.** The badge used to be
  restyled on every refresh even when its colour and text were already right.

## Undo That Does Not Eat Memory

Round 7 of the performance work.

- **Undo history takes about seventy times less memory.** Every move, delete,
  drag, group and paste keeps a copy of the rundown from before and after, and
  each tab remembers fifty of them. For the largest rundown on the test machine
  that was around 100 MB of memory for one tab's undo history; the copies are
  now stored compressed, about 1.4 MB for the same history. Undo and redo work
  exactly as before, a millisecond or two slower at most.

## Opening A Rundown Leaves The Clipboard Alone

Round 6 of the performance work.

- **Opening a rundown no longer goes through the clipboard.** The client used
  to copy the whole rundown onto the Windows clipboard, paste it into the tab,
  and put the previous clipboard text back. Every opened rundown ended up in
  Windows clipboard history (Win+V), and if another program - a remote desktop
  session, a clipboard manager - was holding the clipboard at that moment, the
  tab could be filled from whatever was there instead. Rundowns opened from a
  file or a URL are now read straight in.
- **Inserting a saved preset keeps what you copied.** It used to replace the
  clipboard with the preset and never put it back.

## Rundowns Open With Less Restyling

Round 5 of the performance work.

- **Each rundown row is styled once when a rundown opens, not twice.** A row
  set its background colour when it was created and again when its saved
  colour was read - usually the same colour both times - and each time
  restyled the row and everything in it, about two milliseconds a row under
  the client's style sheet. The second, identical styling is skipped, which
  takes roughly a second off opening a 500-item rundown.
- The flash when an item fires was measured too, and is already cheap - about
  two milliseconds a flash - so it is left as it is.

## A Library That Fills In An Instant

Round 4 of the performance work.

- **The Library lists fill about forty times faster.** Videos, images, audio,
  templates and stored data were each put into their list one row at a time,
  with the list redrawing its bookkeeping for every row. Measured with 10,000
  clips, filling a list took well over two seconds - on every library refresh,
  every filter change and every server reconnect - and now takes about fifty
  milliseconds. The rows, their order and their columns are the same.
- **Sorting by date, size or length is quicker too.** Each clip's sort values
  are worked out once instead of on every comparison: 10,000 clips by length
  went from about 400 ms to about 25 ms, in exactly the same order.

## A Quicker Inspector On A Big Library

Round 3 of the performance work.

- **Selecting an item no longer reloads the whole library into the Target
  list.** Every selection ran the full library query for that server and added
  its names one at a time. Measured on a 10,000-file library, that was 60 to 95
  ms per fill, and one click can fill it up to three times. The names are now
  kept per server and added in one go, about 2 ms, and are read again when the
  server's media or templates change.
- **A slow selection is written to the log.** If selecting a rundown item still
  takes 40 ms or more, the log says how long, so the next round is decided on
  real numbers from a real machine.

## Fewer Leftovers: Dialogs, HTTP Items, Thumbnails

Round 2 of the performance work.

- **Dialogs are freed when they close.** Settings, About, Help, Open Rundown
  From URL, Save as Preset, the device and OSC output editors and the key/value
  editors each left a complete copy of themselves behind every time they were
  opened, for as long as the client ran. A left-behind Settings dialog stayed
  connected to the relay and publisher, updating widgets nobody could see.
- **HTTP GET and POST items reuse one connection manager.** Each request made a
  new one. Firing an item a second time before the first request answered also
  cancelled the second request and logged the answer under the wrong address;
  both requests now complete and are logged as themselves.
- **The thumbnail fetcher no longer spins on a missing server.** A thumbnail
  queued for a server that was removed, or a shadow server, was looked at again
  every two seconds for as long as the client ran.

## Faster Clicks, Refreshes And Rundown Loads

The first round from a performance audit of the whole client: the changes that
remove the most repeated work for the least risk. Nothing about what the client
does changes.

- **Settings are read once.** The client asked the database for a setting more
  than two hundred different ways - on every item fired, every selection change,
  and several times for every rundown row built - and each ask was a query. They
  are now answered from memory, kept up to date by the one place settings are
  saved.
- **A library refresh no longer rebuilds the Library for nothing.** After every
  refresh of every server, a thumbnail pass with nothing to fetch still told the
  Library to clear and refill all its lists two seconds later, losing the
  selection. It now only does so when there is something new.
- **The log file stays open.** Every log line used to open the file, append and
  close it again, from several threads at once. It is now kept open and written
  one line at a time, still one file per day, still flushed after each line.
- **Rundown rows no longer load a thumbnail nobody can see.** Movie, still and
  image-scroller rows hide their thumbnail, yet each one read it from the
  database, decoded it and kept it - and the whole image again as a tooltip.
- **The database has indexes** for settings and library lookups (migration
  260), and the thumbnail lookup now matches the item's own server instead of
  any server with a file of that name.

## Choose A Build, Roll Back, And A Download That Is Not Forgotten

**Check for Updates lists every published build**, newest first, each marked as
newer, the one running now, or older. Choosing an older one rolls back: it is
downloaded, checked against the release's checksum and installed exactly like an
upgrade, and the confirmation says it is a rollback and what happens to settings
- the older build opens the same database and ignores what newer builds added.

**Put Back Previous Build** undoes the last install without a download. Every
install keeps the build it replaces beside the installation; this copies it
back, and keeps the build that was running in its place, so pressing it again
goes forward again. Each install now also notes which build it kept, so the
button can name it, and copies the settings database beside it as it was before
the new build first opened it.

**A download is remembered.** Closing the window after downloading used to lose
it: the next time the window opened there was nothing to install until the
package was downloaded again. A verified download now leaves a small note beside
the package, and the window offers Install and Restart as soon as it opens. The
package is checksummed again before it is installed.

The download also no longer sits in memory whole before it is checked: it is
written to a part file and hashed as it arrives, and a part file that does not
match is deleted.

**Help has a Bug Report submenu**, with Collect a Bug Report and a note that it
works on Windows only for now: the report reads the Windows event log and crash
folders and zips with PowerShell.

## Where A Dropped Item Lands

Dragging an item within a rundown sometimes put it at the bottom of the list
instead of where it was let go. The original client did this too, and the
reason is in how Qt reports a drop to a tree: it names a container and a row,
and only a cursor in the middle of a row names that row. A cursor in the top
or bottom margin of a row names the row's container instead - for a top-level
row, the root - and the rundown, which pastes after its current item, made
that container current and pasted after nothing: the end of the list. Tall
rows made the middle wide and the margins narrow, which is why it was
"sometimes".

The drop now reads the cursor itself and places by one rule. The **upper
half of a row lands the item before it; the lower half lands it after**. The
lower half of an open group with items in it lands the item first inside the
group. Past the last row is the end of the list. The blue indicator line is
drawn by the same rule - on the row's top edge when the item will land before
it, its bottom edge when after it - so the line shows where the drop will
go, and it is now possible to drop something at the very top of a rundown.
Library drops, preset drops, Ctrl-drag clones and drags from the other pane
all place the same way. The rule is tested on its own.

## The Rolling Graphics, Read In Forty Milliseconds

Build 230 stopped reading the rolling graphics on selection and remembered
the ones it had read, and they were still slow: the first selection of each,
every Refresh of a sheet binding, and the debug-data import all paid the
twenty seconds once more. So the read itself was measured, step by step, on
the real 28 MB file. Opening it, reading it and decoding it takes 40 ms. The
six regular expressions the client runs over it take under half a second
together. The twenty seconds were one call: `QTextStream::readAll()` on the
open file, which grows its buffer and re-decodes as it goes and takes 10 to
24 seconds on 18 to 28 MB.

Every reader of a template or project file now reads it in one piece: the
Invoke section's function scan, the Inspector's debug-data import, the
sheetConnection declaration, the preview's template fields and the three
readers of `project.js`. With the read that cheap the 4 MB gate from build
230 is raised to 64 MB, so the rolling graphics are scanned on selection
like any other template - once, and remembered - and Discover Functions and
the debug-data import work on them without the wait. A harness reads a 28 MB
file and fails if it takes more than three seconds.

## The Twenty-Second Hang On The Rolling Graphics

Selecting one of the Dreamforce rolling graphics froze the client for twenty
seconds, then again a moment later. No preview setting changed it, because it
was never the Preview panel: those templates are self-contained pages with
their images embedded, **18 to 28 MB of HTML each**, and the Inspector's Invoke
section read the whole file, decoded it, and ran three regular expressions
over it to learn the template's functions - on every click.

A template is now scanned once per file and remembered while the file is
unchanged, and a file over 4 MB is not scanned on selection at all. The
status bar says so, and **Discover Functions** scans it on purpose. Every
ordinary template is under 100 KB and is unaffected either way.

## Two Small Things The Log Showed

A rundown opened from a repository URL keeps a newsroom connection to that
host for the life of the tab, and it tried to connect **every five seconds
while the previous attempt was still pending** — Qt refused each one with a
warning, and the log filled with them. A new attempt now starts only when the
socket is idle; the timer still runs, so a host that never answers keeps being
tried, just not on top of itself.

And a CasparCG server named by hostname rather than IP was looked up with a
blocking DNS call on the interface thread every time an OSC filter was built
for it — on every selection of a movie or audio item. It is resolved once and
kept for as long as the address stays the same. Servers named by IP, which is
nearly all of them, were never affected.

## The Preview Panel Is Legacy Again, By Default

The newer preview opened something on every click: a web view for a template,
the clip in a player for a movie, and the clip's audio in a decoder for the
meters. That is what made selecting an item lag, and one clip with no audio
track is what took a venue's client down in 222. Legacy mode — the thumbnail
the server made, and nothing else — is the default again. And it now means it:
the movie path used to open the clip in the player even in legacy mode, which
is where the lag came from on machines that thought they had turned it off.

**Settings → Preview** is one switch and its parts. *Legacy preview* is on by
default. Untick it and choose what the panel opens: the real image for stills,
the clip for movies, templates rendered in the panel, audio meters. All four are off
until you turn them on: by default the panel reads no file, no clip and no
template.

**This build resets the preview settings once**, so a machine where the dialog
had already saved the old defaults comes up legacy too. Turn the parts back on
in Settings if you want them on that machine.

## Two Things That Got In The Way

### A rundown's tab can be dragged to the other pane

In split view, dragging a tab towards the other pane looked like it slid under
it and was lost. It was: a tab bar only moves a tab within itself, and past
its edge the tab simply stopped being drawn. The only way across was *Move to
Other Pane* in the tab's right-click menu.

Now, once a tab is dragged out of its own bar, it travels with the cursor and
can be dropped anywhere on the other pane — its tab bar or its rundown. Over
its own pane the cursor says no and letting go does nothing. Reordering within
a bar is exactly as it was. Dragging the last tab out of a pane closes the
split, the same as moving it from the menu.

### A locked rundown can be dragged from

A locked rundown refused to be dragged *from* at all, which read the lock the
wrong way round: the lock protects the locked rundown, not the one the items
are going to. Items can now be dragged out of a locked rundown into another;
what lands there is a copy, the locked rundown keeps its own, and the status
bar says so. Dropping into a locked rundown is still refused, as before.

### The lock stopped spreading

A rundown's lock was a broadcast: when a locked rundown became active, every
other rundown in the window took the lock too — which is why dropping into
the other pane was refused with a blocked cursor — and any paste into a normal
rundown unlocked every locked one. Each rundown now owns its lock: set by
*Lock Rundown*, or by the repository rundown pasted into it, and touched by
nothing else.

### Settings no longer rebuilds the window for nothing

Pressing OK in Settings tore the whole window down and built it again, every
time — change a hotkey or paste a token and every panel flickered and the
layout you were looking at was rebuilt into itself. The rebuild now happens only
when a layout setting actually changed between opening the dialog and pressing
OK: column order, which panel sits where, sizes, spans, collapsed state, empty
panels, in either mode. Anything else, and the window stays exactly as it is.

## A Master Client Can Push Its Edits Back

Everything a venue plays comes from the source, so an edit made on a venue
machine was lost on the next poll unless somebody carried it back by hand. Now
one client can be a **master** and send its own edits to the GitHub repository
every venue pulls from.

It is deliberately narrow, and each limit is the point:

- **Only from a button, never on its own.** *Settings → Templates → Push From
  This Client → Push my changes…* is the one way a push starts. Nothing pushes
  on save, on a timer, or on a poll — the source feeds every venue, and a push
  from a venue floor has to be meant, every time.
- **A second token.** The pull token is read-only and stays that way. A master
  needs a *write token* — one more fine-grained token with Contents: read and
  write — that only its operator holds. Push with the pull token and GitHub
  refuses; the client shows the refusal and the repository is untouched.
- **It shows what will go and asks for a message first.** The files that differ
  are listed, the operator types the commit message, and nothing is sent until
  they press OK. The commit is authored as the machine, so the history says
  which venue changed what.
- **Never a deletion, never `project.js` or `extensions.json`, and only the
  packs this client follows** — the same three rules as a pull and a push, in
  the other direction.
- **Refuses if behind.** If the repository holds files this machine has not
  pulled yet, the push says so and stops: pull first, then push. And the branch
  is moved without force, so a push that landed in between is never overwritten.

Under the hood it is one commit through GitHub's Git Data API — blobs, a tree
on top of the current one, a commit on top of the current head, the branch
moved — with no git on the machine. Every blob GitHub stores is checked against
the digest computed here, so a file that did not arrive whole is not committed.
Tested end to end against the mock, which now has the write half of the API.

## The Refusal Banner Now Goes Away

The **Server Status** banner that says the server refused a listing — added in
218 so an empty Library would at least say why — was shown and never hidden.
After the `_media` fix the server scanned fine, the Library filled with 169
templates and 9 videos, and the banner went on saying it could not, until the
client was restarted. And while it sat there, the next real refusal had nothing
left to catch the eye.

Each refusal is now kept by the command that was refused, and clears when that
same command succeeds again: a `CLS` failure goes when a media listing comes
back, a `TLS` failure when a template listing does, and so on — one cannot clear
the other, so a server that lists media but not templates keeps saying so. A
refusal of anything that is not a listing clears on the next successful listing
of any kind, which is proof enough the server is answering. When more than one
is standing, the banner shows the newest and the tooltip lists them all.

## Pick The Packs From A List

**Settings → Templates → Packs** was a field to type folder names into — the
exact names of folders at a source nobody at the venue can browse. Get one
letter wrong and the client quietly followed nothing.

It is a list now. **Get packs** asks the source what it has — the same request a
poll makes, but it installs nothing, sends no check-in and leaves the last
poll's summary alone — and each pack is a row to tick. A relay says the version
and how many files; a repository says how many files. A pack the source assigns
to this machine is marked as such, and the line underneath says plainly whether
the source's assignment or the ticks decide, because both exist and only one
wins.

What is saved is the same as before: the ticked names, so nothing that read the
old field changed. A ticked pack the source no longer lists stays in the list
and says so, rather than vanishing — a pack that arrives next week is a reason
to have ticked it. Nothing ticked still follows everything.

One rule now decides what counts as a pack in a repository tree, for the
listing and the pull alike: the first folder of a path, unless it starts with a
dot or fails the path rule. Tested on both routes; breaking that rule fails
both.

## A Video With No Sound Took The Client Down

A client at a venue died the moment the operator selected a video in the
Library. Reproduced here: Windows recorded an access violation inside Qt's
FFmpeg media plugin, two seconds after the log stopped.

The clip was a VP9 background loop with **no audio track**. The Preview panel
opens every selected movie twice — once to show it, once to decode its audio
for the meters — and Qt 6.5.3's audio decoder faults, rather than errors, on a
file that has no audio to decode. A small harness in `tools/` opens a file with
each of the two in a process of its own and named the guilty one by exit code.

It never mattered that the panel was hidden on that machine. It is built and
listening whether or not the layout shows it, so a venue with the Preview panel
out of sight was still decoding every selected clip, invisibly, until it found
one it could not.

Now the audio decoder is not started until the player has opened the file and
reports an audio track. A silent clip shows no meters, which is what it showed
before. A hidden panel keeps the selection and does nothing until it is shown.
And a clip the backend cannot open says so in the panel, in the backend's own
words, instead of staying blank.

Until a venue has this build: **Settings → Servers → clear the Media path**, and
the panel opens nothing.

## Four More Off The List

The next four from the bughunt — the ones that let somebody do what they should
not, or turn one slip into lost data. One more from that group is left as it is
on purpose: the OSC WebSocket accepting any origin may be how a remote control
page is meant to reach the client, and that is a venue's call, not this build's.

### Bypass could be flipped from the guest Wi-Fi

The sheet cache the client hosts answers on every interface, and `/bypass?on=1`
took no token. Bypass is written to the database, so one URL from anything on
the network turned a venue's cache off until somebody noticed it had gone quiet.

Reading the state is still open. Flipping it now has to come from the machine
itself — the URL the settings label promises still works there — or carry the
template push token. An unset token never matches, the same rule as a push.

`/strain` stays open on purpose: other clients report through it, and it writes
nothing to disk.

### Cancel now cancels

**Test** and **Check now** in Settings write the typed values first, because the
client reads its address and token from the database when it runs. That made
Cancel a lie. The check-in Test exists to say *that is the UPLOAD token — swap
it*; press Cancel after reading that and the venue was holding the upload token,
persisted, behind a dialog that said nothing had changed.

The values are kept from the moment Settings opens, and Cancel puts back any a
test changed. OK writes the fields anyway, so nothing there is different.

### No did two jobs

After a crash, the recovery prompt asked once, Yes or No, for every rundown at
once — and No deleted all of the copies without saying it would. Three rundowns
open, one reflexive No, three recovery files gone.

It has three answers now: **Open**, **Delete**, **Not Now**. Only Delete removes
the copies, and the text says so. Escape and the close box are Not Now, which
keeps them on disk and asks again at the next start.

### A refresh that failed left the Library empty

A Library refresh deleted the old rows, inserted the new ones, and committed —
whether or not the inserts had worked. That is exactly what the migration bug in
216 looked like from the outside: 215 rows deleted, 215 inserts failed, commit,
empty Library. A stale Library still plays; an empty one does not.

All three refreshes — media, templates, data — now count what failed, and on any
failure roll back and keep the rows they had, with one line in the log saying so.

## Four That Take A Machine Down

An eight-pass read through the code turned up thirty things worth writing down.
These four are the ones that end a session or stop a machine being set up, and
they are fixed in this build. The other twenty-six are recorded and open.

### One stray packet ended the client

The client listens for OSC on two UDP ports, on every interface, by default:
3250 for control, and 6250 for the stream the CasparCG server sends back. The
library that parses those packets throws on anything malformed — a length that
is not a multiple of four is enough, and so is an empty datagram. Nothing caught
it, and an exception leaving a thread is not an error dialog, it is the process
ending.

So a port scan ended the client. So did one truncated frame from the server.

Both listeners now drop what they cannot parse and carry on, and the OSC thread
has a backstop underneath that. A valid message still arrives — the test checks
that too, because a guard that swallowed everything would have passed the rest.

### Simple Mode keys pointed at items that no longer existed

Simple Mode and the rundown cannot be on screen at the same time, which is what
made this survivable for as long as it was. The grid holds pointers to rundown
items, and a drag in the rundown deletes an item and builds a new one. Come back
to the grid and a key could be pointing at something already deleted — whenever
the signal that says *the rundown changed* had not fired. One path never fired
it.

The grid now rebuilds every time it is shown, and the path that deletes items
while the grid is visible — a repository update arriving — announces itself.
Keys keep their slots, so nothing moves on screen.

### A broken rundown file ended the client too

Opening a rundown is a paste: the file goes through the clipboard and into the
same parse the clipboard uses. There was no guard anywhere on it. A truncated
file, a hand-edited one, a file from a newer build holding an item type this one
does not know, or Ctrl+V with ordinary text in the clipboard — each of them
ended the client from inside the event loop.

All six places that parse rundown XML now go through one guard, an unknown item
type is skipped rather than followed, and **Open** says what was wrong with the
file instead of the window disappearing.

### A new venue could never finish its first pull

A pull was capped at 500 files, and past the cap it refused the whole thing. A
venue following two real packs is over that on its first pull, so it was told
the source offered more than one poll would take — every fifteen minutes,
forever, installing nothing. The cap was reached by exactly the machines that
needed the pull most.

The cap is a batch now. It installs its 500, says what is left, and takes the
rest on the next poll. A pack it has not finished is kept out of its check-in,
so the estate view cannot show a half-installed pack as current. Genuinely
absurd trees — over 5000 files — are still refused outright.

**Two of these four have no automated test.** The Simple Mode and rundown fixes
live in window code the harnesses here cannot reach, and were checked by reading.
The other two are covered, and the batching test was verified by breaking it.

## A Test For Reporting Back

**Settings → Templates → Report Back To A Relay** has a **Test** button. It
reaches the address with the token, writes nothing, and says what answered.

It can tell the two relay tokens apart. Paste the upload token where the download
one goes and it says so, rather than *ok* — because a venue holding the upload
token could write templates to every other venue, which is the thing the two
tokens exist to prevent. The field is now called **Download token** and says which
line of `relay.php` it comes from; "report token" told you nothing about which of
the two it meant.

And a client pulling from GitHub **reported nothing at all** until build 215. The
pack versions a check-in is built from were only ever filled in on the relay
route, so the report bailed out before sending on the one route the override was
made for. The estate view stayed empty, the client said *already up to date*, and
both were true. Fixed, and tested against a mock that records what it is posted.

## When The Server Refuses

`501 CLS FAILED` is a CasparCG server that is up, answering, and unable to scan
its own media folder. It returns nothing, the Library is empty, and until this
build the client said nothing — the failure was parsed, delivered, and dropped,
because a reply's command name was only read for the codes the parser expected.

**Server Status** now shows what the server refused, in the words it used, and
for a `501` on a listing, what it usually means: a stale `_media` cache in the
server folder. Stop the server, delete `_media`, start it again. Hidden until
something fails, so a healthy machine sees nothing.

## The Database That Never Moved

The Library went empty. The log said `no such column: l.Size`.

**Thirty migrations — every one since build 192 — were never in the binary.** They
were on disk and listed in `Core.qrc`, and the build reads neither: it builds the
resource from a list in `CMakeLists.txt` that stopped at 228. The upgrade loop
asked for each, got nothing, and stepped over it. So named layouts had no table,
the Library had no size or date to sort by, and every setting added since then
was missing — while the code assumed the schema had all of it. The check meant to
catch this read `Core.qrc` too, and said everything was fine.

The check now reads the list the build uses. Turning the migrations on then
exposed two ways they would have stopped the client dead: a semicolon inside a
SQL comment splits a script mid-sentence (two migrations and `Schema.sql`, which
builds every *new* database, had one), and a fresh install builds everything
from `Schema.sql` and then runs migrations that add it again. Both handled, both
verified — against a copy of a real database and against a brand-new one.

**First start after this build migrates thirty versions at once.** A short pause.
The Library then refills on the next refresh from the server — the rows were
deleted by every failed refresh before, so a correct schema is not by itself
enough; the server has to be asked again.

## Updating The Client Itself

Templates got a distribution route years before the thing that plays them did. A
venue ran whatever was copied onto it, the title bar said `build 206` to nobody in
particular, and finding out what an estate was running meant visiting every
machine.

**Help → Check for Updates** asks a repository what it has published, says whether
it is newer than what you are running, and will fetch and verify it.

It is deliberately smaller than the template route, and the difference is the
point:

| | Templates | The client |
|---|---|---|
| Checks | every 15 minutes | when somebody presses Check |
| Installs | itself | never |

A template is a file the server reads. The client is the program running the show,
on a machine that may be on air — and Windows will not overwrite a running
executable anyway. So it fetches, verifies, and **stops**: the package is left in an
`updates` folder beside the application, the folder is opened, and the person
standing in front of the machine chooses the moment.

**Nothing is verified on trust.** The release publishes a `SHA256SUMS.txt` and a
download that does not match it is thrown away without being written, so there is
never a file left sitting there that somebody could install by hand later. A
release with no checksums file is refused rather than downloaded.

**There is nothing to set.** The source is fixed in the build and shown read-only
in Settings, so Check for Updates works out of the box.

That is a security boundary rather than a convenience. A template is a file the
server reads; a build is a program that runs on the playout machine with the
operator's privileges. A text field would let anyone who can open Settings point a
venue at any repository at all — and **the checksum would not catch it**, because
it verifies the download against the sums file published beside it. That proves
the bytes arrived intact and says nothing whatever about who built them.
Provenance has to come from the list being fixed, not from the file being hashed.

A stored source that is not on the list is ignored rather than obeyed, and the
dialog says so rather than falling back in silence.

### Which build is every venue on

The check-in now carries it, so the push tool's estate view can say:

```
SEVILLE       b205   3m ago    current  (updated 12d ago)
MARSEILLE     b198   2h ago    behind on SEVILLE
NANTES        -      6d ago    current
```

`-` is a client too old to report it. An estate running four different builds is
worth seeing before somebody spends an afternoon reproducing a bug that was fixed
in one of them.

### Publishing a build

`tools/publish-build.ps1` turns a build you just made into a release. It reads the
version and build id **out of the tree that was compiled**, not out of your
checkout, so a tag can never claim a build that does not match the binary, and it
refuses to overwrite a published tag unless told twice — a venue may already be
running what is under it.

Tags are `v2.3.1-206`, and **the build is the part that matters**: upstream's
version has moved three times in as many years while this fork is on its two
hundredth build. A tag that cannot be read is treated as unknown rather than as
version zero, and is never offered as an update.

See [tools/UPDATES.md](tools/UPDATES.md).

## A Check-In That Says Something

A client reported to its relay after **every poll** — four times an hour, forever,
whether or not anything had happened. The report carries no timestamp of its own
(the relay stamps arrival), so a machine that was simply up to date sent
byte-identical bytes every fifteen minutes and the relay wrote the same record
each time.

It now reports **when what it holds actually changes**, and otherwise on a slow
heartbeat: **Settings → Templates → Report at least every**, twelve hours by
default.

The split is the point. Two questions were being answered by one message, and
only one of them changes when an update lands:

| | Answered by |
|---|---|
| What does this venue hold? | the change report, immediately |
| Is this venue still reachable? | the heartbeat, within its interval |

Reporting only on change cannot answer the second, because a venue that is
healthy and idle and one that fell off the internet a fortnight ago both say
nothing. That is why the heartbeat is there, and why setting it to zero leaves
that question genuinely unanswered rather than just making things quieter.

**A failure is a change.** The result and the failure count are in the report, so
a venue that starts failing is heard on its next poll, not at the next heartbeat.
The heartbeat is not how fast you hear about a problem — it is what separates
*fine and idle* from *gone*.

The relay now keeps **two timestamps** instead of one, and the estate view reads
`SEVILLE   3m ago   current  (updated 12d ago)`: last heard from, and last
actually took something. An older relay, or an older client, simply does not have
the second and the line reads as it always did.

### A GitHub token is no longer sent to a relay

**Report token** used to fall back to the pull token when left empty. That is
right for a venue that pulls from a relay and reports to the same one, and wrong
across routes: a GitHub client's pull token is a **repository credential**, and
the fallback would have posted it as `X-Relay-Token` to whatever host was in the
check-in field — handing a repository token to a third party because a box was
left empty. Read-only or not, that is not ours to leak.

It now never falls back when the source is GitHub. A client with no report token
of its own reports nothing and says why.

## Check-ins on the GitHub route

A venue pulling from a PHP relay reported to that relay after every poll, so the
push tool's **Assignments...** view could say which venues were behind. A venue
pulling from a private GitHub repository reported nowhere.

That was deliberate. A client's GitHub token is **read-only on purpose**, and
writing a check-in file back into the templates repository would mean every venue
machine holding a token that could push templates to every other venue. Nobody
should make that trade for a status line, and this fork still does not.

The way out is that those are two questions, not one. **Where templates come from
and where a machine reports** only looked joined because a relay answers both.

**Settings → Templates** now has **Report to** and **Report token**. Fill them in
and a client reports there whatever it pulls from — so a GitHub venue gets its
check-ins back, with no token upgrade anywhere:

- The relay you report to **needs no packs**. Deploy `relay.php`, set its tokens,
  leave its storage empty: it is a logbook.
- Every client that reports shows up in **Assignments...** and in
  `?action=clients` whether it pulled from that relay or from GitHub, and the
  record now carries a **`source`** field saying which.
- The report token falls back to the pull token when left empty, which is right
  when a machine pulls and reports to the same relay, and wrong on the GitHub
  route — so fill it in there.
- Left empty, nothing changes: a relay client reports to its relay as before, and
  a GitHub client reports nowhere.

The GitHub token stays read-only and the repository is still never written to.

## The README

The community forum badge pointed at `casparcg.com/forum`, which has moved; it
now points at **casparcgforum.org**. And the changelog is linked from the README
in three places, including a badge, because it was not linked from anywhere a new
reader would look.

---

## The push tool listed Qt's own folders as template packs

Leave the **Templates folder** field empty and the push tool showed a pack list
of `generic`, `iconengines`, `imageformats`, `platforms`, `qmltooling`,
`resources` — Qt's runtime, sitting next to the executable, offered as things to
push to a playout machine.

The field's grey text is a placeholder, not a value. Empty, the tool did
`QDir("")`, and Qt resolves an empty path to the program's **working directory**
and reports that it exists. So it listed whatever was beside it.

Listing them was the half you could see. Every later step used the same empty
root, and joining a pack name to it gave a **relative** path — resolved against
the working directory again. Comparing walked Qt's DLLs, and **Push ticked would
have uploaded them into a client's templates folder** under a pack called
`platforms`.

Now an unset folder is not a folder:

- The pack list says **"No templates folder is set. Use Browse to pick one."**
  instead of showing something plausible and wrong.
- A **relative path is refused too** — it is the same trap in different clothes,
  and Browse never produces one.
- A folder that does not exist, or is a file, says which way it is wrong.
- **Nothing downstream can act without a usable root.** Compare and push both ask
  for the pack's folder and get nothing when there isn't one, so neither can walk
  or upload from beside the executable.
- A pack name that would climb out of the templates folder is refused, because
  those come back from saved settings as well as from a directory listing.

---

## Three panels, three files

Server Status, Activity and Trigger Banks were separate panels you could place
separately, and one 2090-line `StatusPanelWidget` — the largest widget in the
client after the settings dialog and the main window. Changing anything in one
meant working inside a file that owned the other two.

They are now `ServerStatusPanelWidget`, `ActivityPanelWidget` and
`TriggerBanksPanelWidget`, with a `.ui` each.

They turned out to share almost nothing. Across 2090 lines there was exactly
**one** cross-reference: the banks rows read the Activity panel's "Big & Bold"
flag. Both panels now keep their own copy, driven by the same global signal
neither needs to know the other listens to. The one genuinely shared thing — how
a channel number is coloured on a badge — moved to a header both read, because
two panels on one screen disagreeing about a channel's colour is worse than
either colour being wrong.

**Nothing about the layout changes.** Each panel still owns the tab widget the
layout places, so headers, menus, collapsing and named layouts behave exactly as
before.

### It is not why the client got faster

Splitting files is a compile-time and maintainability change; the same objects
would have done the same work. The speed-up in this release came from a separate
finding the split turned up — see below.

---

## OGraf, as one switch

OGraf graphics rendered in the Preview panel and filled the Inspector's typed
fields from their manifests, but there was no way to **find** one: the Library
lists what a server scanned, and a server does not know what OGraf is.

**Settings -> General -> Preview -> Enable OGraf graphics support** now turns the
whole thing on, and it is **off by default**.

With it on, each server's template folder is walked and every graphic found is
added to the **Library's Templates list**, showing the graphic's own name from its
manifest, with the path beside it and the description as a tooltip. Drag one into
a rundown and the rest already worked: it is a template item whose name resolves
to a manifest, so it previews as a graphic and the Inspector builds its fields
from the manifest's schema.

### Off means off

The switch is not a display option. With OGraf off:

- The Library does **no extra walking** of the template folder.
- The Preview panel does not look for a manifest.
- The Inspector does not look for a manifest.

A client that does not use OGraf does none of that work, which is the point of
the default.

### When it is on, the walk is bounded

A template folder can be enormous and the Library refreshes on a timer, so:

- **Two levels deep.** A graphic keeps its manifest at the root of its own folder;
  below that is somebody's asset tree.
- **Five hundred graphics**, then it stops. A folder with more than that is a
  mistake somewhere, and hanging is worse than stopping.
- **`node_modules`, `lib`, `assets`, `fonts`, `images` and dot-folders are never
  entered.** That is where a graphic keeps its dependencies, not where another
  graphic lives.

### One honest limit

A graphic dragged into a rundown **previews, and does not play**. CasparCG Server
has no OGraf support yet — SuperFly.tv have said they are building it. Until that
lands this is for building and checking graphics, not for playing them out.

---

## The mini shotbox

A rack on the grid. One Simple Mode key holds **up to four rows**, each with an
item's label on the left and that item's own controls on the right - so a break
block, a set of stings or four camera bumps live on one key instead of four.

It is a **group**, shown a third way. A group can already be an ordinary key or a
dropdown; tick **Treat as shotbox** in `Inspector -> Simple Mode` and it becomes a
rack of its children instead. Everything a group already does carries over: the
children, their order, their labels, save, undo, clone.

- **The group itself never fires.** Each row fires its own child, on that child's
  own channel and layer - the same rule the group invoke buttons already follow.
- **Row order is rundown order.** Move a child in the rundown and its row moves.
  One order, rather than two that can disagree.
- **The controls follow your settings.** Play/Stop, Preview where it is turned on,
  Next where the item asks for it - so a row behaves like a key.
- **Put items in with the Move button**, the same gesture that moves a key: select
  an item, press Move, click the shotbox. Right-click a row to take it out again.
  Both go on the undo stack.
- A child that is inside a shotbox no longer also gets a key of its own, which
  would have put the same item on the surface twice.
- Shotbox and dropdown are mutually exclusive, in both directions.

## Simple Mode: three smaller things

**Renaming an item now updates its key.** The grid was not listening for label
changes, so a key kept the old name until something else rebuilt it - and the
Simple Inspector has a label field, so this was reachable without leaving Simple
Mode. A key with the wrong name on it is worse than a key with no name.

**The rundown now shows which items have keys.** A small blue mark on the row,
hung on the same frame the missing-media warning uses. The flag was invisible from
the rundown side, so answering "is this block on the grid?" meant selecting rows
one at a time and reading the Inspector. Ticking the box updates its row straight
away.

**A separator can be a heading or a gap on the grid.** Flag a separator for Simple
Mode and it stops pretending to be a button: **with a label it is a heading over
the keys below it, without one it is a deliberate blank**. That is the whole rule,
and it needs no new setting - the label, the position, the colour, undo and save
all come from a separator being an ordinary rundown item.

## Sorting the Library by date, size and length

The Library could sort by name and by nothing else. The type is already the tabs,
so what was missing was **the clip that just landed** - and in a folder of four
hundred files sorted alphabetically, finding that is a search rather than a
glance.

**The data was already arriving.** A server answers `CLS` with one line per file:

```
"AMB"  MOVIE  6445960 20121101160514 643 1/60
```

That is name, type, **size in bytes**, **when it was written**, length in frames,
and the frame rate. The client parsed the last two into a timecode and **threw the
size and the timestamp away** on every refresh, for years.

They are now kept, and the Library has a sort control next to the filter:

- **Name** - what it always did, and still the default.
- **Newest first** - the file the server wrote most recently.
- **Largest first**
- **Longest first**

Two details that decide whether this is useful or annoying:

- **Anything the server reported nothing for sorts to the end**, never the top. A
  library of stills with no size would otherwise fill the top of a size-sorted
  list and look like a broken sort rather than like missing data.
- **Equal rows fall back to the name**, so the order is stable. Two clips of the
  same length swapping places between refreshes is the kind of thing that makes a
  panel feel unreliable.

Rows already in your library get their size and date **filled in on the next
refresh** rather than only when a file is renamed - without that, an upgraded
client would sort perfectly and have nothing to sort by.

## Peak hold and clip indication on the Audio Levels meters

The meters drew whatever number arrived last. Levels come in over OSC a handful
of times a second and each replaced the one before it, so:

- **A transient was invisible.** One frame at -2 dB between two frames at -20 was
  drawn once and gone.
- **Clipping left no trace at all.** The one event a meter exists to report was
  the one it forgot fastest.

Now:

- **The peak is marked and held** for a moment before falling, so a transient the
  bar has already dropped away from still has something on screen saying it
  happened.
- **A clip latches.** It stays lit until you **click the meter** to clear it,
  because the question after a show is "did it clip", not "is it clipping".
- **The bar falls at a rate** rather than jumping, and the rate is in decibels per
  second rather than per packet - so the meters behave the same against a busy
  server and an idle one.
- **A stream that stops decays to silence** instead of freezing on its last
  reading, which used to read as "still playing". A dropped packet or two changes
  nothing.

Both are on by default and can be turned off in `Settings -> Preview and Panels`.

## One list of the panels

A fix for a bug, and for the reason the bug existed.

**The bug:** the **iNews** panel could be placed in the layout editor, had no row
in *Panel Sizing*, and was **not saved by a named layout**. Place it, save a
layout, load that layout back, and the panel was gone.

**The reason:** the panel it happened to is one hardly anybody uses, so nobody
reported it. And it happened because a panel's id was written out by hand in six
different files - the layout editor's list, its display names, the default height,
the collapsed height, the widget lookup, the *Panel Sizing* rows, the sizing
default, and the set of keys a named layout claims. Fourteen scattered mentions.
Miss one and the panel half-works, quietly.

One of those lists carried a comment saying it was kept there *so a preset and the
editor could not drift apart*. It had drifted anyway. A second hand-written list
is not a defence against a first one.

So there is now **one list**, in `PanelRegistry.h`, and everything else reads it:
what panels exist, what each is called, what height it opens at, what it collapses
to, what sizing mode it starts in, and which settings a named layout owns. Adding
a panel is one entry in one file.

**What you get from this now:**

- **iNews is saved by named layouts** and has a *Panel Sizing* row, like every
  other panel.
- The *Panel Sizing* list is in the **same order** as the layout editor, rather
  than its own.
- Nothing else moved. Every panel opens at the height it always did and starts in
  the sizing mode it always did - pinned by tests, because a registry that
  disagreed with the old code would resize everybody's layout the first time it
  rebuilt.

One thing cannot be generic: mapping an id to the actual widget. That is still
written out once in `MainWindow`, and there is now a check that fails the build
tools if a registered panel is missing from it - the worst failure of the set,
where a panel places, sizes, saves, and shows nothing.

The *Layout* settings tab now **scrolls**, like every other tab already did. It
was the one tab built in code rather than from the designer file, so it had been
missed - and it is the tab that grows by a row every time a panel is added.

### iNews is now a legacy panel

With one list to put it in, **iNews is off by default**. It is 86 lines of
countdown LCD inherited at the fork, never touched since, named after a product
most people running this client do not have - and until now it was offered to
everybody in the layout editor with no hint of what it was.

**It is hidden, not removed**, and the difference matters:

- A layout that **already places it keeps it**, keeps its sizing row, and is
  still saved by a named layout. Nothing moves for anyone using it.
- It only stops appearing in the *Hidden* list of panels you can add.
- **Settings -> Layout -> Show legacy panels** brings it back.

Hiding costs nothing to the people who never wanted it. Removing would have cost
a working layout to whoever did.

## The Live panel, and what is actually wrong with it

Worth explaining, because it is not what it looks like. **The client decodes
nothing for the Live panel.** It tells the *server* to encode a UDP mpegts stream
and then plays that back. So the cost of having Live open lands on the **playout
machine**, not on the machine watching it — and one hardcoded string decides all
of it:

```
ADD 1 STREAM udp://<client_ip_address>:9250 -format mpegts -codec:v libx264
    -crf:v 23 -tune:v zerolatency -preset:v ultrafast -filter:v scale=288:162
```

Two things are open upstream, and both come back to that string:

- **[#271](https://github.com/CasparCG/client/issues/271) (2019)** — turning Live
  on costs about **40% of an i7**. It is libx264 encoding every frame at the
  channel's rate to produce a 288-pixel-wide thumbnail. Nobody has changed the
  settings since they were written.
- **[#316](https://github.com/CasparCG/client/issues/316) (2024)** — against a
  2.4.1 server the stream never arrives, and **VLC on the same machine cannot open
  it either**, while the old 2.0.8 client works. The reporter sees "unused option"
  warnings from the newer ffmpeg. A stream VLC also cannot open was never produced
  properly, which points at the options rather than the receiving end.

**Neither can be fixed blind.** Both need a real server to test against, and
guessing at ffmpeg options that somebody's working setup depends on is how you
break the people it currently works for.

So the string is now **editable**, in `Settings → Live Stream → Parameters`:

- **Empty means exactly what the client has always sent** — byte for byte, pinned
  by a test so it cannot drift. Nothing changes for anyone Live already works for.
- Fill it in and it replaces everything after the URL. `{quality}`, `{width}`,
  `{height}` and `{key}` are filled in from the settings above, so a setting still
  follows the panel rather than hard-coding its size.
- A **Try:** dropdown offers starting points, each saying what it trades: a
  cheaper encoder (`mpeg2video`) and half frame rate for the CPU problem, and a
  video-only variant for the case where nothing arrives at all. They are labelled
  as things to test, because none of them can be verified from here.

If one of them fixes it for you, that is worth reporting upstream — those two
issues have been open for years partly because nobody could say which option was
at fault.

---

## Compatibility

- All changes are backward-compatible with existing rundown XML files
- New properties use sensible defaults when missing from old files
- Database auto-migrates on first launch after update

---

## Stats

**214 files changed** — 36,522 insertions, 29,792 deletions

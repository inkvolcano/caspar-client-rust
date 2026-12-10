# CasparCG Client — Changelog

All changes since forking the original CasparCG Client.

---

## The Rust Client

The client has been rewritten in Rust. It is the same client: the same panels, rundowns, item types, settings and keyboard habits, and it sends servers the same commands, character for character. It reads and writes the same database and rundown files, so a machine can move to the new client and back again without converting anything.

### What stays the same
- Rundowns, presets and exports saved by either client open in the other
- The database (devices, settings, layouts, library) is used as it is; nothing is converted
- Every AMCP command, OSC message and HTTP request is the same text
- Odd behaviour that a show may depend on is kept, for example a still item never sends AUTO on Load
- Build numbers carry on from the previous client: the first Rust build is build 322, so Check for Updates offers it to a machine on build 321 and can put that build back afterwards
- Check for Updates looks for new builds in both places they are published, so updates keep arriving if releases move; an update source the previous client stored is accepted without a warning

### Going back
- The previous client opens everything this one saves, and both use the same database without converting it. On Windows, Help > Check for Updates > Put Back Previous Build returns to the build this one replaced; on macOS drag the previous app back into Applications. The steps are in `docs/user/migrating.md`, under *Going back to the C++ client*

### Known gaps on the day
- Watch folders are not polled yet
- Stored data dropped on the Inspector's template table is not taken yet: double click it in the Library, or drop it on the template row in the rundown
- Install and Put Back are by hand on macOS and Linux
- On a new database, where no duration unit has been chosen yet, a row shows its Duration in frames but plays it in milliseconds (700 shows as 14s at 50 fps and is taken off after 0.7 s), as the previous client does. Choosing the unit once in Settings or the Inspector ends it. Whether to change this is still open (Q12 in `docs/decisions-for-nick.md`)
- Keypad Enter cannot be used as a hotkey, and HTTP items send no cookies and use Basic authentication only
- The list is kept up to date in `docs/user/migrating.md`, under *Known gaps in the first release*. A few choices about how this build behaves are still open; each is listed, with what the build does today, in `docs/decisions-for-nick.md`

### Runs on macOS and Linux as well
- The client builds and runs on Windows, macOS and Linux from the same code
- The NDI panel and NDI inputs work on macOS and Linux too when the NDI Runtime is installed; the client looks for it in the same places and in `NDI_RUNTIME_DIR_V6`
- **CasparCG Template Push** now comes with every release, beside the client: `CasparCG Template Push.exe` in the Windows zip, `CasparCG Template Push.app` in the macOS disk image and `casparcg-template-push` in the Linux package

### Windows
- Runs on Windows 10 and Windows 11, and on Windows 11 on ARM (the x64 build runs there under Windows' own emulation)
- HTML template previews use the Microsoft Edge WebView2 Runtime, which Windows 11 and an up-to-date Windows 10 already have. Without it the Preview panel says what to install, and everything else works as normal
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
- **Hotkeys and OSC while the Library refreshes.** A Library refresh from a server with many clips froze the window for up to half a second, so an F2 or an OSC trigger that came in during it reached the server that much later. Plays now go out within a few tens of milliseconds, refresh or not, even with a 2,000-item rundown open
- **Unusual server replies.** A malformed line in a server's reply (for example a thumbnail row with no size) is skipped instead of crashing the client
- **Percent signs in names.** A clip, template or file named like `50%2.mov` is sent with its name as typed; it used to be mangled
- **Check Before Going Live.** An item labelled with a percent sign, such as `100% %1`, is now named correctly in the locked-channel warning
- **GPI boxes.** Unplugging a GPI box that had already connected no longer closes the client, and a serial error in the first half second after opening no longer stops the box from connecting until a restart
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
- **A damaged or locked database.** When the database file was damaged, or another program held it, the client closed at startup with only a line in the log. It now opens with its default settings, says "Unable to open database" and why on the status bar, and leaves the file as it was
- **Dropping several Library items above a row.** Items dragged together from the Library and let go on the upper half of a row landed in reverse order. They land in the order they were dragged now
- **Dragging a linked clone.** Moving a linked clone to another place by dragging it quietly unlinked it. It stays linked now
- **An error in one panel closes the client.** A fault in a panel used to close the whole client, stopping autoplay and every timer with it. Now only that panel stops: it shows the error with a Try Again button, the error goes in the client log, and playout, timers and server connections carry on. A fault in one item's timer stops only that item (it plays again when you press it), and the rest of the rundown keeps its timing
- **Sheet Cache Bypass from a web page.** A script on any web page open in the client machine's browser could switch the sheet cache to bypass, and the template push token could be guessed through the bypass address without limit. A web page now needs the token like any other machine, and five wrong tokens lock the address out for a while, as for template push. Typing the bypass address into the browser on the client machine still works without a token
- **AutoPlay late on 59.94 channels.** On a 59.94 or 29.97 channel the client read the server's frame rate as 60000 or 30000 frames a second, so an AutoPlay chain after a clip waited for the clip's very last report instead of going on two frames before its end. The frame rate is now read as the server sends it, 60000/1001
- **Passwords in HTTP item addresses.** An HTTP GET or POST item whose address holds a password (`http://user:password@host/`) showed the password in the HTTP Log panel and the client log. It is now shown as `***`; the request still sends it
- **AutoPlay cutting a clip short.** When a clip was played on a layer where the same clip had just been running, the server's last reports of that earlier run could reach the client after the new PLAY and be taken as the new run's: the chain went on to the next item at once, cutting the clip short. Reports that say the clip has played longer than it has been since its PLAY are now known to be the earlier run's and no longer move the chain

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


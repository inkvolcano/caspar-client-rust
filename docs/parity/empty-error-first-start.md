# Empty, error and first-start states: C++ vs Rust (item 392)

Both full clients were started under Xvfb in eleven states, each in a fresh
home folder, by `tests/visual/states/run.sh <casparcg-client>` (scenes in
`tests/visual/states/capture.py`). C++ at 073ece65, built with CMake on
Qt 6.4.2. What each client printed is kept next to its picture, so a state
where a client shows no window still says why.

| State | C++ | Rust before | Rust now |
|---|---|---|---|
| First start, no database | makes the database, empty "New Rundown", no servers, Server Status shows only PVW/STEP, "No Activity" | same, but the Inspector showed Video layer 10 | Video layer 0, as the C++ form is built |
| What's New on a first start | opens at 10 s | opens at 10 s | unchanged (its look is the What's New thread's) |
| No servers in the database | as first start | as first start | as first start |
| Every server disconnected | each server's row with red lamps and Connect; lock rows per server | same rows and texts | unchanged |
| Connected server, empty Library | Audio (0) ... Presets (0) | same counts | unchanged |
| Last start never finished | warning box "The client did not finish starting last time." before anything else, Safe Start default | **no box at all on Linux** without zenity (rfd failed, logged `Failed to open zenity dialog`, started normally); a native box elsewhere | the same box as C++: the window opens as the box (443 px wide, Fusion light grey, Qt's warning triangle, Safe Start default, Esc/close = Start Normally), then becomes the main window |
| Safe start chosen | status line "SAFE START: ... are off. ..." at 1.5 s, title " - SAFE START" | same text, but the line ended in "..." | cut at the bar's edge as Qt's label is |
| Last session did not close | status line "The client did not close normally last time. ..." | same text, ended in "..." | cut at the edge |
| Database is not a database | `qFatal` "Failed to execute sql query: CREATE TABLE BlendMode ..." and no window | window up, status line "Unable to open database: ..." | unchanged: nick decided to keep it (Q13) |
| Database and its folder read-only (non-root user) | starts, says nothing, changes are lost | starts, says nothing | unchanged (same) |
| `--rundown` names an unreadable file | status "Could not read broken.xml", box "Could not open rundown" / "broken.xml could not be read.\n\n<reason>" before the window shows | same texts; the box is drawn in the window | unchanged (in-window boxes are the message-box/egui-limits work) |

Pictures: [safe start question](../visual/states/safe-start-question.png)
(C++ left, Rust right), [first start](../visual/states/first-start.png) and
[did not close](../visual/states/did-not-close.png) (C++, Rust, difference).

## Fixed here

- **The safe start question.** It was `rfd`'s native box, which on Linux
  needs zenity or a portal: without one nothing was shown and the client
  started normally, so a crashing start could never be escaped there. Now
  `caspar_ui::Starting` opens the window as `main`'s `QMessageBox` (winit
  allows one event loop, so it cannot be a separate window first) and builds
  the client from the answer. The box is `caspar_common::dialog::MessageBox`
  drawn with the new `MessageBox::show_in` (the box's own window), in
  Fusion's light look because the C++ box comes before `loadStyleSheets`.
  The DIFFERENCES entry `ui/safe-start-question-platform-s-message` is gone.
- **Qt's warning triangle.** `QStyle::SP_MessageBoxWarning` without an icon
  theme is Qt's own `warning_xpm`; it is now
  `caspar_common::dialog::QT_WARNING_XPM`, read pixel for pixel off the C++
  box, and every Rust warning box paints it instead of an amber disc.
- **The Inspector of a fresh window.** The C++ client sends no
  `emptyRundown` for the empty "New Rundown" it opens with, so its Output form
  shows the `.ui` values (Video layer 0). The window no longer sends one on
  its first look at an empty rundown.
- **Long status lines.** `currentLabel` is a `QLabel` with
  `QSizePolicy::Ignored`: Qt cuts a long message at the bar's edge, mid
  letter, with no "...". The Rust line was egui's truncation with "...".
- **Log lines.** "Starting the client took ..." was written twice, and every
  start also logged "Using SQLite in memory database" for a placeholder
  database the Settings services make before the client is wired in.

## Seen, left to the threads that own them

- Panel chrome in every state (doubled panel titles, Library column width,
  tab frames): window-chrome / borders threads.
- Trigger Banks' unlit B1-B9 are lighter than C++'s grey on grey: a
  deliberate contrast difference (`ops/unlit-b1-b9-labels-grey-grey`).
- Server Status lock buttons for disconnected servers are small squares; C++
  stretches them across the column: status panels.
- The Library's Tools tree has no scroll bar and hides the Other group's rows
  when the column is short: Library panel.
- What's New's fonts and layout: What's New thread.
- The Inspector's Target is a line edit with a drop-down button, where C++
  shows an editable combo box: Inspector.
- Message boxes other than the safe start question are drawn inside the
  window (with the title as a first line), where Qt opens a window of their
  own; for `--rundown` the C++ box comes before the main window is shown.

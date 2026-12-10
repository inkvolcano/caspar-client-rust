# Decisions for nick

Every difference from the C++ client that an operator could notice, with a
recommendation for each, so the lot can be decided in one sitting. Written
against `main` on 2026-12-10. Docs only: nothing changes in code until nick
answers.

How to answer: reply with the numbers you disagree with. Anything not named
is taken as "go with the recommendation".

- **Keep** = keep the Rust behaviour as it is now.
- **Match** = change Rust to do what the C++ client does.
- **Fix both** = change the Rust behaviour and fix the C++ client the same way.

Details for each line are in the `DIFFERENCES.md` of the crate named, in
[known-issues-in-cpp-client.md](known-issues-in-cpp-client.md) (written "KI
n" below) and in [user/migrating.md](user/migrating.md).

## Decided (nick, 2026-12-10)

nick answered every question below. The tables keep the original wording for
the record; this list wins where they differ.

| # | Decision | Work it needs |
|---|---|---|
| Q1 | **Match C++**: Esc stays as it is (no panic change). | None. |
| Q2a | **Fix in both clients.** | Rust clone sync clears template/HTTP data before reading; same fix in C++ `readProperties`. |
| Q2b | **Fix in C++ too.** | C++ `CloneGroupRegistry::unregisterCommand`. |
| Q3 | **Keep Basic auth only.** | None. |
| Q4 | **Fix (a), (b), (c) in both; keep (d).** | caspar-playout/caspar-onair and the C++ Clip, Crop, Grid and Commit widgets. |
| Q5 | **Fire at both moments** (as Rust does now). | None in Rust. |
| Q6 | **Keep Light; fix the C++ CMake list.** | C++ `Widgets/CMakeLists.txt`. |
| Q7 | **Fire at 03:00 (end of the gap) in both.** | `caspar_common::time_trigger_rules` and C++ `TimeTriggerRules.h`. |
| Q8 | **Keep.** | None. |
| Q9 | **Keep.** | None. |
| Q10 | **Keep for the first release.** | None now. |
| Q11 | **Keep Rust; fix C++.** | C++ `RundownMovieWidget`/`RundownAudioWidget` frame rate. |
| Q12 | **Fix in both.** | Missing `DurationUnit` reads as Milliseconds; new databases get the row; one line in the release notes. |
| Q13 | **Keep running.** | None. |
| Known issue 72 (FROZEN at clip end, item 412) | **Fix in both** (16:17 UTC). | None in Rust (`onair/finished-clip-is-not-frozen`); both judge the end at the clip's out point (`ClipWindow` from `file/time` + `file/clip`), so trimmed clips too; C++ `RundownMovieWidget` keeps `lastTotal` for `checkFrozen` (`oracle/decided_fixes/apply.py`). |
| On-air edits (PR #299 rows) | **Keep Rust.** | None. |
| Part 2 | **Keep all.** | None. |

Also decided: Auto-Loop on open waits for Play; latency budgets kept.

## Part 1: questions already waiting on nick

| # | Question | Today (C++ and Rust) | Recommendation | Consequence |
|---|---|---|---|---|
| Q1 | **Panic double-Esc while the rundown search bar is open** (caspar-ui) | Esc does nothing in both: Qt calls the two Esc shortcuts ambiguous, and the port copies that. The C++ search bar is never hidden and its Esc is a window shortcut, so in practice **the double-Esc panic fires only in Simple Mode or with a modeless dialog (Find and Replace, Check Before Going Live, Rundown Versions) in front, in either client** (PR #282 made Rust match). | **Change in Rust:** the first Esc closes the search bar, and a double Esc fires Panic whether or not the bar was open. | Panic can never be blocked by an open search bar; an operator who only meant to close search with two quick taps clears the outputs. |
| Q2a | **Linked-clone rows duplicate their template data / HTTP rows** (KI 29) | Kept in Rust on purpose so files match: each edit to a linked Template or HTTP clone, and opening a rundown with linked clones, adds another copy of the siblings' data rows. | **Fix both:** clear the data before reading it during a clone sync (`readProperties` in C++, `caspar_rundown::clone_sync` in Rust). | Linked clones stop sending the same template fields and HTTP pairs several times; rundowns already saved with duplicate rows keep them until edited. |
| Q2b | **Deleting a linked row can crash the C++ client** (KI "39. Rundown: deleting a linked row") | C++ segfaults when another clone group has one member; Rust deletes safely. | **Fix in C++ too** (collect the groups to dissolve, clear survivors after the loop). | Anyone who goes back to a C++ build keeps a client that does not crash on that delete. Small, contained change. |
| Q3 | **HTTP GET/POST items: cookies, Digest/NTLM/Negotiate, `file:`/`data:` URLs** (caspar-web) | C++ (Qt) keeps cookies per item, does Digest/NTLM/Negotiate, reads `file:` and `data:`. Rust: no cookies, Basic auth only, `file:`/`data:` refused (logged as status 0). | **Keep**, unless one of your shows uses them: tell us which and it is a contained addition. | An HTTP item that relies on a login cookie, a Windows-auth endpoint or a local file stops working in the Rust client. |
| Q4 | **Playout shadow quirks** (caspar-playout, caspar-onair, KI 8, 17) | Kept in both so the on-air output is byte for byte the same: (a) Clip and Crop send shadows the item's *duration* as the transition time; (b) Grid's clear goes to the main server once per shadow and never to the shadows; (c) Commit's preview sends each shadow the main server's preview channel; (d) a server that is its own shadow gets every command twice. | **Fix both** for (a), (b) and (c); **keep** (d) (it is a configuration mistake, and the doubled command is harmless). | Shadow servers start matching the main server for those three items. Any show that has come to rely on the shadow's odd output will look different on the shadow. |
| Q5 | **The repeated autumn hour** (KI 45) | C++: a "Fire at" time in the hour the clock shows twice fires twice or once, depending on hidden C library state; different on Windows. Rust: fires at both moments, every second of the hour alike, on every OS. | **Decided by nick (2026-12-10): fire at both moments**, as Rust does now. | Nothing changes in Rust; a Fire at item at 02:30 on the last Sunday of October plays twice, an hour apart. |
| Q6 | **Light theme stylesheets missing from CMake builds** (KI 54) | C++ release builds draw Theme = Light as plain Fusion (the Light CSS is not in `Widgets/CMakeLists.txt`). Rust draws the real Light theme. | **Keep** in Rust and **fix the C++ CMake list** (add the three `Stylesheets/Light/*.css`). | Light users see the Light theme in Rust, and the same in a C++ build they go back to. Nobody on Light today has ever seen it, so it will look new to them. |

### Related, already decided "kept" until you say otherwise

| # | Item | Today | Recommendation | Consequence |
|---|---|---|---|---|
| Q7 | **Skipped spring hour** (KI 46) | A Fire at time inside the hour the clock skips does not fire that night, in both. | **Fix both:** fire at the end of the gap (03:00). | The item plays at 03:00 that night instead of not at all. |
| Q8 | **Rundown versions in the repeated hour** (KI 47) | Versions are named and ordered by wall clock, in both; Keep N can delete the version just saved. | **Keep** (names are read by other machines); rare. | Unchanged. |
| Q9 | **A still never sends `AUTO`** (KI 26) | Same in both. | **Keep.** | Unchanged on air. |
| Q10 | **Frame delays use the frame rate truncated** (29.97 is 29), and GPI/OSC/HTTP/shell items with a delay in frames fire at once | Same in both. | **Keep** for the first release; revisit with Q4. | Unchanged on air. |
| Q11 | **59.94/29.97 end-of-clip AutoPlay** (KI 53) | C++ reads the rate as 60000/30000 and hands over a frame or more late; Rust divides and hands over on time. | **Keep** Rust; **fix in C++**. | AutoPlay chains on 59.94 channels are tighter in Rust than an operator is used to. |
| Q12 | **A new database has no `DurationUnit`** (KI 59) | Same in both: the row shows a Duration in frames but it plays in milliseconds (700 shows as "⏱ 14s" at 50 fps and is taken off after 0.7 s), until the unit is chosen once in Settings or the Inspector. | **Fix both:** treat a missing unit as Milliseconds everywhere (as the scheduler and the Inspector's "ms" already do), and write `DurationUnit = Milliseconds` into a new database. | On new installs the row's duration, group totals and Duration column show what actually plays. Nothing changes on air. Existing databases that never chose a unit will also show milliseconds where they showed frames, so the release notes must say so in one line; databases with the unit set are untouched. |
| Q13 | **A failed SQL query while creating or upgrading the database** (caspar-db `db/failed-setup-query-is-not-fatal`) | C++ calls `qFatal` (`DatabaseManager.cpp` 96, 104, 115, 132, 187, 198) and the client aborts. Rust logs the same "Failed to execute sql query: ..., Error: ..." line at error level, rolls the script back, and the window stays up with the error on the status bar. | **Keep.** A damaged or locked database should not take a show off air, and the operator sees the error. | If you choose Match, the Rust client exits at start on a damaged or locked database, as the C++ client does. |

## Part 2: everything else an operator could notice

Each of these is already on in the Rust client. Recommendation **Keep**
unless marked otherwise.

### Look

| Area | C++ | Rust | Why | Rec. |
|---|---|---|---|---|
| Curve/Light buttons and tabs | gradient | one flat colour (the gradient's middle) | egui widgets take one fill | Keep |
| Unknown or empty `Theme` | unstyled Qt | Flat | there is no unstyled look | Keep |
| Item icons, menu symbols | pictures | drawn glyphs (▶ ⏸ ■ ≡ 🔒 ⏱ ⚡) | same meaning, scale with font | Keep |
| Dialogs | separate system windows | separate system windows (since item 381) | matched | Done |
| Spin boxes, check boxes, combos | Qt arrows and chevrons | egui drag values (type, drag, arrows), egui ticks and ▼ | toolkit | Keep |
| Dock tabs | 22-24 px tab, ≡ in the tab bar corner, no body margin | 21 px filled tab, 6 px body margin, a panel title row with ≡ under the tab | egui_dock; the doubled title is being removed (item 208) | Keep (title row: fix) |
| Text | FreeType hinting | egui rasteriser, a pixel or two off | toolkit | Keep |
| Rundown Go to top/bottom | ends of the scroll bar | right of the tab bar, always shown | toolkit | Keep |
| Settings pages | spin boxes with unit beside, +/- buttons, tabs in Server Config | unit inside the box, worded buttons, collapsing sections | toolkit | Keep |
| Windows high contrast | ignored | followed | accessibility | Keep |
| Links, unlit Trigger Bank lights | Qt blue; grey on grey | theme accent; readable grey | WCAG contrast | Keep |
| Light: Library Tools labels | white on white (invisible) | dark on white | C++ bug | Keep |
| Status messages, release notes | rich text | plain text (`<b>` shown as written) | safety | Keep |

### Keyboard

| Area | C++ | Rust | Why | Rec. |
|---|---|---|---|---|
| Keypad Enter | its own key | same as Return; a hotkey on keypad Enter cannot fire | egui cannot tell them apart | Keep; rebind such hotkeys |
| Setting a hotkey | type into a box | "Press a key..." button; Esc keeps, Backspace clears | toolkit | Keep |
| Ctrl+F6 / Ctrl+Shift+F6 | nothing | move between panels (a hotkey on it wins) | accessibility | Keep |
| Windows Alt+Backspace in a text field | undoes in the field | goes to the client's shortcuts | Qt's generic bindings | Keep |
| Safe start by holding Shift | all OSes | Windows only (the start-failure question still offers it everywhere) | no portable key state at start | Keep |

### Panels and rundown

| Area | C++ | Rust | Why | Rec. |
|---|---|---|---|---|
| Library sort control | hidden by a bug | shown | C++ bug | Keep |
| Duration (iNews) | never counts, total `:00` (KI 52) | counts down | C++ bug | Keep |
| Activity "No Activity" | stays above playing rows (KI 51) | hidden while rows play | C++ bug | Keep |
| Rundown badges | gateway badge overwritten; group/separator badges change later | badge as first set up, kept | C++ signal order | Keep |
| Performance (CPU, memory) | Windows only | all OSes | new | Keep |
| Unknown clock time zone | blank | UTC | readable | Keep |
| Help windows | modal | modal (since item 381) | matched | Done |
| Moving/grouping rows | drops disabled, clone link, note, story id, bank | keeps everything | C++ bug | Keep |
| Absorb/Extract Transforms | no undo, loses some properties | undoable, keeps them | C++ bug | Keep |
| Row of unknown type in a file | client closes | row left out | robustness | Keep |
| Dragging a tab | slides live | moves on release | egui | Keep |
| Rundown row frame rates | read on every paint | read on open/create/reload | performance | Keep |
| Simple Mode on open | first key selected | follows the rundown's current row | same rule, fixed in PR #217 | Keep |

### Saving, playout, media, network

| Area | C++ | Rust | Why | Rec. |
|---|---|---|---|---|
| Failed save | silent, tab renamed | warning, tab stays unsaved | C++ bug | Keep |
| Recovery copies | same-name rundowns overwrite each other; unreadable copy deleted | `Show 2.xml`; unreadable copy kept | C++ bug | Keep |
| Auto-Loop timer | ticks up to 50 ms early | exactly 1 s | Qt coarse timer | Keep |
| Moving/grouping a row on air | its Duration STOP and delay die, Auto-Loop recounts, `CALL ... LOOP` sent (KI 63) | timers run on, nothing sent | C++ bug | Keep |
| Paste Item Properties on a playing movie | `CALL ... LOOP` and Auto-Loop recount even when unchanged | only what changed | signal noise | Keep |
| Undo/Redo while an Auto-Loop runs | loop goes on (re-armed as on open) | loop stops, like every other timer | follows the Auto-Loop-on-open choice | Decide with Auto-Loop on open |
| Rundown timers | wait for the window | run on their own | a dialog no longer delays a play | Keep |
| Server unplugged | shown connected ~15 min | disconnected after ~20 s, reconnects | keepalive | Keep |
| AMCP after a `400` | client goes deaf to that server (KI 1) | carries on | C++ bug | Keep |
| `%1`..`%99` in media names | substituted (KI 16) | sent as written | C++ bug | Keep |
| Live/Preview video | VLC / Qt Multimedia | FFmpeg; `NetworkCache` latency may differ slightly | one decoder | Keep; check latency on day one |
| Mute | lost on reconnect | kept | C++ bug | Keep |
| HTML template preview | Qt WebEngine (Chromium) | system web view (WebView2 / WebKit) | no Qt | Keep (on-air unaffected) |
| NDI | Windows | also macOS and Linux | new | Keep |
| HTTPS items | HTTP/2 when offered | HTTP/1.1 | simpler stack | Keep |
| Password in an HTTP item's URL | logged as typed | logged as `***` | security | Keep |
| Network error texts | Qt wording | different wording (HTTP errors unchanged) | toolkit | Keep |
| Run sheet PDF | Qt fonts | Helvetica, same layout | no Qt | Keep |
| Open Recent reopen | critical SQL error in the log each time | no log line | C++ bug | Keep |

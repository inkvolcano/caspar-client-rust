# Playout from the window: C++ vs Rust (item 160)

Re-audit of playing rundown rows from the window, after the shell wiring (on-air host #130, tabs host
#148) merged. Every item type, every playout action, triggered from the window the way an operator
does, against a scripted CasparCG server; the AMCP lines and their timing compared with the whole C++
client (inkvolcano/casparcg-client `main`, commit in
`crates/caspar-e2e/tests/fixtures/playout_window.ORIGINAL_COMMIT`) doing the same.

**Result: the Rust window sends byte for byte what the C++ client sends, for all 1,656 cells (46 item
types x 12 actions x keys, GPI, OSC) and for the timing rows (delay, duration, auto-play chain,
looping group), to the nearest 100 ms.** The 60-step smoke show (`oracle/smoke/rust.sh`) matches too.
One window bug stood in the way and is fixed in this pass; four more were fixed on `main` while the
audit ran (below).

## How it is checked

| | |
|---|---|
| Rundown | `crates/caspar-e2e/tests/fixtures/playout_window.xml`, written by `oracle/playout_window/make_fixture.py` from the compat corpus's `defaults.xml` (one row of each of the 46 types with every property at its default, as the C++ client saves it), each row on its own layer of server `Server`, Allow GPI on, media the fake server lists; Custom Command has a command per action; the group holds a still and a movie; then four timing rows |
| Actions | Load, Play, Pause/Resume (twice), Next, Update, Invoke, Preview, Stop, Play Now, Clear, Clear Video Layer, Clear Channel, in that order on every row |
| Keys | F1-F12 and Shift+F2 (`RundownTreeWidget::executePlayoutCommand`), real key presses through xdotool; the row is chosen with Home and Down as an operator would. `xdotool key shift+F2` lets go of Shift before the C++ client reads the modifiers, so this column is Play Now without the preview redirect (see the follow-up) |
| GPI | a scripted serial GPI box on a pty with 12 inputs; the default bindings (`Schema.sql`: input 0 Stop ... 11 Clear Channel), one rising edge per action |
| OSC | `/control/<action> 1` to the OSC control port (`Common/Global.h` addresses; the rundown file allows remote triggering) |
| Menu | not clicked. Both clients run the Playout menu entry and its hotkey through one function: C++ `MainWindow::execute*` -> `ExecutePlayoutCommandEvent(type)` -> `executeCommand(type, KeyPress, nullptr, true)`, the same call the F-keys make; Rust `host::commands::run` for both the menu entry and the hotkey (`Action::Command(Command::Play)`), tested by `the_playout_menu_executes_on_the_current_row` |
| Server | `oracle/smoke/fake_server.py` (one 1080i50 channel, two clips, one template); every line the client writes is logged with its time; polling (`VERSION`, `INFO`, `CLS`, `TLS`, `DATA LIST`, `THUMBNAIL`, `NDI LIST`) is left out |
| Timing | before a timed step the driver writes `MARK` to the server on a connection of its own; each line after it carries its time from the key press, rounded to 100 ms (every expected time is a multiple of 100 ms) |
| C++ | `oracle/playout_window/build.sh <casparcg-client>`: the whole application under Xvfb, captured twice; the two captures must be identical. Result: `fixtures/playout_window.transcript` (1,953 steps, about 20 minutes a capture) |
| Rust | `oracle/playout_window/rust.sh`: the same driver on `target/release/caspar-client`, diffed with the transcript; `oracle/playout_window/report.py` writes the matrix below |

## Fixed in this pass

| Problem in the Rust window | C++ | Fix |
|---|---|---|
| Several arrow keys arriving in one frame (fast presses, a remote keyboard, a key held down) all moved from the same row, so three Downs moved one row and Home then Down landed one below the old row | Qt handles one key event at a time, each from where the last left the current row | the tree walks a cursor through the frame's keys (`rows::cursor_step_from`); test `several_arrow_keys_in_one_frame_each_move_on_from_the_last` |
| Down and F2 in one frame played the row Down left: the window runs its shortcuts before the tree reads its arrow keys (found in review) | Qt delivers Down, which moves the row, before F2 is looked at | after a key that moves the current row, every later key press, key release (hotkeys on release) and Cut/Copy/Paste of the frame waits for the next one, with its modifiers (`caspar_ui::key_order`); test `down_then_f2_in_one_frame_plays_the_row_below` (`tests/keys.rs`) |
| Ctrl+Home (or End) then Down in one frame moved from the old row | each key moves from where the last left the row | Go to top/bottom set the frame's cursor too; test `several_arrow_keys_in_one_frame_each_move_on_from_the_last` |

Found while the audit ran and fixed on `main` meanwhile by other items, so not changed here: the
shell's rundown held `BasicCommand`s, which play nothing, so no command was sent from the window at
all (fixed by the tabs host, #148); Home and End did not move the current row; the file's
`allowremotetriggering` did not reach the rundown, so `/control/play` and the other rundown controls
were ignored; and the tree had no keyboard focus after a rundown was opened, so Down did nothing and
the F-keys kept playing the first row until a row was clicked (`RundownFiles::take_read` ->
`focus_active_tree`).

## What the matrix shows about the original (kept)

- Pause/Resume on a still sends `PAUSE` then `PLAY`, on a movie `PAUSE` then `RESUME`; a group pauses
  each child and resumes the still with `PLAY`.
- Update (F6) on a movie or HTML row sends a full `PLAY` with the clip; on a still nothing.
- Clear, Clear Video Layer and Clear Channel on an HTML row all send `STOP`.
- Stop and Clear on a Grid row clear the mixer of layers 1-4; Clear Channel is `CLEAR 1` then
  `MIXER 1 CLEAR`, once per child on a group.
- File Recorder writes to layer 34448 (`ADD 1-34448 FILE ...`).
- Preview sends nothing when the server has no preview channel (this fixture's server has none; the
  follow-up below has one).
- Separator, Playout Command (its key press acts on the rundown, not the server), the gateways, Stop
  Auto-Loops and GPI Output send no AMCP.
- After an auto-play group ends, the next top-level row plays on only if it has Auto Play too; a looping
  group keeps cycling until Stop on that group.

## Follow-up: preview channel, server OSC, side channels, shadow server

A second scenario covers what the matrix cannot show. **Result: the Rust window sends byte for byte
what the C++ client sends here too**, AMCP to both servers and everything on the side channels, with
the Auto-Loop timing to the nearest 500 ms.

| | |
|---|---|
| Rundown | `fixtures/playout_window_more.xml`, written by `oracle/playout_window/make_more.py`: a still, a movie and a template; a movie with Auto Play, a second movie and a still (duration 50 frames) after it, both Auto Play; a movie with its own Auto-Loop every 1 s; GPI Output on port 2; OSC Output as a string and as an integer in a bundle; HTTP GET; HTTP POST with data; Shell Command |
| Server | the fake server with a 25 fps channel 1 and a 59.94 fps channel 2 (`INFO` lists them, and both clients store what it lists), `PreviewChannel` 2; a second fake server as a shadow (`Shadow` = Yes) on an address of its own (127.0.0.2) with one channel, its lines as `shadow:` |
| Server OSC | `movie CH LAYER FILE TIME TOTAL IN LENGTH FPS` sends one frame of what CasparCG sends for a playing layer (`/channel/N/framerate`, `file/clip`, `file/name`, `file/time`) to the client's monitor port |
| Side channels | the GPI box records what the client writes to it (`gpo: 21`, `gpo: 20`); an OSC Output row in the database points at a UDP port of the driver (`osc:`); the HTTP rows at an HTTP server of the driver (`http:`); the Shell Command appends to a file the driver reads (`shell:`), with `AllowShellCommands` on |
| Actions | every action on every row except the Auto Play and Auto-Loop rows (those are timed); Play Now from GPI input 2; then Shift held around F2, Shift held around F3 (the preview redirect), and F2 |
| C++ / Rust | `oracle/playout_window/build.sh <casparcg-client> playout_window_more` (captured twice, identical; about 2 minutes) and `oracle/playout_window/rust.sh playout_window_more` |

What it shows about the original, all matched by the Rust window except where a bullet says:

- Preview (F8) plays on the preview channel (`PLAY 2-10 ...`) and is not sent to the shadow server;
  Shift+F3 (Load with the preview modifier) loads on the preview channel and is sent to the shadow.
- Shift+F2 with Shift really held is Play with the preview redirect: `PLAY 2-10 ...` to the server and
  the shadow. The C++ client reads the modifiers when it handles the key
  (`QApplication::queryKeyboardModifiers`), so `xdotool key shift+F2`, which lets go of Shift at once,
  is a Play Now without the redirect; the main matrix's Shift+F2 column is that.
- Taking a previewed row to program (Play Now from GPI after F8, or F2 after Shift+F3) clears its own
  preview layer first (`CLEAR 2-10`), on the item's server only.
- After Shift+F3 (Load on the preview channel), F2 sends a bare `PLAY 1-10`, which plays nothing on
  channel 1 because nothing was loaded there (C++ known issue 67). The Rust port sends the full
  `PLAY 1-10 "CG1080I50" ...` (`playout/play-after-load-on-another-channel-sends-full-play`); a
  template's `CG 1-12 PLAY 1` is left as the C++ sends it.
- The first version of this scenario gave the server one channel format. A redirected action then
  sent nothing (the widgets look up `channelFormats[channel - 1]` and stop past the end), which
  looked like Shift+F2 being ambiguous and like stills never clearing their preview layer. The server
  now lists both channels, as a real one with a preview channel does.
- A movie in an Auto Play chain hands over when it is within two frames of its end (time 1.96 of 2
  at 25 fps), to the next movie or to the still; the shadow gets each `PLAY`. The Rust client also
  takes a movie's OSC only when the clip has not got further than the clock since its `PLAY`
  (issue #194), so the scenario's clips are 2 s long and their frames come late enough.
- In the C++ client a movie with Auto-Loop starts looping when the rundown is opened; the Rust window
  starts it on Play only (deliberate difference `onair/auto-loop-starts-when-item-played`, waiting
  for nick). The scenario clears that channel and drops the set-up, so only the loop after Play is
  compared: it replays every second until Stop in both.
- GPI Output, OSC Output, HTTP GET/POST and Shell Command fire on Play, Update and Play Now, and not on
  Load, Next, Invoke, Preview or the clears. HTTP GET sends the URL without its query (`/get` for
  `/get?x=1`) when the row has no data. OSC Output with a bundle sends a bundle.

Left out: the Playout menu by mouse (see "Menu" above: the same function as the keys on both sides),
and several primary servers at once.

## The matrix again with the preview redirect on (PVW)

The same 46 rows, 12 actions and three sources, and the timing rows, with PVW switched on (Ctrl+P,
`HotkeyTogglePreview`) so every action goes through the preview redirect (`shouldPreviewRedirect`,
the channel override). **Result: the C++ client, captured twice (identical), and the Rust window send
the same bytes in all 1,656 cells and the timing rows**, apart from the C++ bugs the port fixes on purpose (below).

| | |
|---|---|
| Rundown | `fixtures/playout_window_pvw.xml` (`make_fixture.py --pvw`): the rows of `playout_window.xml`; the timing rows in frames (Settings `DelayType` = Frames), counted for 59.94 fps: a 36-frame delay is 600 ms on the preview channel and 1,440 ms on channel 1 |
| Server | channel 1 1080i5000 (25 fps), channel 2 720p5994 (59.94 fps) as `INFO` lists them, `PreviewChannel` 2; a shadow on 127.0.0.2 with one 1080i5000 channel |
| C++ / Rust | `oracle/playout_window/build.sh <casparcg-client> playout_window_pvw` and `oracle/playout_window/rust.sh playout_window_pvw` (about 20 minutes each); `report.py` works on these transcripts too |

What it shows about the original, all matched by the Rust window:

- With PVW on, the keys, the GPI box and the rundown's OSC `/control/<action>` all play on the
  preview channel (`PLAY 2-<layer>`), and the shadow server gets the same lines, channel 2 included.
- Delays and durations in frames are counted at the preview channel's frame rate (the override
  changes `getChannel()`, and the widgets look up `channelFormats[channel - 1]`).
- In an auto-play group only the first child is redirected; the next ones play on their own channel
  (`PLAY 1-72`), and Stop then stops all of them on the preview channel (C++ known issue 66). The
  Rust port keeps the whole chain on the preview channel
  (`rundown/pvw-auto-play-chain-stays-on-preview`), so its delays count at 59.94 fps there too:
  Chain 2 and 3 play at +300 ms instead of +500 and +600 (the durations are milliseconds, as
  `DurationUnit` is not Frames).
- A looping auto-play group's stills replay at their duration taken as milliseconds, whatever
  `DelayType` says (400 frames replay every 400 ms).
- `INFO` replies set the stored channel formats of every device with that address
  (`LibraryManager` -> `updateDeviceChannelFormats` by address), so a shadow on the same address as
  its primary overwrites the primary's formats; this is why the shadow has an address of its own.
- Route Video Layer, Play after Load, sends the shadow servers `PLAY <layer>-<layer>` (C++ known
  issue 65), which plays on the wrong channel of a backup server. The Rust port sends the shadows the
  item's channel (`playout/route-videolayer-shadow-play-after-load`).

The bugs the port fixes on purpose (issues 65 and 66 here, 67 in the scenario below) make the Rust
window send other lines than the C++ client there. `rust.sh` therefore compares the Rust window with
`oracle/playout_window/expected.py NAME < fixtures/NAME.transcript`: the C++ capture with each fixed
line rewritten as the port sends it, one rule per difference id. A rule that changes nothing is an
error, so it cannot outlive the behaviour. With that, the Rust window matches byte for byte.

## Matrix

1656 cells (item type × action × source): 1656 the same, 0 different.

`=` the same lines, `·` both sent nothing, **≠** different (listed below).

### From keys

| Item | Load | Play | Pause | Next | Upd | Inv | Prev | Stop | Now | Clr | ClrVL | ClrCh |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| BLENDMODE | = | = | · | · | = | · | · | = | = | = | = | = |
| BRIGHTNESS | = | = | · | · | = | · | · | = | = | = | = | = |
| CONTRAST | = | = | · | · | = | · | · | = | = | = | = | = |
| CLIP | = | = | · | · | = | · | · | = | = | = | = | = |
| CHROMAKEY | = | = | · | · | = | · | · | = | = | = | = | = |
| DECKLINKINPUT | = | = | = | · | · | · | · | = | = | = | = | = |
| NDIINPUT | · | · | · | · | · | · | · | = | · | = | = | = |
| FILERECORDER | · | = | · | · | · | · | · | = | = | = | = | = |
| FILL | = | = | · | · | = | · | · | = | = | = | = | = |
| GRID | = | = | · | · | = | · | · | = | = | = | = | = |
| GPIOUTPUT | · | · | · | · | · | · | · | · | · | · | · | · |
| KEYER | = | = | · | · | = | · | · | = | = | = | = | = |
| LEVELS | = | = | · | · | = | · | · | = | = | = | = | = |
| AUDIO | = | = | = | · | = | · | · | = | = | = | = | = |
| MOVIE | = | = | = | · | = | · | · | = | = | = | = | = |
| STILL | = | = | = | · | · | · | · | = | = | = | = | = |
| OPACITY | = | = | · | · | = | · | · | = | = | = | = | = |
| SATURATION | = | = | · | · | = | · | · | = | = | = | = | = |
| TEMPLATE | = | = | · | = | = | = | · | = | = | = | = | = |
| VOLUME | · | = | · | · | = | · | · | = | = | = | = | = |
| COMMIT | · | = | · | · | = | · | · | · | = | · | · | · |
| IMAGESCROLLER | = | = | = | · | · | · | · | = | = | = | = | = |
| SEPARATOR | · | · | · | · | · | · | · | · | · | · | · | · |
| PRINT | · | = | · | · | = | · | · | · | = | · | · | · |
| CLEAROUTPUT | · | = | · | · | · | · | · | · | = | = | = | = |
| SOLIDCOLOR | = | = | = | = | · | · | · | = | = | = | = | = |
| CUSTOMCOMMAND | = | = | = | = | = | = | = | = | = | = | = | = |
| OSCOUTPUT | · | · | · | · | · | · | · | · | · | · | · | · |
| PLAYOUTCOMMAND | · | · | · | · | · | · | · | · | · | · | · | · |
| FADETOBLACK | = | = | = | = | · | · | · | = | = | = | = | = |
| PERSPECTIVE | = | = | · | · | = | · | · | = | = | = | = | = |
| ROTATION | = | = | · | · | = | · | · | = | = | = | = | = |
| ANCHOR | = | = | · | · | = | · | · | = | = | = | = | = |
| CROP | = | = | · | · | = | · | · | = | = | = | = | = |
| HTTPGET | · | · | · | · | · | · | · | · | · | · | · | · |
| HTTPPOST | · | · | · | · | · | · | · | · | · | · | · | · |
| RESET | · | = | · | · | = | · | · | · | = | · | · | · |
| HTML | = | = | = | · | = | · | · | = | = | = | = | = |
| ROUTECHANNEL | = | = | = | · | · | · | · | = | = | = | = | = |
| ROUTEVIDEOLAYER | = | = | = | · | · | · | · | = | = | = | = | = |
| STOPAUTOLOOPS | · | · | · | · | · | · | · | · | · | · | · | · |
| SHELLCOMMAND | · | · | · | · | · | · | · | · | · | · | · | · |
| GROUP | = | = | = | · | = | · | · | = | = | = | = | = |
| AUTOPLAYGATEWAY | · | · | · | · | · | · | · | · | · | · | · | · |
| FOCUSGATEWAY | · | · | · | · | · | · | · | · | · | · | · | · |
| COMMANDGATEWAY | · | · | · | · | · | · | · | · | · | · | · | · |

### From GPI

| Item | Load | Play | Pause | Next | Upd | Inv | Prev | Stop | Now | Clr | ClrVL | ClrCh |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| BLENDMODE | = | = | · | · | = | · | · | = | = | = | = | = |
| BRIGHTNESS | = | = | · | · | = | · | · | = | = | = | = | = |
| CONTRAST | = | = | · | · | = | · | · | = | = | = | = | = |
| CLIP | = | = | · | · | = | · | · | = | = | = | = | = |
| CHROMAKEY | = | = | · | · | = | · | · | = | = | = | = | = |
| DECKLINKINPUT | = | = | = | · | · | · | · | = | = | = | = | = |
| NDIINPUT | · | · | · | · | · | · | · | = | · | = | = | = |
| FILERECORDER | · | = | · | · | · | · | · | = | = | = | = | = |
| FILL | = | = | · | · | = | · | · | = | = | = | = | = |
| GRID | = | = | · | · | = | · | · | = | = | = | = | = |
| GPIOUTPUT | · | · | · | · | · | · | · | · | · | · | · | · |
| KEYER | = | = | · | · | = | · | · | = | = | = | = | = |
| LEVELS | = | = | · | · | = | · | · | = | = | = | = | = |
| AUDIO | = | = | = | · | = | · | · | = | = | = | = | = |
| MOVIE | = | = | = | · | = | · | · | = | = | = | = | = |
| STILL | = | = | = | · | · | · | · | = | = | = | = | = |
| OPACITY | = | = | · | · | = | · | · | = | = | = | = | = |
| SATURATION | = | = | · | · | = | · | · | = | = | = | = | = |
| TEMPLATE | = | = | · | = | = | = | · | = | = | = | = | = |
| VOLUME | · | = | · | · | = | · | · | = | = | = | = | = |
| COMMIT | · | = | · | · | = | · | · | · | = | · | · | · |
| IMAGESCROLLER | = | = | = | · | · | · | · | = | = | = | = | = |
| SEPARATOR | · | · | · | · | · | · | · | · | · | · | · | · |
| PRINT | · | = | · | · | = | · | · | · | = | · | · | · |
| CLEAROUTPUT | · | = | · | · | · | · | · | · | = | = | = | = |
| SOLIDCOLOR | = | = | = | = | · | · | · | = | = | = | = | = |
| CUSTOMCOMMAND | = | = | = | = | = | = | = | = | = | = | = | = |
| OSCOUTPUT | · | · | · | · | · | · | · | · | · | · | · | · |
| PLAYOUTCOMMAND | · | · | · | · | · | · | · | · | · | · | · | · |
| FADETOBLACK | = | = | = | = | · | · | · | = | = | = | = | = |
| PERSPECTIVE | = | = | · | · | = | · | · | = | = | = | = | = |
| ROTATION | = | = | · | · | = | · | · | = | = | = | = | = |
| ANCHOR | = | = | · | · | = | · | · | = | = | = | = | = |
| CROP | = | = | · | · | = | · | · | = | = | = | = | = |
| HTTPGET | · | · | · | · | · | · | · | · | · | · | · | · |
| HTTPPOST | · | · | · | · | · | · | · | · | · | · | · | · |
| RESET | · | = | · | · | = | · | · | · | = | · | · | · |
| HTML | = | = | = | · | = | · | · | = | = | = | = | = |
| ROUTECHANNEL | = | = | = | · | · | · | · | = | = | = | = | = |
| ROUTEVIDEOLAYER | = | = | = | · | · | · | · | = | = | = | = | = |
| STOPAUTOLOOPS | · | · | · | · | · | · | · | · | · | · | · | · |
| SHELLCOMMAND | · | · | · | · | · | · | · | · | · | · | · | · |
| GROUP | = | = | = | · | = | · | · | = | = | = | = | = |
| AUTOPLAYGATEWAY | · | · | · | · | · | · | · | · | · | · | · | · |
| FOCUSGATEWAY | · | · | · | · | · | · | · | · | · | · | · | · |
| COMMANDGATEWAY | · | · | · | · | · | · | · | · | · | · | · | · |

### From OSC

| Item | Load | Play | Pause | Next | Upd | Inv | Prev | Stop | Now | Clr | ClrVL | ClrCh |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| BLENDMODE | = | = | · | · | = | · | · | = | = | = | = | = |
| BRIGHTNESS | = | = | · | · | = | · | · | = | = | = | = | = |
| CONTRAST | = | = | · | · | = | · | · | = | = | = | = | = |
| CLIP | = | = | · | · | = | · | · | = | = | = | = | = |
| CHROMAKEY | = | = | · | · | = | · | · | = | = | = | = | = |
| DECKLINKINPUT | = | = | = | · | · | · | · | = | = | = | = | = |
| NDIINPUT | · | · | · | · | · | · | · | = | · | = | = | = |
| FILERECORDER | · | = | · | · | · | · | · | = | = | = | = | = |
| FILL | = | = | · | · | = | · | · | = | = | = | = | = |
| GRID | = | = | · | · | = | · | · | = | = | = | = | = |
| GPIOUTPUT | · | · | · | · | · | · | · | · | · | · | · | · |
| KEYER | = | = | · | · | = | · | · | = | = | = | = | = |
| LEVELS | = | = | · | · | = | · | · | = | = | = | = | = |
| AUDIO | = | = | = | · | = | · | · | = | = | = | = | = |
| MOVIE | = | = | = | · | = | · | · | = | = | = | = | = |
| STILL | = | = | = | · | · | · | · | = | = | = | = | = |
| OPACITY | = | = | · | · | = | · | · | = | = | = | = | = |
| SATURATION | = | = | · | · | = | · | · | = | = | = | = | = |
| TEMPLATE | = | = | · | = | = | = | · | = | = | = | = | = |
| VOLUME | · | = | · | · | = | · | · | = | = | = | = | = |
| COMMIT | · | = | · | · | = | · | · | · | = | · | · | · |
| IMAGESCROLLER | = | = | = | · | · | · | · | = | = | = | = | = |
| SEPARATOR | · | · | · | · | · | · | · | · | · | · | · | · |
| PRINT | · | = | · | · | = | · | · | · | = | · | · | · |
| CLEAROUTPUT | · | = | · | · | · | · | · | · | = | = | = | = |
| SOLIDCOLOR | = | = | = | = | · | · | · | = | = | = | = | = |
| CUSTOMCOMMAND | = | = | = | = | = | = | = | = | = | = | = | = |
| OSCOUTPUT | · | · | · | · | · | · | · | · | · | · | · | · |
| PLAYOUTCOMMAND | · | · | · | · | · | · | · | · | · | · | · | · |
| FADETOBLACK | = | = | = | = | · | · | · | = | = | = | = | = |
| PERSPECTIVE | = | = | · | · | = | · | · | = | = | = | = | = |
| ROTATION | = | = | · | · | = | · | · | = | = | = | = | = |
| ANCHOR | = | = | · | · | = | · | · | = | = | = | = | = |
| CROP | = | = | · | · | = | · | · | = | = | = | = | = |
| HTTPGET | · | · | · | · | · | · | · | · | · | · | · | · |
| HTTPPOST | · | · | · | · | · | · | · | · | · | · | · | · |
| RESET | · | = | · | · | = | · | · | · | = | · | · | · |
| HTML | = | = | = | · | = | · | · | = | = | = | = | = |
| ROUTECHANNEL | = | = | = | · | · | · | · | = | = | = | = | = |
| ROUTEVIDEOLAYER | = | = | = | · | · | · | · | = | = | = | = | = |
| STOPAUTOLOOPS | · | · | · | · | · | · | · | · | · | · | · | · |
| SHELLCOMMAND | · | · | · | · | · | · | · | · | · | · | · | · |
| GROUP | = | = | = | · | = | · | · | = | = | = | = | = |
| AUTOPLAYGATEWAY | · | · | · | · | · | · | · | · | · | · | · | · |
| FOCUSGATEWAY | · | · | · | · | · | · | · | · | · | · | · | · |
| COMMANDGATEWAY | · | · | · | · | · | · | · | · | · | · | · | · |

### Differences

None.


### Timing rows (keys, times from the key press, nearest 100 ms)

Same as the C++ client: yes.

```
== select 46
== mark
== key F2
== wait 3000
PLAY 1-70 "CG1080I50" CUT 0 Linear RIGHT	+600
STOP 1-70	+1600
== unmark
== key F1
STOP 1-70
== key F12
CLEAR 1
MIXER 1 CLEAR
== select 47
== mark
== key F2
PLAY 1-71 "CG1080I50" CUT 0 Linear RIGHT	+0
== wait 3000
PLAY 1-72 "CG1080I50" CUT 0 Linear RIGHT	+700
PLAY 1-73 "CG1080I50" CUT 0 Linear RIGHT	+1200
== unmark
== key F1
STOP 1-71
STOP 1-72
STOP 1-73
== key F12
CLEAR 1
MIXER 1 CLEAR
CLEAR 1
MIXER 1 CLEAR
CLEAR 1
MIXER 1 CLEAR
== select 48
== mark
== key F2
PLAY 1-76 "CG1080I50" CUT 0 Linear RIGHT	+0
== wait 3000
== unmark
== key F1
STOP 1-76
== key F12
CLEAR 1
MIXER 1 CLEAR
== select 49
== mark
== key F2
PLAY 1-74 "CG1080I50" CUT 0 Linear RIGHT	+0
PLAY 1-75 "CG1080I50" CUT 0 Linear RIGHT	+400
== wait 3000
PLAY 1-74 "CG1080I50" CUT 0 Linear RIGHT	+800
PLAY 1-75 "CG1080I50" CUT 0 Linear RIGHT	+1200
PLAY 1-74 "CG1080I50" CUT 0 Linear RIGHT	+1600
PLAY 1-75 "CG1080I50" CUT 0 Linear RIGHT	+2000
PLAY 1-74 "CG1080I50" CUT 0 Linear RIGHT	+2400
PLAY 1-75 "CG1080I50" CUT 0 Linear RIGHT	+2800
PLAY 1-74 "CG1080I50" CUT 0 Linear RIGHT	+3200
PLAY 1-75 "CG1080I50" CUT 0 Linear RIGHT	+3600
== unmark
== key F1
STOP 1-74
STOP 1-75
== key F12
CLEAR 1
MIXER 1 CLEAR
CLEAR 1
MIXER 1 CLEAR
```

### What the C++ client sends, from the keys

<details><summary>Every item type and action</summary>

**BLENDMODE**

- Load: `MIXER 1-10 BLEND Normal`
- Play: `MIXER 1-10 BLEND Normal`
- Pause / Resume: nothing
- Next: nothing
- Update: `MIXER 1-10 BLEND Normal`
- Invoke: nothing
- Preview: nothing
- Stop: `MIXER 1-10 BLEND Normal`
- Play Now: `MIXER 1-10 BLEND Normal`
- Clear: `MIXER 1-10 BLEND Normal`
- Clear Video Layer: `MIXER 1-10 CLEAR`
- Clear Channel: `CLEAR 1` / `MIXER 1 CLEAR`

**BRIGHTNESS**

- Load: `MIXER 1-11 BRIGHTNESS 1 0 Linear`
- Play: `MIXER 1-11 BRIGHTNESS 1 0 Linear`
- Pause / Resume: nothing
- Next: nothing
- Update: `MIXER 1-11 BRIGHTNESS 1 0 Linear`
- Invoke: nothing
- Preview: nothing
- Stop: `MIXER 1-11 BRIGHTNESS 1`
- Play Now: `MIXER 1-11 BRIGHTNESS 1 0 Linear`
- Clear: `MIXER 1-11 BRIGHTNESS 1`
- Clear Video Layer: `MIXER 1-11 CLEAR`
- Clear Channel: `CLEAR 1` / `MIXER 1 CLEAR`

**CONTRAST**

- Load: `MIXER 1-12 CONTRAST 1 0 Linear`
- Play: `MIXER 1-12 CONTRAST 1 0 Linear`
- Pause / Resume: nothing
- Next: nothing
- Update: `MIXER 1-12 CONTRAST 1 0 Linear`
- Invoke: nothing
- Preview: nothing
- Stop: `MIXER 1-12 CONTRAST 1`
- Play Now: `MIXER 1-12 CONTRAST 1 0 Linear`
- Clear: `MIXER 1-12 CONTRAST 1`
- Clear Video Layer: `MIXER 1-12 CLEAR`
- Clear Channel: `CLEAR 1` / `MIXER 1 CLEAR`

**CLIP**

- Load: `MIXER 1-13 CLIP 0 0 1 1 0 Linear`
- Play: `MIXER 1-13 CLIP 0 0 1 1 0 Linear`
- Pause / Resume: nothing
- Next: nothing
- Update: `MIXER 1-13 CLIP 0 0 1 1 0 Linear`
- Invoke: nothing
- Preview: nothing
- Stop: `MIXER 1-13 CLIP 0 0 1 1`
- Play Now: `MIXER 1-13 CLIP 0 0 1 1 0 Linear`
- Clear: `MIXER 1-13 CLIP 0 0 1 1`
- Clear Video Layer: `MIXER 1-13 CLEAR`
- Clear Channel: `CLEAR 1` / `MIXER 1 CLEAR`

**CHROMAKEY**

- Load: `MIXER 1-14 CHROMA None 0.34 0.44 1`
- Play: `MIXER 1-14 CHROMA None 0.34 0.44 1`
- Pause / Resume: nothing
- Next: nothing
- Update: `MIXER 1-14 CHROMA None 0.34 0.44 1`
- Invoke: nothing
- Preview: nothing
- Stop: `MIXER 1-14 CHROMA None 0 0 0`
- Play Now: `MIXER 1-14 CHROMA None 0.34 0.44 1`
- Clear: `MIXER 1-14 CHROMA None 0 0 0`
- Clear Video Layer: `MIXER 1-14 CLEAR`
- Clear Channel: `CLEAR 1` / `MIXER 1 CLEAR`

**DECKLINKINPUT**

- Load: `LOADBG 1-15 DECKLINK DEVICE 2 FORMAT PAL`
- Play: `PLAY 1-15`
- Pause / Resume: `PAUSE 1-15` / `RESUME 1-15`
- Next: nothing
- Update: nothing
- Invoke: nothing
- Preview: nothing
- Stop: `STOP 1-15`
- Play Now: `PLAY 1-15 DECKLINK DEVICE 2 FORMAT PAL`
- Clear: `CLEAR 1-15`
- Clear Video Layer: `CLEAR 1-15`
- Clear Channel: `CLEAR 1` / `MIXER 1 CLEAR`

**NDIINPUT**

- Load: nothing
- Play: nothing
- Pause / Resume: nothing
- Next: nothing
- Update: nothing
- Invoke: nothing
- Preview: nothing
- Stop: `STOP 1-16`
- Play Now: nothing
- Clear: `CLEAR 1-16`
- Clear Video Layer: `CLEAR 1-16`
- Clear Channel: `CLEAR 1` / `MIXER 1 CLEAR`

**FILERECORDER**

- Load: nothing
- Play: `ADD 1-34448 FILE "Output.mxf" -codec:v dnxhd -b:v 120M -flags:v +ilme+ildct -threads:v 4 -filter:v format=yuv422p,interlace`
- Pause / Resume: nothing
- Next: nothing
- Update: nothing
- Invoke: nothing
- Preview: nothing
- Stop: `REMOVE 1-34448 FILE`
- Play Now: `ADD 1-34448 FILE "Output.mxf" -codec:v dnxhd -b:v 120M -flags:v +ilme+ildct -threads:v 4 -filter:v format=yuv422p,interlace`
- Clear: `REMOVE 1-34448 FILE`
- Clear Video Layer: `REMOVE 1-34448 FILE`
- Clear Channel: `REMOVE 1-34448 FILE`

**FILL**

- Load: `MIXER 1-18 MIPMAP 0` / `MIXER 1-18 FILL 0 0 1 1 0 Linear`
- Play: `MIXER 1-18 MIPMAP 0` / `MIXER 1-18 FILL 0 0 1 1 0 Linear`
- Pause / Resume: nothing
- Next: nothing
- Update: `MIXER 1-18 MIPMAP 0` / `MIXER 1-18 FILL 0 0 1 1 0 Linear`
- Invoke: nothing
- Preview: nothing
- Stop: `MIXER 1-18 MIPMAP 0` / `MIXER 1-18 FILL 0 0 1 1`
- Play Now: `MIXER 1-18 MIPMAP 0` / `MIXER 1-18 FILL 0 0 1 1 0 Linear`
- Clear: `MIXER 1-18 MIPMAP 0` / `MIXER 1-18 FILL 0 0 1 1`
- Clear Video Layer: `MIXER 1-18 CLEAR`
- Clear Channel: `CLEAR 1` / `MIXER 1 CLEAR`

**GRID**

- Load: `MIXER 1 GRID 2 0 Linear`
- Play: `MIXER 1 GRID 2 0 Linear`
- Pause / Resume: nothing
- Next: nothing
- Update: `MIXER 1 GRID 2 0 Linear`
- Invoke: nothing
- Preview: nothing
- Stop: `MIXER 1-1 CLEAR` / `MIXER 1-2 CLEAR` / `MIXER 1-3 CLEAR` / `MIXER 1-4 CLEAR`
- Play Now: `MIXER 1 GRID 2 0 Linear`
- Clear: `MIXER 1-1 CLEAR` / `MIXER 1-2 CLEAR` / `MIXER 1-3 CLEAR` / `MIXER 1-4 CLEAR`
- Clear Video Layer: `MIXER 1-1 CLEAR` / `MIXER 1-2 CLEAR` / `MIXER 1-3 CLEAR` / `MIXER 1-4 CLEAR`
- Clear Channel: `CLEAR 1` / `MIXER 1 CLEAR`

**GPIOUTPUT**

- Load: nothing
- Play: nothing
- Pause / Resume: nothing
- Next: nothing
- Update: nothing
- Invoke: nothing
- Preview: nothing
- Stop: nothing
- Play Now: nothing
- Clear: nothing
- Clear Video Layer: nothing
- Clear Channel: nothing

**KEYER**

- Load: `MIXER 1-21 KEYER 1`
- Play: `MIXER 1-21 KEYER 1`
- Pause / Resume: nothing
- Next: nothing
- Update: `MIXER 1-21 KEYER 1`
- Invoke: nothing
- Preview: nothing
- Stop: `MIXER 1-21 KEYER 0`
- Play Now: `MIXER 1-21 KEYER 1`
- Clear: `MIXER 1-21 KEYER 0`
- Clear Video Layer: `MIXER 1-21 CLEAR`
- Clear Channel: `CLEAR 1` / `MIXER 1 CLEAR`

**LEVELS**

- Load: `MIXER 1-22 LEVELS 0 1 1 0 1 0 Linear`
- Play: `MIXER 1-22 LEVELS 0 1 1 0 1 0 Linear`
- Pause / Resume: nothing
- Next: nothing
- Update: `MIXER 1-22 LEVELS 0 1 1 0 1 0 Linear`
- Invoke: nothing
- Preview: nothing
- Stop: `MIXER 1-22 LEVELS 0 1 1 0 1`
- Play Now: `MIXER 1-22 LEVELS 0 1 1 0 1 0 Linear`
- Clear: `MIXER 1-22 LEVELS 0 1 1 0 1`
- Clear Video Layer: `MIXER 1-22 CLEAR`
- Clear Channel: `CLEAR 1` / `MIXER 1 CLEAR`

**AUDIO**

- Load: `LOADBG 1-23 "AMB" CUT 0 Linear RIGHT`
- Play: `PLAY 1-23`
- Pause / Resume: `PAUSE 1-23` / `RESUME 1-23`
- Next: nothing
- Update: `PLAY 1-23 "AMB" CUT 0 Linear RIGHT`
- Invoke: nothing
- Preview: nothing
- Stop: `STOP 1-23`
- Play Now: `PLAY 1-23 "AMB" CUT 0 Linear RIGHT`
- Clear: `CLEAR 1-23`
- Clear Video Layer: `CLEAR 1-23`
- Clear Channel: `CLEAR 1` / `MIXER 1 CLEAR`

**MOVIE**

- Load: `LOADBG 1-24 "AMB" CUT 0 Linear RIGHT`
- Play: `PLAY 1-24`
- Pause / Resume: `PAUSE 1-24` / `RESUME 1-24`
- Next: nothing
- Update: `PLAY 1-24 "AMB" CUT 0 Linear RIGHT`
- Invoke: nothing
- Preview: nothing
- Stop: `STOP 1-24`
- Play Now: `PLAY 1-24 "AMB" CUT 0 Linear RIGHT`
- Clear: `CLEAR 1-24`
- Clear Video Layer: `CLEAR 1-24`
- Clear Channel: `CLEAR 1` / `MIXER 1 CLEAR`

**STILL**

- Load: `LOADBG 1-25 "CG1080I50" CUT 0 Linear RIGHT`
- Play: `PLAY 1-25`
- Pause / Resume: `PAUSE 1-25` / `PLAY 1-25`
- Next: nothing
- Update: nothing
- Invoke: nothing
- Preview: nothing
- Stop: `STOP 1-25`
- Play Now: `PLAY 1-25 "CG1080I50" CUT 0 Linear RIGHT`
- Clear: `CLEAR 1-25`
- Clear Video Layer: `CLEAR 1-25`
- Clear Channel: `CLEAR 1` / `MIXER 1 CLEAR`

**OPACITY**

- Load: `MIXER 1-26 OPACITY 1 0 Linear`
- Play: `MIXER 1-26 OPACITY 1 0 Linear`
- Pause / Resume: nothing
- Next: nothing
- Update: `MIXER 1-26 OPACITY 1 0 Linear`
- Invoke: nothing
- Preview: nothing
- Stop: `MIXER 1-26 OPACITY 1`
- Play Now: `MIXER 1-26 OPACITY 1 0 Linear`
- Clear: `MIXER 1-26 OPACITY 1`
- Clear Video Layer: `MIXER 1-26 CLEAR`
- Clear Channel: `CLEAR 1` / `MIXER 1 CLEAR`

**SATURATION**

- Load: `MIXER 1-27 SATURATION 1 0 Linear`
- Play: `MIXER 1-27 SATURATION 1 0 Linear`
- Pause / Resume: nothing
- Next: nothing
- Update: `MIXER 1-27 SATURATION 1 0 Linear`
- Invoke: nothing
- Preview: nothing
- Stop: `MIXER 1-27 SATURATION 1`
- Play Now: `MIXER 1-27 SATURATION 1 0 Linear`
- Clear: `MIXER 1-27 SATURATION 1`
- Clear Video Layer: `MIXER 1-27 CLEAR`
- Clear Channel: `CLEAR 1` / `MIXER 1 CLEAR`

**TEMPLATE**

- Load: `CG 1-28 ADD 1 CASPAR_TEXT "0" "<templateData></templateData>"`
- Play: `CG 1-28 PLAY 1`
- Pause / Resume: nothing
- Next: `CG 1-28 NEXT 1`
- Update: `CG 1-28 UPDATE 1 "<templateData></templateData>"`
- Invoke: `CG 1-28 INVOKE 1 ""`
- Preview: nothing
- Stop: `CG 1-28 STOP 1`
- Play Now: `CG 1-28 ADD 1 "CASPAR_TEXT" 1 "<templateData></templateData>"`
- Clear: `CG 1-28 REMOVE 1`
- Clear Video Layer: `CLEAR 1-28`
- Clear Channel: `CLEAR 1` / `MIXER 1 CLEAR`

**VOLUME**

- Load: nothing
- Play: `MIXER 1-29 VOLUME 1 0 Linear`
- Pause / Resume: nothing
- Next: nothing
- Update: `MIXER 1-29 VOLUME 1 0 Linear`
- Invoke: nothing
- Preview: nothing
- Stop: `MIXER 1-29 VOLUME 1`
- Play Now: `MIXER 1-29 VOLUME 1 0 Linear`
- Clear: `MIXER 1-29 VOLUME 1`
- Clear Video Layer: `MIXER 1-29 CLEAR`
- Clear Channel: `CLEAR 1` / `MIXER 1 CLEAR`

**COMMIT**

- Load: nothing
- Play: `MIXER 1 COMMIT`
- Pause / Resume: nothing
- Next: nothing
- Update: `MIXER 1 COMMIT`
- Invoke: nothing
- Preview: nothing
- Stop: nothing
- Play Now: `MIXER 1 COMMIT`
- Clear: nothing
- Clear Video Layer: nothing
- Clear Channel: nothing

**IMAGESCROLLER**

- Load: `LOADBG 1-31 "CG1080I50" BLUR 0 SPEED 8`
- Play: `PLAY 1-31`
- Pause / Resume: `PAUSE 1-31` / `RESUME 1-31`
- Next: nothing
- Update: nothing
- Invoke: nothing
- Preview: nothing
- Stop: `STOP 1-31`
- Play Now: `PLAY 1-31 "CG1080I50" BLUR 0 SPEED 8`
- Clear: `CLEAR 1-31`
- Clear Video Layer: `CLEAR 1-31`
- Clear Channel: `CLEAR 1` / `MIXER 1 CLEAR`

**SEPARATOR**

- Load: nothing
- Play: nothing
- Pause / Resume: nothing
- Next: nothing
- Update: nothing
- Invoke: nothing
- Preview: nothing
- Stop: nothing
- Play Now: nothing
- Clear: nothing
- Clear Video Layer: nothing
- Clear Channel: nothing

**PRINT**

- Load: nothing
- Play: `ADD 1 IMAGE "Snapshot"`
- Pause / Resume: nothing
- Next: nothing
- Update: `ADD 1 IMAGE "Snapshot"`
- Invoke: nothing
- Preview: nothing
- Stop: nothing
- Play Now: `ADD 1 IMAGE "Snapshot"`
- Clear: nothing
- Clear Video Layer: nothing
- Clear Channel: nothing

**CLEAROUTPUT**

- Load: nothing
- Play: `CLEAR 1` / `MIXER 1 CLEAR`
- Pause / Resume: nothing
- Next: nothing
- Update: nothing
- Invoke: nothing
- Preview: nothing
- Stop: nothing
- Play Now: `CLEAR 1` / `MIXER 1 CLEAR`
- Clear: `CLEAR 1-34`
- Clear Video Layer: `CLEAR 1-34`
- Clear Channel: `CLEAR 1` / `MIXER 1 CLEAR`

**SOLIDCOLOR**

- Load: `PLAY 1-35 "#ff000000" CUT 0 Linear RIGHT`
- Play: `PLAY 1-35 "#ff000000" CUT 0 Linear RIGHT`
- Pause / Resume: `PAUSE 1-35` / `PLAY 1-35`
- Next: `PLAY 1-35 "#ff000000" CUT 0 Linear RIGHT`
- Update: nothing
- Invoke: nothing
- Preview: nothing
- Stop: `STOP 1-35`
- Play Now: `PLAY 1-35 "#ff000000" CUT 0 Linear RIGHT`
- Clear: `CLEAR 1-35`
- Clear Video Layer: `CLEAR 1-35`
- Clear Channel: `CLEAR 1` / `MIXER 1 CLEAR`

**CUSTOMCOMMAND**

- Load: `CUSTOM LOAD`
- Play: `CUSTOM PLAY`
- Pause / Resume: `CUSTOM PAUSE` / `CUSTOM PAUSE`
- Next: `CUSTOM NEXT`
- Update: `CUSTOM UPDATE`
- Invoke: `CUSTOM INVOKE`
- Preview: `CUSTOM PREVIEW`
- Stop: `CUSTOM STOP`
- Play Now: `CUSTOM PLAY`
- Clear: `CUSTOM CLEAR`
- Clear Video Layer: `CUSTOM CLEARVIDEOLAYER`
- Clear Channel: `CUSTOM CLEARCHANNEL`

**OSCOUTPUT**

- Load: nothing
- Play: nothing
- Pause / Resume: nothing
- Next: nothing
- Update: nothing
- Invoke: nothing
- Preview: nothing
- Stop: nothing
- Play Now: nothing
- Clear: nothing
- Clear Video Layer: nothing
- Clear Channel: nothing

**PLAYOUTCOMMAND**

- Load: nothing
- Play: nothing
- Pause / Resume: nothing
- Next: nothing
- Update: nothing
- Invoke: nothing
- Preview: nothing
- Stop: nothing
- Play Now: nothing
- Clear: nothing
- Clear Video Layer: nothing
- Clear Channel: nothing

**FADETOBLACK**

- Load: `PLAY 1-39 "#00000000" CUT 0 Linear RIGHT`
- Play: `PLAY 1-39 "#00000000" CUT 0 Linear RIGHT`
- Pause / Resume: `PAUSE 1-39` / `PLAY 1-39`
- Next: `PLAY 1-39 "#00000000" CUT 0 Linear RIGHT`
- Update: nothing
- Invoke: nothing
- Preview: nothing
- Stop: `STOP 1-39`
- Play Now: `PLAY 1-39 "#00000000" CUT 0 Linear RIGHT`
- Clear: `CLEAR 1-39`
- Clear Video Layer: `CLEAR 1-39`
- Clear Channel: `CLEAR 1` / `MIXER 1 CLEAR`

**PERSPECTIVE**

- Load: `MIXER 1-40 MIPMAP 0` / `MIXER 1-40 PERSPECTIVE 0 0 1 0 1 1 0 1 0 Linear`
- Play: `MIXER 1-40 MIPMAP 0` / `MIXER 1-40 PERSPECTIVE 0 0 1 0 1 1 0 1 0 Linear`
- Pause / Resume: nothing
- Next: nothing
- Update: `MIXER 1-40 MIPMAP 0` / `MIXER 1-40 PERSPECTIVE 0 0 1 0 1 1 0 1 0 Linear`
- Invoke: nothing
- Preview: nothing
- Stop: `MIXER 1-40 MIPMAP 0` / `MIXER 1-40 PERSPECTIVE 0 0 1 0 1 1 0 1`
- Play Now: `MIXER 1-40 MIPMAP 0` / `MIXER 1-40 PERSPECTIVE 0 0 1 0 1 1 0 1 0 Linear`
- Clear: `MIXER 1-40 MIPMAP 0` / `MIXER 1-40 PERSPECTIVE 0 0 1 0 1 1 0 1`
- Clear Video Layer: `MIXER 1-40 CLEAR`
- Clear Channel: `CLEAR 1` / `MIXER 1 CLEAR`

**ROTATION**

- Load: `MIXER 1-41 ROTATION 0 0 Linear`
- Play: `MIXER 1-41 ROTATION 0 0 Linear`
- Pause / Resume: nothing
- Next: nothing
- Update: `MIXER 1-41 ROTATION 0 0 Linear`
- Invoke: nothing
- Preview: nothing
- Stop: `MIXER 1-41 ROTATION 0`
- Play Now: `MIXER 1-41 ROTATION 0 0 Linear`
- Clear: `MIXER 1-41 ROTATION 0`
- Clear Video Layer: `MIXER 1-41 CLEAR`
- Clear Channel: `CLEAR 1` / `MIXER 1 CLEAR`

**ANCHOR**

- Load: `MIXER 1-42 ANCHOR 0 0 0 Linear`
- Play: `MIXER 1-42 ANCHOR 0 0 0 Linear`
- Pause / Resume: nothing
- Next: nothing
- Update: `MIXER 1-42 ANCHOR 0 0 0 Linear`
- Invoke: nothing
- Preview: nothing
- Stop: `MIXER 1-42 ANCHOR 0 0`
- Play Now: `MIXER 1-42 ANCHOR 0 0 0 Linear`
- Clear: `MIXER 1-42 ANCHOR 0 0`
- Clear Video Layer: `MIXER 1-42 CLEAR`
- Clear Channel: `CLEAR 1` / `MIXER 1 CLEAR`

**CROP**

- Load: `MIXER 1-43 CROP 0 0 1 1 0 Linear`
- Play: `MIXER 1-43 CROP 0 0 1 1 0 Linear`
- Pause / Resume: nothing
- Next: nothing
- Update: `MIXER 1-43 CROP 0 0 1 1 0 Linear`
- Invoke: nothing
- Preview: nothing
- Stop: `MIXER 1-43 CROP 0 0 1 1`
- Play Now: `MIXER 1-43 CROP 0 0 1 1 0 Linear`
- Clear: `MIXER 1-43 CROP 0 0 1 1`
- Clear Video Layer: `MIXER 1-43 CLEAR`
- Clear Channel: `CLEAR 1` / `MIXER 1 CLEAR`

**HTTPGET**

- Load: nothing
- Play: nothing
- Pause / Resume: nothing
- Next: nothing
- Update: nothing
- Invoke: nothing
- Preview: nothing
- Stop: nothing
- Play Now: nothing
- Clear: nothing
- Clear Video Layer: nothing
- Clear Channel: nothing

**HTTPPOST**

- Load: nothing
- Play: nothing
- Pause / Resume: nothing
- Next: nothing
- Update: nothing
- Invoke: nothing
- Preview: nothing
- Stop: nothing
- Play Now: nothing
- Clear: nothing
- Clear Video Layer: nothing
- Clear Channel: nothing

**RESET**

- Load: nothing
- Play: `MIXER 1-46 CLEAR`
- Pause / Resume: nothing
- Next: nothing
- Update: `MIXER 1-46 CLEAR`
- Invoke: nothing
- Preview: nothing
- Stop: nothing
- Play Now: `MIXER 1-46 CLEAR`
- Clear: nothing
- Clear Video Layer: nothing
- Clear Channel: nothing

**HTML**

- Load: `LOADBG 1-47 [HTML] "" CUT 0 Linear RIGHT`
- Play: `PLAY 1-47`
- Pause / Resume: `PAUSE 1-47` / `RESUME 1-47`
- Next: nothing
- Update: `PLAY 1-47 [HTML] "" CUT 0 Linear RIGHT`
- Invoke: nothing
- Preview: nothing
- Stop: `STOP 1-47`
- Play Now: `PLAY 1-47 [HTML] "" CUT 0 Linear RIGHT`
- Clear: `STOP 1-47`
- Clear Video Layer: `STOP 1-47`
- Clear Channel: `STOP 1-47`

**ROUTECHANNEL**

- Load: `LOADBG 1-48 route://1`
- Play: `PLAY 1-48`
- Pause / Resume: `PAUSE 1-48` / `RESUME 1-48`
- Next: nothing
- Update: nothing
- Invoke: nothing
- Preview: nothing
- Stop: `STOP 1-48`
- Play Now: `PLAY 1-48 route://1`
- Clear: `CLEAR 1-48`
- Clear Video Layer: `CLEAR 1-48`
- Clear Channel: `CLEAR 1` / `MIXER 1 CLEAR`

**ROUTEVIDEOLAYER**

- Load: `LOADBG 1-49 route://1-1`
- Play: `PLAY 1-49`
- Pause / Resume: `PAUSE 1-49` / `RESUME 1-49`
- Next: nothing
- Update: nothing
- Invoke: nothing
- Preview: nothing
- Stop: `STOP 1-49`
- Play Now: `PLAY 1-49 route://1-1`
- Clear: `CLEAR 1-49`
- Clear Video Layer: `CLEAR 1-49`
- Clear Channel: `CLEAR 1` / `MIXER 1 CLEAR`

**STOPAUTOLOOPS**

- Load: nothing
- Play: nothing
- Pause / Resume: nothing
- Next: nothing
- Update: nothing
- Invoke: nothing
- Preview: nothing
- Stop: nothing
- Play Now: nothing
- Clear: nothing
- Clear Video Layer: nothing
- Clear Channel: nothing

**SHELLCOMMAND**

- Load: nothing
- Play: nothing
- Pause / Resume: nothing
- Next: nothing
- Update: nothing
- Invoke: nothing
- Preview: nothing
- Stop: nothing
- Play Now: nothing
- Clear: nothing
- Clear Video Layer: nothing
- Clear Channel: nothing

**GROUP**

- Load: `LOADBG 1-60 "CG1080I50" CUT 0 Linear RIGHT` / `LOADBG 1-61 "AMB" CUT 0 Linear RIGHT`
- Play: `PLAY 1-60` / `PLAY 1-61`
- Pause / Resume: `PAUSE 1-60` / `PAUSE 1-61` / `PLAY 1-60` / `RESUME 1-61`
- Next: nothing
- Update: `PLAY 1-61 "AMB" CUT 0 Linear RIGHT`
- Invoke: nothing
- Preview: nothing
- Stop: `STOP 1-60` / `STOP 1-61`
- Play Now: `PLAY 1-60 "CG1080I50" CUT 0 Linear RIGHT` / `PLAY 1-61 "AMB" CUT 0 Linear RIGHT`
- Clear: `CLEAR 1-60` / `CLEAR 1-61`
- Clear Video Layer: `CLEAR 1-60` / `CLEAR 1-61`
- Clear Channel: `CLEAR 1` / `MIXER 1 CLEAR` / `CLEAR 1` / `MIXER 1 CLEAR`

**AUTOPLAYGATEWAY**

- Load: nothing
- Play: nothing
- Pause / Resume: nothing
- Next: nothing
- Update: nothing
- Invoke: nothing
- Preview: nothing
- Stop: nothing
- Play Now: nothing
- Clear: nothing
- Clear Video Layer: nothing
- Clear Channel: nothing

**FOCUSGATEWAY**

- Load: nothing
- Play: nothing
- Pause / Resume: nothing
- Next: nothing
- Update: nothing
- Invoke: nothing
- Preview: nothing
- Stop: nothing
- Play Now: nothing
- Clear: nothing
- Clear Video Layer: nothing
- Clear Channel: nothing

**COMMANDGATEWAY**

- Load: nothing
- Play: nothing
- Pause / Resume: nothing
- Next: nothing
- Update: nothing
- Invoke: nothing
- Preview: nothing
- Stop: nothing
- Play Now: nothing
- Clear: nothing
- Clear Video Layer: nothing
- Clear Channel: nothing

</details>

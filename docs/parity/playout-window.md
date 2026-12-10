# Playout from the window: C++ vs Rust (item 160)

Re-audit of playing rundown rows from the window, after the shell wiring (on-air host #130, tabs host
#148) merged. Every item type, every playout action, triggered from the window the way an operator
does, against a scripted CasparCG server; the AMCP lines and their timing compared with the whole C++
client (inkvolcano/casparcg-client `main`, commit in
`crates/caspar-e2e/tests/fixtures/playout_window.ORIGINAL_COMMIT`) doing the same.

**Result: the Rust window sends byte for byte what the C++ client sends, for all 1,656 cells (46 item
types x 12 actions x keys, GPI, OSC) and for the timing rows (delay, duration, auto-play chain,
looping group), to the nearest 100 ms.** The 60-step smoke show (`oracle/smoke/rust.sh`) matches too.
Three window bugs stood in the way and are fixed in this pass (below).

## How it is checked

| | |
|---|---|
| Rundown | `crates/caspar-e2e/tests/fixtures/playout_window.xml`, written by `oracle/playout_window/make_fixture.py` from the compat corpus's `defaults.xml` (one row of each of the 46 types with every property at its default, as the C++ client saves it), each row on its own layer of server `Server`, Allow GPI on, media the fake server lists; Custom Command has a command per action; the group holds a still and a movie; then four timing rows |
| Actions | Load, Play, Pause/Resume (twice), Next, Update, Invoke, Preview, Stop, Play Now, Clear, Clear Video Layer, Clear Channel, in that order on every row |
| Keys | F1-F12 and Shift+F2 (`RundownTreeWidget::executePlayoutCommand`), real key presses through xdotool; the row is chosen with Home and Down as an operator would |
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
| After opening a rundown the tree did not have the keyboard focus, so Down, Up, Home and End did nothing until a row was clicked, and the F-keys kept playing the first row | `RundownTreeWidget::openRundown` ends with `treeWidgetRundown->setFocus()` | `RundownTabs::opened` after a file is read (open and reload) asks the view model for focus (`CoreRundownVm::request_focus`); the panel gives the focused pane's tree the focus on the next frame (`RundownPanel::focus_tree`) |
| The tabs workspace already said `Out::FocusTree` (pane switch, open from URL, search closed), but nothing in the window acted on it | `tree->setFocus()` in those places | the rundown panel takes `CoreRundownVm::take_focus` every frame and calls `focus_tree` |
| Several arrow keys arriving in one frame (fast presses, a remote keyboard, a key held down) all moved from the same row, so three Downs moved one row | Qt handles one key event at a time, each from where the last left the current row | the tree walks a cursor through the frame's keys (`rows::cursor_step_from`) |

Found while the audit ran on a branch before #148, and already fixed on `main` by then: the shell's
rundown held `BasicCommand`s, which play nothing (no command was sent from the window at all); Home and
End did not move the current row; the file's `allowremotetriggering` did not reach the rundown, so
`/control/play` and the other rundown controls were ignored.

## What the matrix shows about the original (kept)

- Pause/Resume on a still sends `PAUSE` then `PLAY`, on a movie `PAUSE` then `RESUME`; a group pauses
  each child and resumes the still with `PLAY`.
- Update (F6) on a movie or HTML row sends a full `PLAY` with the clip; on a still nothing.
- Clear, Clear Video Layer and Clear Channel on an HTML row all send `STOP`.
- Stop and Clear on a Grid row clear the mixer of layers 1-4; Clear Channel is `CLEAR 1` then
  `MIXER 1 CLEAR`, once per child on a group.
- File Recorder writes to layer 34448 (`ADD 1-34448 FILE ...`).
- Preview sends nothing when the server has no preview channel (this fixture's server has none).
- Separator, Playout Command (its key press acts on the rundown, not the server), the gateways, Stop
  Auto-Loops and GPI Output send no AMCP.
- After an auto-play group ends, the next top-level row plays on only if it has Auto Play too; a looping
  group keeps cycling until Stop on that group.

## Open gaps

These are not covered by the matrix and are left for the main thread:

1. **Preview with a preview channel.** The fixture's server has none, so F8 is only checked as "sends
   nothing". A second capture with `PreviewChannel` set on the device would cover the preview redirect.
2. **Auto-loop items** (an item's own Auto-Loop with its delay countdown) and **movie auto-play on
   end of clip** need the server to send OSC (`fake_server.py` sends none). The crate-level e2e tests
   (`crates/caspar-e2e/tests/rundown_to_servers.rs`, `onair_smoke.rs`) inject the OSC instead.
3. **Side channels.** GPI Output pulses, OSC Output messages, HTTP GET/POST and Shell Command are not
   AMCP, so the transcript does not show them; `crates/caspar-ui/tests/onair_host.rs` and
   `gpi_shell.rs` cover them in-process.
4. **Shadow servers and several servers.** One server only.
5. **The Playout menu by mouse.** See "Menu" above: same function as the keys on both sides, not
   clicked in either window.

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

# Visible timing: C++ client vs Rust client (work item 388)

What an operator sees happen over time: when a tooltip comes and goes, how a
menu or submenu opens, how the text cursor blinks, how the rundown follows the
keys. Both clients were recorded on video doing the same scene script and
compared frame by frame.

## How it is measured

`tools/timing/record.py` runs each client under its own Xvfb (1600x1000) with
openbox, drives it with XTest (python3-xlib) and records a region of the
screen with ffmpeg `x11grab` at 60 frames a second, without the pointer.
x11grab stamps each frame with the wall clock, the clock the script stamps its
events with, so "first frame that differs after the event" and "last frame
that changed after the event" (settled) come straight out of the video.
Frames are compared byte for byte.

```sh
python3 tools/timing/record.py \
    --client cpp=<casparcg-client build>/Shell/casparcg-client \
    --client rust=target/release/caspar-client \
    [--client rust-main=<another build>] [--scene tooltips] [--keep-video]
```

`<out>/summary.md` is the table below; `--keep-video` keeps the raw `.nut` videos (several GB per client)
(`ffplay -vf "drawtext=text='%{pts}'" <file>` steps through them). The C++
client builds on Linux as in `docs/acceptance.md`. The scenes use places in
the default layout, per client, while the layout sweeps (items 376-383) are
open; a scene whose effect never shows reports FAILED.

Times are from the event reaching the X server, at 60 fps (±17 ms). Under
Xvfb the Rust window paints with llvmpipe, which costs it one or two frames on
every change (`docs/performance.md#on-air-latency`); rows within that are a
match.

## Results (2026-12-10, 4-core container)

`rust-main` is main before this change, `rust` is with it.

| Measurement (ms) | C++ | rust-main | rust |
|---|---|---|---|
| tooltip: first one, after resting | 743 | 728 | 737 |
| tooltip: stays up at rest for | 9,600 | never goes | 10,000 |
| tooltip: next widget within 2 s (awake) | 26 | 243 | 53 |
| tooltip: next widget after 3 s rest (asleep) | 742 | 242 | 735 |
| tooltip: old tip hides after leaving | 325 | 26 | 35 |
| menu: open after click, settled | 22 | 241 | 50 |
| submenu: entry lit | 4 | 36 | 33 |
| submenu: open, settled | 254 | 236 | 266 |
| menu: closed after Esc Esc, settled | 20 | 69 | 65 |
| text cursor: blink half-period (median) | 500 | 500 | 500 |
| text cursor: flips in 4 s | 8 | 8 | 8 |
| rundown Down, row past the view: settled (median) | 29 | 190 | 47 |
| rundown Down, row past the view: settled (worst) | 39 | 216 | 78 |
| rundown held Down: first move | 18 | 78 | 50 |
| rundown held Down: picture changes in 2 s | 35 | 80 | 35 |

The C++ "first tooltip" row and Rust's differ by the frame grid; the C++ tip
stays 9,600 ms in this run because its 10 s timer started when the tip was
shown, a frame or two before it was on screen.

## What Qt does (Qt 6.4 source) and what changed

| Behaviour | Qt (C++ client) | egui default (rust-main) | Rust now |
|---|---|---|---|
| First tooltip | 700 ms after the last pointer move (`SH_ToolTip_WakeUpDelay`) | 500 ms still, then a 200 ms fade | 700 ms, no fade |
| Next tooltip | 20 ms if a tip was shown less than 2 s ago (`toolTipFallAsleep`, `SH_ToolTip_FallAsleepDelay`), else 700 ms | at once if any tip was on screen 0.2 s ago, plus fade | Qt's rule |
| Tooltip expiry | `10000 + 40 * max(0, chars - 100)` ms after the tip first showed (moving on the same widget does not restart it, `tipChanged` is false); back after a move once gone | never | the same: `caspar_common::tool_tip` gives the gate each tip's C++ text length (item 402) |
| Click, wheel, focus change | hide the tip, timers asleep; no tip while a button is held | hide on click | Qt's rule (only a real drag is let be, for its payload) |
| Dialogs in their own OS window | the same timers | the same egui rules | the same gate, one per window (an egui plugin) |
| Key press | stops the timers, tip stays (macOS: hides) | nothing | Qt's rule |
| Inactive window | no tooltips | tooltips | none |
| Leaving the widget | tip lingers 300 ms (`QTipLabel::hideTip`) | gone at once | the same: the gate keeps drawing what the tip last showed for 300 ms (item 402) |
| Submenu | opens after `SH_Menu_SubMenuPopupDelay`: Fusion 225 ms, Windows `SPI_GETMENUSHOWDELAY` (400 default), macOS 100 | first hovered frame + 200 ms fade | the same delay (`caspar_common::menu::menu_button`), no fade |
| Submenu to submenu | the open submenu stays up until the next one's delay is over and replaces it | swap in one frame | Qt's rule |
| Menus, popups, combo lists, windows | appear at once (Fusion, no `UiEffects`) | 200 ms fade (`Style::animation_time`) | at once |
| Scrolling a row into view | `scrollTo` jumps | animated 100-300 ms (`scroll_animation`), and one frame late | jumps, in the same frame as the selection |
| Press held long, released | still a click; drags start by distance only | over 0.8 s it is not a click and becomes a drag | Qt's rule (`max_click_duration` infinite) |
| Text cursor | `CursorFlashTime` 1000 ms period (Windows: `GetCaretBlinkTime() * 2`) | 500/500 ms | 500/500 ms, Windows from the OS |
| Key repeat | the OS's (X autorepeat) | the OS's, but each repeat started a scroll animation | the OS's |

The code: `caspar_common::qt_timing` (Qt's numbers and the tooltip timers as
a plain state machine, `TooltipClock`), `caspar_ui::qt_timing` (puts them
into egui's style and hides an egui tooltip until Qt would show it),
`caspar_common::menu::menu_button` (every menu and context menu; the test
`crates/caspar-ui/tests/qt_menu_timing.rs` fails on a direct
`ui.menu_button(`) and the rundown panel's `ensure_visible`.

## Not covered here

- Wheel scrolling, double-click interval and drag distance are item 282
  (PR #343, pointer habits); measure them with a wheel scene once it merges.
- Status message timeouts are already exact (3,000 ms default, `docs/parity/status-window.md`).
- Progress bars and flashes driven by the server (Activity panel, frozen-clip
  flash, Duration) run on Qt's timer intervals in the ported models
  (`caspar-panel-status`); recording them needs a server playing clips.
- Scroll bar fades: Qt's Fusion bars are always there, egui's floating bars
  fade in on hover. The scroll bar look is item 385.
- The menu bar opens on release, Qt on press (DIFFERENCES:
  `ui/menu-opens-on-release`, item 382).
- Windows: Qt there fades menus and tooltips when the system's UI effects are
  on (`SPI_GETMENUANIMATION`, `SPI_GETTOOLTIPANIMATION`). The Rust client
  never fades; the Windows harness (item 373) should record it.

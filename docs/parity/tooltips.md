# Tooltips and status tips (item 402)

What the C++ client shows when the pointer rests on a widget, and how the Rust
client does the same.

## Qt facts (measured)

`oracle/tooltips/qt_tooltips.cpp` measures these on Qt 6.4 (offscreen, Fusion)
and writes `crates/caspar-common/tests/golden/qt_tooltips.golden`, which
`caspar_common::tool_tip`'s tests read back.

| Fact | Qt | Rust |
|---|---|---|
| Disabled widget | shows its tooltip | `qt_tooltip` shows it too (egui's `on_hover_text` does not) |
| Child with no tooltip | shows the nearest parent's | the tip sits on the same frame/row the C++ sets it on |
| `WA_TransparentForMouseEvents` widget | never shows its own tip | no tip on that widget (Shotbox row label) |
| Action tooltip in a `QMenu` | never shown (`toolTipsVisible` is off; the client never turns it on) | menu entries carry no tooltip |
| Status tips | the client sets no `statusTip`, and `MainWindow` hides `QStatusBar` | nothing to show |
| Wake-up / fall-asleep | 700 ms / 2000 ms; expiry 10 s + 40 ms per char over 100 | `caspar_common::qt_timing::TooltipClock` (PR #368) |
| Place | pointer + (2, cursor height): 16 px on Linux, 32 on Windows; stays put; flips left/up at the screen edge | `tool_tip::place` |
| Plain text | not wrapped | not wrapped |
| Rich text | wrapped like `QTextDocument::adjustSize` | `qt_tooltip_rich` / `rich_text_width` |
| Look (Fusion) | `#ffffdc` fill, 1 px black border, black text, text at (4, 3) | `TipLook::FUSION` |
| Font size | the stylesheet's `QToolTip { font-size }` (11 px Default, 12 px Curve/Flat), which beats the FontSize setting | `theme::tooltip_px` |

## Where each tooltip sits

`tools/ci/tooltip-check.py` (CI, text-audits job) fails on any egui tooltip
call outside `caspar_common::tool_tip`, so every tip shows on disabled
widgets and looks like Qt's.

The Settings dialog has a C++ oracle of its own:
`oracle/tooltips/build.sh <casparcg-client clone>` builds the real
`SettingsDialog` and writes, for each of its 258 inputs, labels and buttons,
the tooltip Qt shows over it (walking up parents, skipping transparent ones)
to `crates/caspar-ui/tests/golden/settings_tooltips.golden`.
`settings_tooltips_match_the_original` in `crates/caspar-ui/tests/settings_window.rs`
hovers each one in the real Rust window and compares. Known differences are in
`settings_tooltips.known` (the colour rows' "..." buttons, which egui's colour
button replaces). Fixed by it: 31 missing or misplaced tips (labels whose
`.ui` tooltip was missing, combo and spin tips, the Refresh Library Interval
label greyed out with its field, buttons whose tooltip is their text).

Fixed elsewhere: Shotbox rows show the note hover over the whole row (the
C++ label is transparent for the mouse, so its "%1 on %2" tip never shows);
Simple Mode keys show the note only when there is one; Find/Replace shows the
rich-text match in the Text column only; Readiness shows its reason on the
reason column only; the Server Status menu shows no tooltips.

## Left

- The Windows (vista style) tooltip colours and margins are not measured;
  `TipLook::WINDOWS` is a best guess.
- The time-trigger badge (`TimeTriggers.cpp`, "⏰ 12:00:00" with a
  "Fires at ..." tooltip on the row) is not drawn in the Rust rundown at all;
  `caspar_ops::time_triggers::TimeTriggers::badge` has the text, tooltip and
  colours, but the rundown panel has no place for it yet.
- Hover notes on Shotbox and Simple Mode show the note text, not the
  reference picture.

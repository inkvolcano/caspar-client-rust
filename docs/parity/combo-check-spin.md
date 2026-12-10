# Combo, check and spin boxes: behaviour (item 397)

What real Qt 6.4 widgets do, recorded by `oracle/widget_behaviour/build.sh`
(the Windows and Fusion styles, with the client's Flat style sheets) into
`crates/caspar-widgets/tests/golden/behaviour.txt`, and replayed by
`crates/caspar-widgets/tests/behaviour.rs` through the models the Rust
widgets run on. Spin box typing and stepping per locale have their own oracle
(`oracle/number_fields`).

## QComboBox (not editable)

| Input | Closed box with focus | Open list |
|---|---|---|
| Up / Down | previous / next entry (a change) | move the highlight |
| Page Up / Page Down | previous / next entry, one, not a page | move the highlight by the visible rows less one |
| Home / End | first / last entry | first / last row |
| Alt+Up | like Up | like Up |
| Alt+Down, F4 | open | close, nothing picked |
| Space | open | nothing |
| Enter | not used: the dialog's default button | pick the highlight |
| Esc | not used: the dialog closes | close, nothing picked |
| Ctrl+Up/Down, Left, Right | not used | nothing |
| A character | type-ahead: select the first entry starting with what was typed within 400 ms, case-insensitively, searching after the current entry for a new string | the same on the highlight |
| Wheel | one entry per event, without the focus; the wheel gives the focus (`Qt::WheelFocus`). Inspector and Simple Mode boxes (`WheelGuard`) only once focused | nothing |
| Mouse press on the box | opens the list | closes it (outside the list) |
| Mouse release on a row | | picks it, unless the list opened under 400 ms ago and no press came inside the list since, or the mouse opened it and has not moved 10 px |

Type-ahead quirk kept from Qt 6: the same key typed quickly ("bb") finds
nothing and the selection stays; the same key after a pause goes to the next
match (Lemon, Lime, Lemon).

The list drops below the box with ten rows at most in the Windows style (or
above it when there is no room below); in Fusion (Linux) and the macOS style
it lies over the box with the current row on it and shows every row the
screen has room for. The Rust client follows the OS (`drops_below`).

Signals: a key, the wheel or a pick that changes the entry emits
`currentIndexChanged` and `activated`; picking the current entry again emits
`activated` alone; `setCurrentIndex` from code emits only
`currentIndexChanged`. The Rust boxes report the change only
(DIFFERENCES `widgets/only-changes-reported`).

## Editable QComboBox

Up/Down change the entry and the text; Home/End move the cursor in the text.
Enter is `editingFinished` and also reaches the dialog. Opening the list ends
the edit (`editingFinished`). Typing completes inline (case-insensitive). The
client's editable boxes (watch folder, NDI source, invoke, Sheets template,
OSC output target) keep egui's list.

## QCheckBox

Space presses it and toggles it on release (no autorepeat); Enter is the
dialog's; Up/Left move the focus to the previous control, Down/Right to the
next; a click toggles only on the indicator or the text. Signals on a toggle:
`toggled`, `stateChanged`, `clicked`. Tristate (unused in the client) cycles
unchecked, partly checked, checked. The style sheets' `:pressed` images are
commented out, so a pressed box looks the same.

## QSpinBox

Up/Down/Page Up/Page Down step (Page by ten), each a `valueChanged`; Enter
emits `valueChanged` again with the same value, then `editingFinished`, and
reaches the dialog; Tab out emits `editingFinished`. The wheel steps without
the focus and gives it the focus, except under `WheelGuard`.

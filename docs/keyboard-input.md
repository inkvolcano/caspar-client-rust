# Typing: input methods, keyboard layouts, numbers

How the client takes text and keys from people who do not type on a US
keyboard in English, compared with the C++ client (Qt 6). Items 275 to 279.

## What is in place

- **Input methods (IME).** Every text field is an egui `TextEdit`, which
  switches the input method on while it has the focus and tells it where the
  cursor is (eframe passes `set_ime_allowed` and `set_ime_cursor_area` to
  winit), so the candidate window opens beside the text as in Qt. While a
  pre-edit is open, its keys belong to the input method: they reach no
  shortcut and do not edit the field (`egui_input::Composition`, run in
  `CasparApp::raw_input_hook`, before egui drops the focus on Esc). A
  pre-edit that the system never closes (macOS sends nothing when the
  operator clicks elsewhere) ends when the focus moves. Spin boxes take the
  committed text and check it then, not every pre-edit step.
- **Dead keys and AltGr.** These are the system's: winit hands egui the
  finished character (`é` from `´` then `e`, `@` from AltGr+Q on German) as
  text. On Windows winit drops the Ctrl and Alt that Windows reports with
  AltGr, so AltGr characters type instead of firing Ctrl+Alt shortcuts (the
  client has none).
- **Keyboard layouts.** Shortcuts take the key the layout produced, as Qt
  does. With Shift held on a digit or punctuation key the shortcut map also
  tries what Qt's `possibleKeys` tries (`egui_input::possible_keys`). Ctrl
  with a non-Latin letter (Russian, Greek) is the Latin letter at that place,
  as in Qt. Where it differs: crates/caspar-ui/DIFFERENCES.md, Keyboard.
- **Numbers.** Spin boxes show and read numbers in the system locale
  (`0,500` and `1.234` under `nl_NL`; `1 234,5` under `fr_FR`; Arabic and
  Persian digits), with Qt's rules for every locale Qt knows
  (`qtcompat::locale`, `qtcompat::spin`). What is saved, sent to the server
  and written in rundown files stays C locale (`0.5`).

- **Text in other scripts.** Labels in any script, emoji sequences and
  combining marks are kept exactly through the clipboard, rundown files and
  the database. Long names are cut as Qt cuts them, between whole
  characters. egui draws right-to-left text unreordered and unshaped and
  emoji sequences as their parts: crates/caspar-ui/DIFFERENCES.md, Text in
  other scripts.

## Checked

- `oracle/keyboard_layouts/build.sh`: 3,582 presses (main block, function
  and editing keys; Ctrl, Shift, Alt, AltGr) on US, French and Belgian
  AZERTY, German and Swiss QWERTZ, US Dvorak, Swedish, Norwegian and
  Russian+US, through Qt's own xkb code (`QXkbCommon::keysymToQtKey`,
  `possibleKeys`). `tests/keyboard_layouts.rs` plays each through the
  client's keyboard as eframe would send it: the same shortcut fires except
  the two differences listed in DIFFERENCES.md.
- `tests/keys.rs`: `an_input_method_pre_edit_keeps_its_keys` (F2, Esc,
  Ctrl+F and Backspace during a pre-edit in the real window, then the
  commit), `layout_keys_reach_the_shortcuts`.
- `oracle/number_fields/build.sh`: 5,061 QLocale number cases in twelve
  locales and 200 real `QSpinBox` sessions in nine locales
  (`crates/qtcompat/tests/locale.rs`, `crates/caspar-widgets/tests/spin_oracle.rs`).
  Every spin box of Settings (37) and the Inspector (398) has the original's
  range, step and text (`settings_window.rs`, `inspector_window_tests.rs`),
  and a comma typed under `nl_NL` saves a point
  (`a_comma_locale_shows_commas_and_saves_points`).

- `caspar-commands/tests/text_round_trip.rs` (copy, paste, save, open), and
  the same strings in the rundown XML and database differentials against the
  C++ client (500 and 30 live seeds run for item 276);
  `caspar_widgets::elide_right` tests (clusters kept whole, spaces kept,
  empty when "…" does not fit).

## Still to check by hand

The cloud machines have no input methods, no Windows or macOS keyboards and
no people. For each, use a rundown with a few items and the Inspector open.

**Input methods**

1. Windows, Microsoft Pinyin: double-click an item label in the Inspector,
   type `ceshi`. The candidate window opens at the field. Press F2: nothing
   plays. Press Space: 测试 is in the label. Press F2: the item plays.
2. Windows, Microsoft Japanese IME: in the rundown search (Ctrl+F) type
   `tesuto`, Esc cancels the pre-edit and leaves the search open (a second
   Esc closes it).
3. macOS, Pinyin – Simplified, and Japanese – Romaji: the same two steps.
   Then type `ce` and click another field: typing there types normally.
4. Linux, IBus (Pinyin, Anthy) and Fcitx5: the same; under Wayland too.
5. Korean (2-Set) on any of them: hangul composes in the Library filter and
   in Find and Replace.

**Dead keys and AltGr**

6. Windows, US-International: `'` then `e` types é in a label; `'` then
   Space types `'`.
7. German: AltGr+Q types @, AltGr+E types €, `^` then `a` types â, in the
   Inspector name field and in Settings > Servers > name.
8. Polish (programmer's): AltGr+A types ą and fires nothing.
9. macOS, US: Option+E then E types é; ABC Extended: Option+A then A.

**Layouts**

10. French AZERTY on Windows and macOS: Ctrl+& (the 1 key) assigns the
    selection to bank 1; note what Ctrl+Shift+1 does (Qt on Windows has not
    been measured).
11. German: Ctrl+Z undoes (the key labelled Z), Ctrl+Y redoes; F-keys with
    Shift go to the preview channel.
12. Dvorak: Ctrl+F (the key labelled F, on the US Y) searches.
13. Swedish: Ctrl+Shift+N toggles Autostep.

**Numbers**

14. Windows, region Dutch (Netherlands): Inspector opacity shows `1,00`;
    type `0,5` and Enter; File > Save; the file has `0.5`.
15. macOS, region Germany: the same; Settings > Rundown spin boxes show
    German separators.

Write what differs into the list below.

## Known gaps

- On Windows and macOS the separators come from the region format (a
  decimal symbol changed by hand is followed), but the minus sign and digits
  come from Qt's table (DIFFERENCES.md ui/number-locale-other-symbols-from-table).
- Qt's Windows and macOS key mappers were not run: the layout oracle is
  Qt's X11/Wayland code. The client's rule is the same on every OS.

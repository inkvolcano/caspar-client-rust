# The macOS menu bar (item 280)

## What the C++ client shows

`MainWindow::setupMenu()` builds a `QMenuBar`; on macOS Qt makes it the global
menu bar. No action sets a `QAction::MenuRole`, so every one keeps
`TextHeuristicRole`, and Qt 6.4's Cocoa plugin (`qcocoamenuitem.mm`
`detectMenuRole`, `qcocoamenuloader.mm`) moves three of them into the
application menu by their text:

| Client entry | Role | In the application menu |
|---|---|---|
| Help > About CasparCG Client... | About | "About CasparCG Client" |
| Edit > Settings... (Ctrl+,) | Preferences | "Preferences..." Cmd+, |
| File > Quit | Quit | "Quit CasparCG Client" Cmd+Q |

The application menu, in order: About, separator, Preferences..., separator,
Services, separator, Hide CasparCG Client (Cmd+H), Hide Others (Opt+Cmd+H),
Show All, separator, Quit. The name is the bundle's `CFBundleName`. Qt
collapses the separators left behind (`syncSeparatorsCollapsible`), so File
ends with Export As-Run Log... and Edit with Find and Replace.... Qt adds no
Window menu, so the C++ client has no Cmd+M (Minimize) either. Help > View
Help (Ctrl+H) is disabled, so it never meets Cmd+H.

Keys: Qt offers each key to the focused widget (`ShortcutOverride`) before
the menu's key equivalent, so a field keeps Cmd+Z, Cmd+Home, Shift+C.

## The Rust client

`caspar_ui::native_menu` builds the same bar from `menu::menu_bar()` on every
OS (tested on Linux), and on macOS puts it on screen with `muda`
(`native_menu::mac`), replacing winit's default menu, whose Quit was
`terminate:` and skipped the unsaved-changes prompt. The in-window menu bar
is not drawn on macOS (`CASPAR_IN_WINDOW_MENU=1` brings it back).

- Enabling, ticks and the Undo/Redo text follow the window every frame, the
  same state the in-window menus read (`docs/parity` shell menus).
- A key equivalent is set only while the focused field does not keep that
  key (`shortcuts::field::claims`), Qt's `ShortcutOverride` rule.
- While a dialog is open every menu is greyed.
- Chosen entries run as the in-window menu's commands; Quit is the client's
  own Quit.

Tests: `native_menu::tests` (layout, roles, states; every OS) and
`tests/mac_menu_bar.rs` (the real AppKit menus, macOS CI; `harness = false`
because AppKit menus need the main thread).

Differences: `ui/mac-menu-playout-hotkeys-unbound`,
`ui/mac-open-recent-read-every-2s` in `crates/caspar-ui/DIFFERENCES.md`.

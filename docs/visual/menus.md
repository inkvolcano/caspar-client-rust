# Visual parity: every menu

Work item 382. Extends [window-chrome.md](window-chrome.md) from the eight
menu bar menus to every menu the client opens: the menu bar's menus and their
submenus, the right-click menus (rundown row, rundown tab, Library tree, Clock,
text field) and every panel's ≡ menu with its Size Mode / Anchor / Move
submenus, in Flat (all of them) and Curve and Light (the most used ones).

Each picture is C++ on the left, Rust in the middle and the difference on the
right (magenta where a pixel differs by more than 24 in any channel). The
panels themselves still differ in places (other items own their insides); look
at the menus.

## How to run it

```sh
git clone --recurse-submodules https://github.com/inkvolcano/casparcg-client ../casparcg-client
tests/visual/menus/run.sh ../casparcg-client
```

`run.sh` builds both clients, starts one Xvfb screen per client so both run at
once, and runs `capture.py` on each, then window-chrome's `compare.py`. A
scene in `scenes.txt` is a theme and a list of steps: `menu=<title>` clicks a
menu bar title, `hover=`, `click=` and `rclick=` move, click or right-click at
a point, `key=` presses keys. Points are named in `points.json` with each
client's own coordinates (the two windows do not put every panel on the same
pixels yet), or given as `x,y`. The picture is the screen from the window's
corner, so a menu that leaves the window (the C++ ≡ menus of the right-hand
column do) is in it.

## Pictures

C++ on the left, Rust on the right, cropped around each open menu.

- Menu bar (File; Rundown; Help > Bug Report): ![](menus/Flat-menu-bar.png)
- Right-click menus (rundown row; row > Colorize Item; Library tree): ![](menus/Flat-right-click.png)
- Panel ≡ menus (rundown; Activity; Library > Size Mode): ![](menus/Flat-panel-menus.png)
- Curve (Rundown menu, rundown row, rundown ≡): ![](menus/Curve.png)
- Light (same three; the C++ CMake build loads no Light stylesheet, known
  issue 51, so its Light menus are unstyled Fusion): ![](menus/Light.png)

## What the C++ menus do, measured

Qt 6.4 with the client's stylesheets (`QMenu`, `QMenu::item`,
`QMenu::indicator`, `QMenu::separator` rules), read off the C++ pictures:

| What | C++ (Qt) |
|---|---|
| Entry height | 24 px (`padding-top: 3px`, `padding-bottom: 4px`, 17 px line); Light 25 |
| Text start | `padding-left` (20 px; 0 for `#menuView`, `#menuRundown`, `#menuOther`) plus a 26 px check column when any action of that menu is checkable; every entry of such a menu moves |
| Check mark | a tick 12 px wide at 7 px from the menu's left edge, whatever the padding; exclusive groups (`QActionGroup`) draw the same tick |
| Shortcuts | left-aligned in one column that starts `padding-right` (19 px) plus the widest shortcut from the right edge; an entry with a shortcut is 12 px wider than its text (`QCommonStyle`), so a menu is its widest entry plus that column |
| Icons | 16 px at 8 px from the menu's edge; a menu with icons moves every entry's text 19 px right (Tools submenus: text at 39 px) |
| Submenu arrow | a thin chevron against the right edge |
| Separators | Flat one 45 grey row, Curve two (40 over 69), Light 195 over white |
| Mnemonics | `&x` shows `x` underlined, also where it was not meant: Activity's "Big & Bold Mode" shows "Big _Bold Mode" (an underlined space) |
| Right-click menu | top-left corner one pixel above the pointer; nothing is lit and no submenu opens until the pointer moves |
| Frame | Flat none, Curve 1 px 42 grey, Light 1 px 171 grey; square corners, no shadow, no margin |

## What changed in the Rust client

Before this item only the menu bar's menus followed the C++ look. Right-click
and ≡ menus were egui's own popups (rounded frame, shadow, 6 px margins, egui
separators with space around them, egui check boxes and radio buttons for
checkable actions), shortcut texts were right-aligned per entry, the View,
Rundown and Other menus had the wrong text indent, and the arrows were egui's
filled triangles.

Now `caspar_common::menu` draws every menu:

- the window gives it the theme's `QMenu` look once per frame
  (`MenuChrome::look`, `menu::provide`); `menu::context_menu`,
  `menu::menu_button` and `menu::config` open every popup in it, and
  submenus inherit it;
- `menu::Item` lays an entry out as above (check column for the whole menu,
  shortcut column, tick, chevron, mnemonic underline, no highlight before the
  pointer moves); `check_entry`, `radio_entry`, `toggle_entry`, `entry`,
  `submenu` and `separator` are the short forms every panel uses.

Text fields: Qt's standard `QLineEdit`/`QTextEdit` menu (&Undo, &Redo,
Cu&t, &Copy, &Paste, Delete, Select All, scene `Flat-field`) is drawn by
`caspar_common::text_field` through `menu::context_menu` and `menu::Item`,
so it has the QMenu look, the shortcut column and the menu-item roles.

Found on the way: the Library tree opened no right-click menu on the first
right click of a row that was not selected yet (Qt selects the row, then opens
the menu). Fixed.

Behaviour fixed after the review of PR #366:

- **Esc in a submenu closes that submenu only** (`QMenu::keyPressEvent`
  hides the menu that has the keys); its entry stays highlighted in the
  parent; keys that were in the submenu go back to that entry, and a widget
  outside the menu (the rundown tree) keeps them. egui closed the whole
  chain. `menu::submenu` takes the Esc.
- **Press, drag, let go.** `QMenuBar` opens a menu on the press (a press
  on the open title shuts it; the release on the title leaves it), and
  `QMenu` triggers the entry a button is let go over when the press was the
  menu's (`QMenuPrivate::mouseDown`): on an open menu or on the title that
  opened it, and once the pointer has moved. A drag that began on a rundown
  row and ends over an open menu triggers nothing.
- **Esc in a mouse-opened menu bar menu** shuts it and leaves the bar in
  keyboard mode with the title lit (`setKeyboardMode(true)`); the next Esc
  leaves the bar, so it never reaches the window's shortcuts (the panic
  clear).
- **Submenus wait for Qt's popup delay** (`SH_Menu_SubMenuPopupDelay`,
  #368) inside `menu::submenu`, counted from when the pointer moves on the
  entry.
- **Mnemonic underlines follow the platform** (`SH_UnderlineShortcut`):
  every `&x` underlined on Linux, only with Alt cues on Windows, none on
  macOS (`caspar_common::mnemonic`).
- Every entry reports Qt's role (menu item, check menu item) with its
  shortcut as a key binding.

## Still different

- **A right-click menu opens on the release, not the press.** On Linux and
  macOS Qt sends `QContextMenuEvent` on the right press, so right-press,
  move, let go picks an entry. The rundown and Library rows pick their
  menu's row on the right click, so opening on the press needs their
  selection to follow the press first. Follow-up in this item, not a
  deliberate difference.

- **A menu stays inside the window, for now.** Qt's ≡ menus in the
  right-hand column (and long submenus near the bottom) open past the
  window's edge; egui draws every popup inside the window, so they flip to
  the left of the button or move up. This is not accepted as a difference:
  the plan is to show a menu that does not fit in its own borderless OS
  popup window (an egui immediate viewport placed in screen coordinates,
  drawn with the same `caspar_common::menu` code), handed to the thread that
  makes dialogs real OS windows.
- Panels whose ≡ button or rows sit elsewhere (items 181-188 own the
  panels) open their menus a few pixels away from where the C++ ones open.

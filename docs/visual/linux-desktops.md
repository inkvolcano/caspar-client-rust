# Visual parity on Linux desktops: GNOME and KDE side by side

Work item 390. The other Linux harnesses (`tests/visual/*`) draw both clients
under bare Xvfb with no window manager. On a real Linux desktop the desktop
draws part of what an operator sees and decides part of how the client
behaves: the title bar, the file dialogs, the message-box icons, the
clipboard, the dock or task-bar icon and the display scale. This harness
runs the C++ client (Qt 6.4.2 as Ubuntu 24.04 ships it) and the Rust client
on the two desktops Linux venues mostly run:

- **GNOME 46 on Wayland**, Ubuntu 24.04's session (`ubuntu:GNOME`, Yaru
  theme and icons, the Ubuntu dock, Xwayland for X11 clients);
- **KDE Plasma 5.27 on X11**, Kubuntu 24.04's default session (Breeze,
  KWin's title bars).

## How to run it

```sh
# Ubuntu 24.04 packages (see the header of desktop.sh for the full list)
sudo apt install xvfb gnome-shell gnome-session ubuntu-session yaru-theme-gnome-shell \
  gnome-shell-extension-ubuntu-dock xwayland xdg-desktop-portal-gnome qt6-gtk-platformtheme \
  qt6-wayland yaru-theme-gtk yaru-theme-icon fonts-ubuntu kwin-x11 plasma-desktop \
  plasma-workspace xdg-desktop-portal-kde breeze breeze-icon-theme fonts-noto-core \
  libkf5globalaccel-bin xdotool imagemagick tesseract-ocr wl-clipboard xclip libgtk-3-dev
cargo build --release -p caspar-client --features gtk-dialogs   # or caspar-client/release
tests/visual/desktops/run.sh ../casparcg-client/build/Shell/casparcg-client target/release/caspar-client
```

- `desktop.sh gnome|kde [scale]` starts one desktop headless: GNOME Shell as
  a nested Wayland compositor inside Xvfb `:50`, or KWin + plasmashell on
  Xvfb `:60`, with the distribution's theme, fonts and button layout. At
  scale 2 GNOME's monitor scale is 2; on Plasma the settings System
  Settings > Display writes at 200 % are written (`Xft.dpi` 192,
  `QT_SCREEN_SCALE_FACTORS`).
- `drive.py <desktop> cpp|rust <binary> <out>` starts the client afresh for
  each scene (fresh home and database, the smoke rundown, the scripted
  server of `oracle/smoke`), finds menu titles and entries by reading the
  screen (tesseract), presses keys with xdotool on the outer display (the
  nested compositor forwards them) and grabs the whole screen, so the title
  bar, dock or panel and every system dialog are in the picture.
  `scenes.json` records what the desktop knows the window by (the Wayland
  app_id from `WAYLAND_DEBUG`, the X11 `WM_CLASS`) and what the clipboard
  offers after Ctrl+C.
- `compare.py <out>` writes C++ | Rust sheets per scene and `summary.md`.

Container notes: GNOME Shell asks logind for the session unless
`/run/systemd/seats` is absent, and needs a system bus (`dbus-daemon
--system`); run the desktops as an ordinary user (as root GNOME shows a
"privileged user" banner). Mutter's Xwayland needs `XAUTHORITY` (the
`.mutter-Xwaylandauth.*` file in the runtime directory), which `drive.py`
passes on, as the Ubuntu session does. A full run takes about 20 minutes
on four cores (each start waits 12 s; OCR is most of the rest).

## Scenes

`window`, `menu-File`, `dialog-About`, `dialog-Settings`, `file-Open`
(Ctrl+O), `file-SaveAs` (Ctrl+Shift+S), `message-Information` (File >
Export As-Run Log with nothing aired: a `QMessageBox::information`) and
`clipboard` (click the first rundown row, Ctrl+C, read the clipboard).

## What was found and fixed

| What | C++ (Qt 6.4) | Rust before | Now |
|---|---|---|---|
| Title bar on GNOME | Qt draws its own: the `bradient` decoration (30 px `#efefef` bar, 22 px window icon, title in Open Sans 14 px centred, 1-2 px black glyph buttons, 3 px borders, 3 px rounded corners), because mutter offers no server-side decorations | winit's fallback frame: a dark bar with square buttons, no title, no icon | The same frame drawn by `caspar_common::wayland_frame` (measured to the pixel: buttons at `width - 26/49/72`, title cap height 10 px), with Qt's hit areas, cursors and click-on-release buttons; only where the compositor has no `zxdg_decoration_manager_v1` (Qt's test), so KDE/Sway keep their own |
| Wayland app_id, window icon | `casparcg-client`; `Widgets/Images/CasparCG.png` | Already the same on main (item 383, `window_chrome`); this run confirmed both on GNOME and KDE | Uses `window_chrome::WINDOW_ICON_PNG` in the drawn title bar too |
| File dialogs on GNOME | Qt's `gtk3` platform theme (installed with Qt on Ubuntu) opens GTK 3's `GtkFileChooserDialog` in the process: "Cancel"/"Open" or "Save", filter "Rundown " | The portal's GTK 4 chooser (xdg-desktop-portal-gnome): "Select" button, other layout | GTK 3's chooser with Qt's settings (`caspar_ui::file_dialog`, `gtk-dialogs` feature, on in releases), chosen by Qt 6.4's own rule (`QGenericUnixTheme::themeNames`) |
| File dialogs on Plasma 5 | Qt 6 has no KDE theme there, so Qt shows its own widget `QFileDialog` (Look in, sidebar, detail view, Qt's built-in pictures; Breeze icons only when Qt's SVG icon plugin, libqt6svg6, is installed) | The portal's KDE dialog (what Qt 6 shows on Plasma 6) | The same dialog ported (`caspar_ui::qt_file_dialog`): its own process and KWin window, transient and modal for the main window, laid out from `oracle/file_dialog` (sizes, labels, buttons, columns, rows, locale sizes and dates, MIME types and icons), the same keys, warnings and overwrite question, and the same `[FileDialog]` settings in `QtProject.conf` (history, last folder, view mode, sidebar width and places) |

Pictures (C++ left, Rust right) are in the project files under
`rust-rewrite/linux-desktops/`.

## Same on both

- KDE (X11): both windows get KWin's Breeze title bar and are placed at
  the same spot; the task bar shows the client's icon for both.
- Fonts: both clients draw their own Open Sans (the C++ sets
  `QFont("Open Sans")` for the application; the Rust client embeds the same
  files), so the desktop's font (Ubuntu 11, Noto Sans 10) only shows in the
  title bar on KDE (KWin's) and in the GTK file dialog, which are now the
  same for both. Neither uses the desktop's icon theme for its own icons
  (the C++ has no `QIcon::fromTheme`).
- Scale 2: both follow the desktop (GNOME's monitor scale on Wayland,
  `Xft.dpi` and `QT_SCREEN_SCALE_FACTORS` on Plasma X11); the drawn title
  bar scales with the window as Qt's does.

## Left, with owners

- **Dialogs as their own windows** (PR #381, EL-2 in #380): on GNOME every
  C++ dialog (Settings, About, message boxes) is a separate window with the
  same bradient frame, and the main window's title greys while one is open.
  Once dialogs are `OsWindow`s they need `caspar_common::wayland_frame::Frame`
  too (call `decide()` once, `with_decorations(false)` and
  `with_transparent(true)` when `drawn()`, then `Frame::show` first in the
  window's pass).
- **Message-box icons come from the desktop in the C++.** On GNOME Qt's gtk3
  theme takes the icon theme's (Yaru's) `dialog-information` etc., and the
  buttons carry icons (a green tick on OK, `SH_DialogButtonBox_ButtonsHaveIcons`);
  on Plasma 5 (no Qt 6 KDE theme) Qt's own built-in pictures (the speech
  bubble "i", the tick on OK). The Rust boxes show one fixed set of pictures
  and no button icons. Needs a freedesktop icon-theme lookup on Linux;
  belongs with the message-box work (`dialog-chrome`).
- **Clipboard on GNOME Wayland**: on main the Rust client copies rundown rows
  through arboard's X11 clipboard; mutter does not pass an X11 selection to
  Wayland applications unless an X11 window has focus, so nothing else (nor
  the C++ client) can paste them. PR #343 (`os_clipboard.rs`,
  ClipboardBridge) copies through the window's own Wayland connection;
  re-run the `clipboard` scene after it merges. On KDE the text arrives
  (1017 characters, the same XML); Qt offers `text/plain` as well, the Rust
  client `text/plain;charset=utf-8`.
- **The Plasma 5 file dialog** has no right-click menu (Rename, Delete,
  Show hidden files, New Folder), no file-name completer popup, no size grip,
  and does not save the column widths (`treeViewHeader`, which it keeps as
  the C++ left it). DIFFERENCES `ui/plasma-5-file-dialog-no-context-menu`.
  Re-run `oracle/file_dialog/build.sh <casparcg-client>` inside the KDE
  desktop (`source` its env) for the measured facts.
- **Right click on the drawn title bar** opens no window menu (egui has no
  `show_window_menu`). DIFFERENCES `common/right-click-drawn-title-bar-opens`.
- Panel contents differ in these pictures as they do under Xvfb; they are
  the other visual items' (see `docs/visual/*.md`).

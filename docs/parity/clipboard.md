# Copy and paste between the C++ and the Rust client (item 281)

## What goes on the system clipboard

Both clients copy rundown rows as text: `RundownTreeBaseWidget::copySelectedItems`
calls `QClipboard::setText(xml)` and paste reads `QClipboard::text()`; the Rust
client writes and reads the same XML (`caspar-rundown-tabs` clipboard, pinned
against the C++ by the tabs clipboard oracle). There is no custom MIME type on
the clipboard, so the OS path is plain text and the only rules are Qt's:

| OS | Qt | Rust client |
|---|---|---|
| Windows | `CF_UNICODETEXT`; writing adds `\r` before each bare `\n`, reading stops at NUL and turns `\r\n` into `\n` (`QWindowsMimeText`) | the same conversion (`os_clipboard`); before item 281 it wrote bare `\n` and kept the C++ client's `\r` |
| X11 | `UTF8_STRING`, `text/plain;charset=utf-8` | arboard offers and asks the same targets |
| macOS | `public.utf8-plain-text` | the same (arboard) |
| Wayland | the compositor's data device, through the window | arboard's data-control protocol where the compositor has it; the window also copies through its own seat (smithay-clipboard) and a paste key uses the text the window read, so GNOME (no data-control) works too |

Fixed on the way: eframe was built without its `clipboard` feature, so text
fields (and the Inspector's copy) only reached the window's own memory, never
the system clipboard. caspar-ui now turns it on.

## Checked

- `rundown_vm::tests::rows_cross_the_system_clipboard_to_qt_and_back`: rows
  copied in the Rust window are what Qt's `QClipboard::text()` reads, and text
  Qt's `setText` put there pastes as rows, through the real X11 clipboard.
  Needs `oracle/clipboard/build.sh` (qt6-base-dev) and a display; CI job
  `platform-habits`:

  ```sh
  oracle/clipboard/build.sh
  CASPAR_QT_CLIPBOARD=$PWD/oracle/clipboard/build/qt_clipboard \
    xvfb-run -a cargo test -p caspar-ui --lib -- rows_cross shell_clipboard
  ```
- `os_clipboard::tests`: Qt's Windows line-end rules.
- Wayland and Windows were not run live here; the rules come from Qt 6.4's
  `qwindowsmime.cpp` and the code paths are unit-tested.

## Not possible

Library rows and dragged rundown rows travel between two C++ clients by drag
and drop (`application/library-item`, `application/rundown-item`). winit
cannot drag to or from other programs, so between the C++ and the Rust
client rows go by Copy and Paste (`ui/no-drag-between-clients`).

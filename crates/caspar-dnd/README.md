# caspar-dnd

Drag and drop between programs in the C++ client's MIME formats
(`application/rundown-item`, `application/rundown-clone`,
`application/library-item`, `application/library-dataitem`), plus files
from a file manager. `caspar-ui::os_dnd` joins it to egui's own drags. See
the crate docs for how each OS is done, and `DIFFERENCES.md`.

## Tests

- `src/xdnd.rs`: the XDND messages and the source's state machine.
- `tests/x11_xdnd.rs`: two windows of one process drag to each other over a
  real X server, the pointer driven with XTest (runs under `xvfb-run` in CI).
- `src/platform/windows.rs` `ole_round_trip`: the data object and drop target
  through COM (Windows CI).
- Wayland: `tools/wayland/dnd.py` (the linux-desktop job) runs two clients
  on a headless sway with a virtual mouse and a GTK stand-in for a file
  manager, and checks rows between windows, out and back, Library entries and
  a picture onto a row; with the C++ binary it adds C++ <-> Rust and
  C++ <-> C++ (`docs/parity/wayland.md`).
- `src/qt_mac.rs`: Qt's macOS pasteboard type names.
- `src/platform/macos.rs` `pasteboard_round_trip`: the drag layout through a
  real `NSPasteboard` (macOS CI).
- `tests/macos_qt.rs`: real drags between a Qt 6.5.3 window
  (`oracle/dnd_mac`, `dnd_peer`) and a window with the macOS backend, both
  ways, rows and Library entries, out and back into its own window, and a
  file that must still reach the window's own (winit's) file drop, the
  mouse driven with posted Quartz events; and the general pasteboard read
  and written by Qt's own code. `.github/workflows/macos-dnd.yml` runs it:

  ```sh
  cmake -S oracle/dnd_mac -B oracle/build/dnd_mac && cmake --build oracle/build/dnd_mac
  CASPAR_QT_DND_PEER=$PWD/oracle/build/dnd_mac/dnd_peer cargo test -p caspar-dnd --test macos_qt
  ```

  The terminal it runs from needs the Accessibility permission (System
  Settings, Privacy & Security), or the posted mouse events go nowhere.

## Against the C++ client by hand (Linux)

Build the C++ client (`docs/acceptance.md` has the packages), then:

```sh
Xvfb :99 -screen 0 1920x1080x24 -noreset & DISPLAY=:99 openbox &
HOME=/tmp/cpp DISPLAY=:99 casparcg-client --rundown cpp.xml &
HOME=/tmp/rust DISPLAY=:99 target/debug/caspar-client --rundown rust.xml &
DISPLAY=:99 wmctrl -r "build 321" -e 0,0,0,960,1050
DISPLAY=:99 wmctrl -r "build 322" -e 0,960,0,960,1050
```

Drag rows and Library entries (Tools work without a server) between the two
windows with `xdotool mousedown 1`, a few `mousemove`s and `mouseup 1`, with
`keydown ctrl` for a linked-clone drag. Checked on 2026-12-10: rows and
Library entries both ways, Ctrl drags, a Rust drag out and back into its own
window, and a move inside the Rust window. The C++ client deleted its
selected row when rows were dropped on it (C++ KI 100).

On Windows and macOS, the same with the two clients side by side and a real
mouse. On macOS the drag leaves the Rust window as a Cocoa drag only once the
pointer is outside it.

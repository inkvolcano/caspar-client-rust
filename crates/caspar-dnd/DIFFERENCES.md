# caspar-dnd: deliberate differences

Qt's own drag and drop runs inside the program that drags (`QDrag::exec`,
with a nested event loop and a pointer grab). Here the window's thread keeps
running and egui keeps its own drag, so the operating system's drag is
carried beside it. What that changes:

- **X11: the pointer is not grabbed.** `QXcbDrag` grabs the pointer and
  sets the drag cursors (copy, forbidden). Here winit keeps the implicit grab
  it took when the button went down, so the window's own drag carries on,
  and the pointer is followed with `QueryPointer` every 10 ms. The cursor
  is the window's drag cursor throughout, also over another program. <!-- difference: dnd/x11-pointer-not-grabbed (no test: a cursor shape) -->
- **X11: Escape is read from the keyboard's state** (`QueryKeymap`), not
  from a keyboard grab; it still cancels the drag where it is. <!-- difference: dnd/x11-escape-read-keyboard-state -->
- **Windows: the drag runs on its own thread.** `DoDragDrop` on the
  window's thread would stop the frames, and the on-air timers they drive,
  while the button is held; Qt's nested loop kept its timers running. The
  drag thread joins the window thread's input (`AttachThreadInput`), and the
  button's state is read from the device. <!-- difference: dnd/windows-drag-runs-own-thread (no test: needs a mouse held over a real desktop) -->
- **macOS: the drag session starts once the pointer has left the window**,
  from the last drag event the window saw, not at the drag distance as
  `QDrag::exec` does: inside the window the drag is egui's. AppKit then has
  the pointer until the button goes up, as Qt's session did. <!-- difference: dnd/macos-session-starts-outside (no test: where the session starts is not visible to the other program) -->
- **No drag icon outside the window.** The C++ client's rundown and
  Library drags set no pixmap (`RundownTreeBaseWidget::mouseMoveEvent`,
  the Library trees' `mouseMoveEvent`: `QDrag`, `setMimeData`, `exec`), so
  outside its window Qt shows its small generic drag icon
  (`QPlatformDrag::defaultPixmap`). Here the window draws its drag inside
  itself only; outside, X11 and Windows show the drag cursor and macOS the
  arrow alone. <!-- difference: dnd/no-drag-picture-outside (no test: a picture the OS draws) -->

How another program's drag is answered is in `crates/caspar-ui/DIFFERENCES.md`
(`ui/other-program-drag-answered-by-formats`).

## Left for later

- **Wayland** (`wl_data_device`): `OsDnd::attach` returns `None` and
  drags stay inside the window (EL-14b in `docs/egui-limits.md`). <!-- difference: dnd/wayland -->
- **Very large drags on X11** are sent in one property, without `INCR`;
  rows up to the server's request size (16 MB with BIG-REQUESTS) go
  across. Reading takes `INCR` from Qt. <!-- difference: dnd/very-large-drags-x11 -->

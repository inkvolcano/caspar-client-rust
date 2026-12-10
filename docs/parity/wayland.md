# Native Wayland: C++ vs Rust (item 356)

How the client behaves as a native Wayland client (not under XWayland), next to the C++ client on
Qt 6.4 with `QT_QPA_PLATFORM=wayland`. `tools/wayland/run.sh` runs both on a headless sway with
XWayland turned off, drives them with a virtual keyboard (`wtype`) and reads their fields back over
AT-SPI, so the same steps run against both. The *Native Wayland* step of
`.github/workflows/linux-desktop.yml` runs the Rust half on every change to the window.

```
tools/wayland/run.sh [path/to/C++/Shell/casparcg-client] [out-dir]
```

## Result (2026-12-10, sway 1.9, Qt 6.4.2, debug build, software rendering)

| Check | Rust | Qt (C++ client) |
|---|---|---|
| Native Wayland window (xdg_shell, not XWayland) | ok | ok |
| `app_id` matches `casparcg-client.desktop` | ok, `casparcg-client` (**fixed**: was `CasparCG Client`) | ok, `casparcg-client` |
| Typing in a text field | ok | ok |
| Key repeat (held 1.5 s, delay 300 ms, 25/s) | ok, 23 characters | ok, 32 characters |
| Paste from another program (`wl-copy`, Ctrl+V) | ok (**fixed**: needs eframe's `clipboard` feature) | ok |
| Copy to another program (Ctrl+A, Ctrl+C, `wl-paste`) | ok (**fixed**, same) | ok |
| Fractional scaling 150 % | drawn at 1.5: buffer 1599x999 shown at 1066x666 | drawn at 2 (2132x1332) and scaled down by the compositor |
| Input method, fcitx5 Pinyin `nihao` + Space | `你好` (Wayland text-input v3) | `nihao ` without `QT_IM_MODULE`; `你好` with `QT_IM_MODULE=fcitx` |
| Drag and drop: rows, Library entries, pictures from a file manager | ok (**fixed**, item 419: table below) | rows from another program do not land (C++ KI 100) |
| Window position restored | neither client stores it | |

### What was fixed

- **Task bar icon and name.** eframe gave Wayland the application name, `CasparCG Client`, as the
  `app_id`. Desktops match the `app_id` with a `.desktop` file, so the window showed a generic icon
  and no name from the menu entry. Both windows (main and Live) now send `casparcg-client`, the name
  of the installed desktop file and what Qt sends (`caspar_common::DESKTOP_APP_ID`).
- **Clipboard.** Without eframe's `clipboard` feature (arboard, and smithay-clipboard on Wayland)
  text fields only had the window's own clipboard: Ctrl+V pasted nothing copied in another program,
  and Ctrl+C did not reach one. The same line is in PR #284 (item 281), which also bridges rundown
  rows; whichever merges first turns it on.

- **Drag and drop** (item 419). winit 0.30 binds no `wl_data_device`, so the window took no drops
  (not even files) and could not drag anything to another program. `caspar-dnd` now opens its own
  event queue on winit's `wl_display`, binds the seat and the data device manager itself, and speaks
  `wl_data_device` for winit's surface: see *Drag and drop* below.

### What differs and stays

Each is in `crates/caspar-ui/DIFFERENCES.md` under *Wayland*.

- **The input method is the compositor's.** winit uses `zwp_text_input_v3`, which GNOME, KDE, sway
  and Hyprland offer, and nothing else: `QT_IM_MODULE` / `GTK_IM_MODULE` (ibus or fcitx over D-Bus)
  are not read. Qt 6.4 does not speak text-input v3, so on sway it has an input method only through
  `QT_IM_MODULE`. The preedit is shown underlined in the field while composing.
- **Key repeat waits for the frame.** winit times the next repeated key from when the last one was
  handled. With a debug build on a software renderer a frame is slow enough to lose about a quarter
  of the repeats; a release build on a GPU keeps the desktop's rate.
- **Window position.** Wayland lets no client place its window. Neither client stores the window's
  position, and the C++ `constrainToScreen` move is ignored there; the port does not move the window
  at all on Wayland and caps its size at the monitor egui reports (`ui/wayland`).

## How the harness works

- sway runs headless (`WLR_BACKENDS=headless`, pixman renderer) with `xwayland disable`, 1600x1000,
  repeat delay 300 ms at 25/s. `grim` takes the screenshots.
- One `wtype -s 3600000` runs for the whole session, so the seat always has a keyboard: without one,
  no client has keyboard focus and none is told about the clipboard. Every other `wtype` waits
  300 ms first, because the first key after a new virtual keyboard's keymap is lost by both clients.
- Fields are found over AT-SPI: by name in Rust (`Find in all rundowns`, `Filter the Library`), by
  tooltip in Qt (the C++ client sets no accessible names; the tooltip is the description).
- Fractional scaling is read from the client's own `WAYLAND_DEBUG` wire trace:
  `wp_fractional_scale_v1.preferred_scale`, `wp_viewport.set_destination` and the size of the
  `wl_shm` buffers (software GL draws into shared memory).
- The input-method check starts fcitx5 with Pinyin active (its own `HOME`), types `nihao` and
  Space into the Library filter, and expects `你好`.
- Rust failures fail the run; the Qt columns are recorded, not judged.

## Drag and drop (item 419)

`tools/wayland/dnd.py` (run by `run.sh`) puts two clients side by side, drives a virtual mouse
(`tools/wayland/pointer.py`, a `zwlr_virtual_pointer_v1`: wtype has no mouse and wlrctl cannot hold
a button) and a GTK window that drags `text/uri-list` as a file manager does
(`tools/wayland/filesource.py`). After each drag it saves the rundown it dropped on (Ctrl+S) and reads
the file back, so the same check reads both clients. CI runs the Rust pair; with the C++ binary it
adds C++ -> Rust, Rust -> C++ and C++ -> C++.

Result (2026-12-10, sway 1.9, Qt 6.4.2, debug build; fixture rows Opener, Middle, Closer):

| Drag | Rust target | Qt (C++) target |
|---|---|---|
| Rows from another window (Rust or C++ source) | lands as a copy, source keeps its rows | **nothing lands** (C++ KI 100: it pastes the clipboard, which a window without the keyboard cannot read on Wayland) |
| Rows out of the window and back | moved (the window's own drop) | moved |
| A window the drag only passed over | takes nothing | takes nothing |
| Library entry (Tools > Video) from another window | adds a row | adds a row |
| Picture from a file manager onto a row | reference image set | reference image set |

How the port does it (`crates/caspar-dnd/src/platform/wayland.rs`):

- **Drop target.** The compositor sends a drag's `enter`/`motion`/`leave`/`drop` to every data device of
  the client; those over winit's surface become the same events X11 and Windows give, and the window's
  egui drag code takes them from there. The offer is accepted as copy (Qt's
  `supportedDropActions`); the client formats and `text/uri-list` are read through pipes at the drop
  (files as soon as the drag enters, for the hover).
- **Drag source.** `start_drag` needs the serial of the button press that holds the pointer. The
  compositor sends button events to every `wl_pointer` of the client, so the backend's own pointer hears
  the serial winit does. When a row or Library drag leaves the window with the button held, a data source
  with the drag's MIME types goes to the compositor; it writes each type when a target asks. A seat that
  loses its mouse and gets a new one gets a new `wl_pointer` too.
- **Same as Qt:** the MIME types (`application/rundown-item`, `application/rundown-clone`,
  `application/library-item`, `application/library-dataitem`), copy as the only action, and no
  visible drag picture (Qt gives an empty icon surface, the port none).
- **Differs:** Qt hands every drag to the compositor at once; the port keeps a drag inside the window
  egui's and hands it over when it leaves (`dnd/wayland-drag-handed-over-at-window-edge`).
- **Not checked here:** GNOME (mutter) and KDE (kwin). Both send drags to every data device of a client
  as wlroots does, but only sway ran.

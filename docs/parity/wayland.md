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
| Files dropped from a file manager | not possible (below) | opens the rundown |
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

### What differs and stays

Each is in `crates/caspar-ui/DIFFERENCES.md` under *Wayland*.

- **No file drops.** winit 0.30 has no Wayland drag and drop (it has X11, Windows and macOS drops
  only), so a rundown file dragged onto the rundown does nothing. File > Open and Open Recent do the
  same, and a client started with `WAYLAND_DISPLAY=` (empty) runs under XWayland, where drops work.
  Drags inside the window (Library to rundown, rows) are not affected.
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

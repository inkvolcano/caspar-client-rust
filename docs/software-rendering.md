# Drawing the window without OpenGL

Work item 247. The C++ client paints with Qt Widgets, in software, so it opens
wherever Windows, macOS or X11 can show a window: over Remote Desktop, in a VM
without a 3D driver, on the Windows Basic Display Adapter, on old GPUs. egui
needs a GPU API. eframe's glow backend needs OpenGL 2 or newer, which those
machines often lack (Windows there offers only its own OpenGL 1.1).

## What the client does

`caspar-renderer` opens every eframe window the client ships (the main
window through `caspar_ui::run`, and CasparCG Template Push):

1. **OpenGL (glow) first.** Where it works, the window is drawn exactly as
   before; the visual parity pictures are made this way.
2. **wgpu when OpenGL fails before the application was created** with an
   OpenGL error (no OpenGL 2 context, no matching pixel format, no GL driver
   at all: `caspar_renderer::is_opengl_error`). Other errors (no display,
   the event loop) are returned as they are, since wgpu would fail the same
   way. A panic while OpenGL is set up is not caught: it leaves winit's
   event loop half-run (X11), so a retry would never show a window. eframe keeps winit's event loop, so the window opens a
   second time in the same process. wgpu looks at Direct3D 12 / Vulkan /
   Metal / OpenGL ES and `caspar_renderer::adapter_rank` picks: discrete GPU,
   integrated GPU, virtual GPU (a VM's), unknown, then **software** (WARP on
   Windows, lavapipe or llvmpipe on Linux) only when nothing else can present
   to the window. Within one kind the native API (Direct3D 12, Metal) comes
   first and OpenGL last.

A failure after the application was created (a lost device mid-show) is not
retried: the window state would be lost. It is reported as how the window
ended, not as a failure to open.

Every other eframe window in the workspace (panel examples, the
tests/visual programs) sets `renderer: eframe::Renderer::Glow`: with both
the glow and wgpu features on, eframe's own default is wgpu, which would
change the visual parity pictures.

## What the log says

| Situation | Lines in `~/.CasparCG/Client/Logs` |
|---|---|
| OpenGL works | `[I] Drawing the window with OpenGL (glow)` |
| OpenGL fails, a GPU through wgpu | `[W] OpenGL cannot draw the window (<why>): falling back to wgpu`, `[I] Drawing with wgpu on <adapter> (<API>, <kind>, <driver>)`, `[I] Drawing the window with wgpu` |
| Only software | as above, with `[W] No graphics card can draw the window: drawing in software on <adapter> ..., which uses more CPU` |
| Nothing works | `[C] the window could not be opened: OpenGL: <why>; wgpu: <why>` and exit code 1. The same text is shown on screen: a message box on Windows when there is no console (stderr otherwise). Template Push, which keeps no log, shows it in a message dialog |

eframe writes its own `Exiting because of error: ...` for the OpenGL attempt;
`caspar-log` writes that one line as a warning, not an error, since the
client goes on (`Logger::level_of`).

## Forcing a renderer

`CASPARCG_RENDERER=opengl` (glow only, as builds before item 247),
`CASPARCG_RENDERER=wgpu` (skip OpenGL) or `auto` (the default). wgpu's own
`WGPU_BACKEND=dx12|vulkan|metal|gl` still narrows the APIs wgpu looks at, and
`WGPU_POWER_PREF=low` puts an integrated GPU before a discrete one. An unknown value is logged and treated as `auto`.

## How it is tested

- `cargo test -p caspar-renderer`: the adapter ranking (RDP with WARP only,
  GPU before software, Direct3D/Metal before Vulkan before GL) and the
  variable.
- `.github/workflows/software-rendering.yml` runs the real client through
  `tests/smoke/smoke.py --expect-log ...`:
  - **linux**, a runner without a GPU: with Mesa llvmpipe OpenGL (glow, no
    fallback); with **no OpenGL at all** (Xvfb `-extension GLX`,
    `__EGL_VENDOR_LIBRARY_DIRS=/nonexistent`), which must fall back to wgpu
    on Vulkan lavapipe; and with `CASPARCG_RENDERER=wgpu`.
  - **windows**, `windows-2025`: a VM without a GPU whose only OpenGL is
    Windows' 1.1, as under Remote Desktop. Unlike `release-windows.yml`'s
    smoke job, no Mesa is put beside the exe; the client must fall back to
    wgpu on Direct3D 12.
  It runs on pull requests that touch the renderer, the smoke script or the
  lock file, weekly, and by dispatch.

Locally (Linux), the no-OpenGL case:

```sh
cargo build -p caspar-client
__EGL_VENDOR_LIBRARY_DIRS=/nonexistent \
  xvfb-run -a -s "-screen 0 1920x1080x24 -extension GLX" \
  python3 tests/smoke/smoke.py target/debug/caspar-client \
  --expect-log "falling back to wgpu"
```

(needs `mesa-vulkan-drivers` for lavapipe).

## Not covered by CI

- A real Remote Desktop session and the Windows Basic Display Adapter on
  hardware: `docs/testing/windows.md` has the manual check.
- macOS always has Metal; glow works there through Apple's OpenGL 4.1, so the
  fallback is not expected to run.
- wgpu's Direct3D 12 build needs `windows` 0.62 under `gpu-allocator` in
  `Cargo.lock`; see [dependencies.md](dependencies.md).

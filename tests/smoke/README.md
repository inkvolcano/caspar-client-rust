# Packaged-build smoke test

`smoke.py` runs a real release package the way a venue gets it, headless,
against a fake CasparCG Server, and checks what an operator would notice
first. The release workflows run it after packaging, on the newest runner of
each OS (work item 118):

| Job | Runner | What is tested |
| --- | --- | --- |
| `release-unix / smoke-linux (deb)` | ubuntu-latest | the .deb installed with apt, under Xvfb |
| `release-unix / smoke-linux (appimage)` | ubuntu-latest | the AppImage (extract-and-run, no FUSE), under Xvfb, with the libraries `packaging/linux/appimage-runtime.txt` lists installed as on a venue machine |
| `release-unix / smoke-macos (arm64)` | macos-latest | the app copied out of the dmg |
| `release-unix / smoke-macos (x86_64)` | macos-latest | the same, under Rosetta |
| `release-windows / smoke-windows` | windows-latest | the zip unpacked into a folder with a space; Mesa llvmpipe beside the exe for OpenGL (the runner has no GPU; never shipped) |

A failed smoke job fails the packaging workflow, so `release` publishes
nothing. Each job uploads its work folder (home folder with the database and
logs, the client's output) as a `smoke-*` artifact.

## What it checks

1. **First start**, in an empty home folder, with `--rundown "smoke rundowns/smoke rundown.xml"`:
   - exits with 0 when closed the normal way;
   - no `[C]` or `[F]` lines and no panic in the log (warnings are shown as
     annotations, not failed; `KNOWN_ERRORS` lists the errors the C++ client
     logs too);
   - the rundown is open with all its items;
   - the database (with its version and default settings) and the daily log
     are in `~/.CasparCG/Client`, as the C++ client keeps them on every OS,
     and nothing is written elsewhere in the home folder (OS and graphics
     caches aside, `ALLOWED_OUTSIDE`);
   - no startup marker is left, so the next start is clean;
   - on Windows the new database lists Localhost 127.0.0.1:5250, as the C++
     client's does; elsewhere it lists no server, and the script adds it as
     an operator would in Settings.
2. **Second start** on that database: connects to the fake server (VERSION,
   INFO, CLS, TLS...), stores the version it reported, opens the rundown
   again, closes cleanly and does not say the last session did not close
   normally.

## How the client is closed

The script sets `CASPAR_SMOKE_QUIT_FILE` and creates that file when it wants
the client gone. The window (caspar-ui `src/smoke.rs`) then logs one line,
`Smoke test: closing; rundown "<path>" with <n> items; server "<name>"
connected <version>`, and closes through the normal close path, so an
unsaved-changes prompt that should not be there makes the test time out.
Without the variable the client behaves exactly as before.

The rundown is in the exact bytes the client writes (`serialise_rundown`), so
opening and closing it leaves nothing unsaved.

## Running it locally

```sh
cargo build -p caspar-client
xvfb-run -a -s "-screen 0 1920x1080x24" python3 tests/smoke/smoke.py target/debug/caspar-client
```

It needs port 5250 free (the fake server listens there, as a new database's
Localhost entry points there) and Python 3 with nothing else installed.

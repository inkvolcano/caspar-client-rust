# Visual parity on Windows: side by side

Work item 373. The Linux harnesses (`tests/visual/*`, items 181-188) draw both
clients under Xvfb with Qt's and egui's own text and no window manager. On
Windows the operating system draws part of what an operator sees: the title
bar and window border (DWM), ClearType text in the C++ client, native menus'
drop shadows, the dialog frames, and the 250 % display scaling venues run at
(nick's screen is 3840x2400 at 250 %). This harness puts the C++ release and
the Rust build side by side on a real Windows desktop.

## What runs

`.github/workflows/windows-side-by-side.yml`, on dispatch (optionally naming a
`casparcg-builds` release tag) and on pull requests that change the harness:

1. **C++ client**: the newest release in `inkvolcano/casparcg-builds` whose
   build number is below 322 (322 and up are Rust builds), its
   `*-windows.zip` unpacked as a venue would.
2. **Rust client**: the `release-windows` package of this commit
   (`release-windows.yml`, the same zip a release ships), with Mesa's software
   OpenGL beside the exe because the runner has no GPU (as the smoke test).
3. Each client runs on `windows-2025` (the Windows 11 24H2 code base) at
   100 % and at the highest scale up to 250 % the display allows, one job per
   client and scale. `set-display.ps1` sets the display to 3840x2400 (or the
   largest mode offered below it) and the scale through
   `DisplayConfigSetDeviceInfo`, the call Settings > Display makes, so no
   sign-out is needed.
4. `driver.ps1` starts the client on a fresh fixture home (`USERPROFILE`) and
   database: `seed.py` points it at `oracle/smoke/fake_server.py` (one
   channel, two clips, one template) and sets the theme, and the smoke rundown
   (`crates/caspar-e2e/tests/fixtures/smoke.xml`) is opened. The window is put
   at the top-left with the original form's 1460x950 inside, times the scale,
   and the pointer rests on the empty part of the rundown.
5. For every line of `scenes.txt`, under Flat, Curve and Light: menu titles
   and menu entries are found **by name with UI Automation** and clicked at
   their centre, keys are sent with `keybd_event`, and the screen under the
   window's DWM frame is grabbed: title bar, border, open menus and dialogs
   included. Escape closes what a scene opened. The log gives, per scene,
   its size, the window's DPI and how much of the window the scene changed
   against the plain window (a menu that did not open changes nothing).
6. `compare.py` (job `compare`) writes, per scene, C++ | Rust | difference
   (magenta where a channel differs by more than 24) and a table of frame
   sizes and differing pixels, appended to the run's summary. Artifacts:
   `shots-<client>-<scale>` (full-size pictures, `scenes.json`, client logs)
   and `windows-side-by-side` (the sheets).

## The runners' display

Measured on `windows-2025` (Server 2025, build 26100): the display starts at
1024x768 and offers modes up to **1920x1080**, nothing larger, and at
1920x1080 Windows allows scales up to **175 %**. Asked for 250 % through
`DisplayConfigSetDeviceInfo`, it reports 250 % as current but draws at its
maximum (windows get 168 DPI), so `set-display.ps1` asks for at most the
allowed scale and says which one it got. The "250 %" jobs therefore show the
native high-DPI rendering at 175 % (title bar, border, ClearType text, menus,
dialogs), with the window at the original form's size times the scale, cut
to the screen; the C++ window's minimum height is taller than 1080 pixels at
175 %, so its bottom is off the screen and the pictures stop at the screen's
edge. For true 250 % at the full window, run the driver on a 3840x2400 screen
at 250 % (nick's PC); see "Running it".

The C++ client finds its data folder (`.CasparCG\Client`: logs, start
markers) from the profile Windows gives the process (Qt's `QDir::homePath`
asks the user token), not from `USERPROFILE`; the Rust client follows
`USERPROFILE`. The database is the same file for both (`--sqlitepath`), and
the driver clears the start markers in both places between starts.

## 250 %: display scaling or toolkit scale

The run first tries real display scaling, since that is what venues have and
what decides ClearType, title bar height and dialog metrics. Whether a hosted
runner's virtual display offers a resolution where Windows allows 250 % is up
to the image; `set-display.ps1` prints the modes it offers and the scale range
Windows allows, and the job summary says which mode each job ran in:

- **display**: Windows itself is at 250 %. Both clients are per-monitor DPI
  aware and follow it (Qt 6 by default, winit by default).
- **toolkit**: the display stays at 100 % and each client gets
  `QT_SCALE_FACTOR=2.5`. Qt multiplies it into its scale; the Rust client
  honours the same variable (`caspar_ui::app::qt_scale_factor`, egui's zoom
  factor and the window's first size), so a user who sets it for the C++
  client gets the same from the Rust one. The title bar and border then stay
  at 100 %, which is a limit of the runner, not a difference between the
  clients.

## Running it

From the Actions tab: *windows-side-by-side* > *Run workflow*, optionally
with a release tag such as `v2.3.1-321`. The C++ download uses the
repository secret `RELEASE_TOKEN` (or `ORACLE_SOURCE_TOKEN`) when the
releases need one, else the workflow's own token.

On a Windows machine, with Windows PowerShell 5.1 and Python 3:

```powershell
tests\visual\windows\driver.ps1 -Exe "C:\CasparCG\casparcg-client.exe" -Kind cpp -Out shots\cpp
tests\visual\windows\driver.ps1 -Exe "C:\caspar-rust\casparcg-client.exe" -Kind rust -Out shots\rust
python tests\visual\windows\compare.py shots\cpp shots\rust shots\compare "Windows, 100 %"
```

`-Scale 250` with the display already at 250 % takes the pictures at that
scale; `-ScaleMode toolkit` uses `QT_SCALE_FACTOR` instead. `-Only <scene>`
runs some scenes, `-Themes Flat` one theme. The driver moves the mouse and
sends keys, so leave the machine alone while it runs.

## Scenes

`scenes.txt`: the window, each of the eight menus open, Settings (Ctrl+,) and
About (Help > About CasparCG Client...). A scene line is a name and any of
`menu=`, `item=`, `keys=`; add lines for more dialogs or panel states. When a
name is not found by UI Automation the scene is still photographed and its
note in `scenes.json` and the log says so.

## Results

The first runs' findings are listed below as they come in; fixes belong to
the sweep items 374-383, which run their area on this harness after Linux.

# Windows matrix: Windows 10, Windows 11, ARM64 and WebView2

Work item 148. The workflow is `.github/workflows/windows-matrix.yml`. It runs
weekly (Mondays 04:30 UTC), by hand (Actions > windows-matrix > Run workflow),
and on pull requests that touch it or the template web view.

## What runs

The x64 release package is built once (`release-windows.yml`, the same job a
release uses), then the packaged-build smoke test (`tests/smoke`, item 118) runs
it on every row:

| Row | Runner | Stands in for |
| --- | --- | --- |
| Windows 10 | `windows-2022` (Server 2022, build 20348) | Windows 10 21H2/22H2 |
| Windows 11 | `windows-2025` (Server 2025, build 26100) | Windows 11 24H2 |
| Windows 11 ARM64 | `windows-11-arm` (Windows 11 ARM64) | itself; the x64 package runs under Prism emulation |

each with the WebView2 Runtime **present** and **absent**, six runs in all.

GitHub has no Windows 10 or Windows 11 x64 desktop images, so the x64 rows
are the Server releases built from the same code base. What Server lacks
(Store apps, some codecs, the consumer shell) the client does not use. A real
Windows 10 22H2 machine is still on the manual checklist
(`docs/testing/windows.md`); a self-hosted runner could be added as a fourth
row if one becomes available.

The runners have no GPU, so Mesa's software OpenGL (llvmpipe, x64 DLLs) is put
beside the exe in the test copy only, as in the release smoke job. On ARM64
the x64 exe loads the x64 DLLs under emulation, but llvmpipe's generated code
crashed there with an illegal instruction (2026-12-22), so the ARM64 rows use
Mesa's softpipe, which generates no code. Real ARM64 laptops have Qualcomm
OpenGL drivers or Microsoft's OpenGL compatibility pack.

## WebView2 present and absent

The Preview panel renders HTML templates and OGraf graphics in the system web
view: WebView2 on Windows (`caspar-preview`, feature `webview`). The C++ client
used Qt WebEngine instead, and a build without it showed a placeholder for
templates while everything else worked. The Rust client keeps that rule
at run time:

- **Present**: the log says `Web view for template previews: <version>`, and
  the web view's profile is in `~/.CasparCG/Client/WebView2`.
- **Absent** (the runtime is hidden by pointing `WEBVIEW2_BROWSER_EXECUTABLE_FOLDER`
  at an empty folder, which the WebView2 loader obeys as if nothing were
  installed): the client starts, connects, opens the rundown and closes as
  normal. The log says `No web view for template previews: ...`, and a
  template or OGraf selection shows "Template preview needs the web view, and
  this computer has no Microsoft Edge WebView2 Runtime (install it from
  Microsoft, then restart the client)." Nothing else changes.

Where the image has no runtime for a "present" row, the job installs it with
Microsoft's Evergreen bootstrapper, as a venue would.

### Fixed by this work

- Without the runtime, the panel said the client "was built without" the web
  view, which was wrong for a release build. It now says what is missing.
- WebView2 keeps a profile folder, by default beside the exe
  (`casparcg-client.exe.WebView2`). Under `Program Files` that folder cannot be
  written, so the web view failed to start for anyone who unpacked the zip
  there. The profile now goes to `~/.CasparCG/Client/WebView2`, with the
  client's database and logs. The matrix fails if a profile appears beside
  the exe.

## Decision: no native Windows ARM64 build (for now)

Windows 11 on ARM gets the **x64 package**, which runs there under Windows'
own x64 emulation (Prism). The matrix's ARM64 rows test exactly that. A native
`aarch64-pc-windows-msvc` build is **not shipped**, because:

1. **NDI has no Windows ARM64 runtime.** The NDI 6 SDK and Runtime ship
   x86/x64 DLLs only for Windows. A native ARM64 client could not load
   `Processing.NDI.Lib.x64.dll`, so the NDI panel and NDI inputs would be
   missing. The x64 client under emulation loads it.
2. **FFmpeg** (`packaging/ffmpeg`) is cross-built for x64 with mingw-w64;
   an ARM64 build would need an llvm-mingw toolchain and its own CI and
   GPL-source handling.
3. **Updater and asset names**: `ClientRelease::assetFor` picks
   `-windows.zip` on Windows. The C++ client, and every Rust build before a
   change, would offer the x64 zip to an ARM64 machine anyway, so a second
   Windows asset needs updater work first.
4. The client is not CPU bound: rundowns, AMCP and the UI are light, and
   video decoding runs in the separate ffmpeg process, which is emulated
   either way.

The C++ client (Qt, x64 only) had the same position.

To keep the door open, the matrix's informational `arm64-native` job builds
the client natively on `windows-11-arm` with the release features and checks
the exe is ARM64. It does not fail the run. Revisit when NDI publishes a
Windows ARM64 runtime: then the work is the ffmpeg cross-build, a
`-windows-arm64.zip` asset and `assetFor` choosing it by architecture.

## DPI

The hosted runners cannot change the system scaling (it needs a new sign-in),
so the matrix does not cover it. Scaling at 150% and 200%, and moving the
window between monitors of different scaling, are on the manual checklist
(`docs/testing/windows.md`, "Windows only"); how the window follows a screen's
scale is in `crates/caspar-screens/DIFFERENCES.md`.

## Running one row by hand

```powershell
# from an unpacked release zip, with Python 3
$env:WEBVIEW2_BROWSER_EXECUTABLE_FOLDER = "C:\empty"   # only for the "absent" case
py -3 tests\smoke\smoke.py "C:\Program Files\CasparCG\casparcg-client-v2.3.1-322\casparcg-client.exe" --work C:\smoke
Select-String "web view for template previews" C:\smoke\home\.CasparCG\Client\Logs\Client_*.log
```

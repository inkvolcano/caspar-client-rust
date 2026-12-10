# Releasing

How a release build is numbered and what it is built with. The workflows are
`.github/workflows/release.yml` (tag check and publish), `release-windows.yml`
and `release-unix.yml` (the packages).

## Version and build number

The version lives in one place: `pub mod version` in
`crates/caspar-ui/src/shell.rs`, the port of the C++ client's `Version.h`.

| Constant | What it is |
|---|---|
| `MAJOR`, `MINOR`, `REVISION` | 2.3.1, as the C++ client. The workspace version in the root `Cargo.toml` is the same three numbers; a test keeps them equal. |
| `DEV_BUILD_ID` | The build number. It continues the C++ client's count. |
| `DATABASE_VERSION` | 262, the database schema both clients use. A test keeps it equal to caspar-db's newest change script. |
| `LAST_CPP_BUILD` | 321, the C++ client's build when the port took over the count. |
| `BUILD_VERSION`, `BUILD_TIMESTAMP` | The commit (`git rev-parse --short=10`) and its date, from `crates/caspar-ui/build.rs`, worked out as the C++ `src/CMakeLists.txt` does: `GIT_TIMESTAMP`/`GIT_VERSION` from the environment when `GIT_TIMESTAMP` is set, else git, else "" and "N/A". |

Every place shows the same text as the C++ client:

| Where | Text |
|---|---|
| Window title | `CasparCG Client v2.3.1 build 322` (`- SAFE START` after it in a safe start) |
| About box | `CasparCG Client 2.3.1`, `Built on <commit date>`, `From revision <commit>` |
| `--version` | `CasparCG Client 2.3.1.<commit>` (Qt's `applicationVersion`) |
| Bug report about.txt | `CasparCG Client 2.3.1 build 322 (<commit>)` |
| Updater, relay check-in, startup markers | `2.3.1 build 322` / build `322` |
| Windows file properties | `FileVersion` `2.3.1 <commit>` (`crates/caspar-client/build.rs`) |

### Why the number continues the C++ count

The updater compares MAJOR.MINOR.REVISION and then the build number, across
every release in its source. C++ and Rust builds are one sequence, so:

- A venue on C++ build 321 is offered a Rust build only if it is numbered
  322 or more. A Rust build numbered 321 reads as "the build running now".
- A venue on a Rust build sees the C++ builds below it as rollbacks, and
  Put Back Previous Build returns to them.
- Each release takes the next free number, whichever client it is. If the
  C++ client publishes again after a Rust release, its `DEV_BUILD_ID` must
  go above the Rust one, or Rust venues are not offered it.

`release.yml` guards this: before anything is built for a tag, it reads the
releases of `inkvolcano/casparcg-builds`, the release repository and this
repository, and refuses a tag at or below any build already there. Both
update sources are asked and builds are told apart by tag, so a second build
with the same number would hide one of them. A dispatch only warns. If a
repository cannot be read (for example a private one without
`RELEASE_TOKEN`), it warns and skips that repository.

### Cutting a release

1. Raise `DEV_BUILD_ID` in `shell.rs` to the next free number (and the
   tests that spell the title, which fail until you do).
2. Merge, then tag `v2.3.1-<build>` on that commit. `release.yml` refuses a
   tag that does not match `shell.rs`.

Where releases are published (`RELEASE_REPO`) is described in `release.yml`.

## Feature set

Release builds compile `caspar-client` with `--features release`, which turns
on everything the C++ client's releases do:

| Feature | What it turns on | C++ counterpart |
|---|---|---|
| `caspar-ui/playback` | NDI viewers play their source's sound | `QAudioSink` (Qt Multimedia) |
| `caspar-ui/webview` | HTML template and OGraf preview | Qt WebEngine |
| `caspar-ui/audio-out` | Sound of the Live stream and previewed clips | Qt Multimedia |

NDI needs no feature: every build loads the NDI runtime when it starts, as the
C++ client does. Plain builds and CI leave `release` off so they need no audio
or WebKit libraries.

Building with `release` on Linux needs `libasound2-dev` and
`libwebkit2gtk-4.1-dev`. The deb's Depends picks up their runtime packages
(`dpkg-shlibdeps`). The AppImage does not bundle them: it needs WebKitGTK 4.1
and ALSA on the machine, which desktop distributions have. Windows uses the
WebView2 runtime that Windows 10 and 11 carry; macOS uses WKWebView.

Try a release build locally with
`cargo build --release -p caspar-client --features release`.

## Debug symbols

Every release keeps its debug symbols as assets (`-symbols.zip` for Windows,
`-<platform>-symbols.tar.xz` for macOS and Linux), so a crash report from a
venue can be read back to function and line with `cargo xtask symbolicate`.
The packages themselves carry none. See [crash-reports.md](crash-reports.md).

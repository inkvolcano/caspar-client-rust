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

Every place shows the same text as the C++ client, except the window title, which has " - RUST" after the build number on purpose (`ui/title-says-rust`):

| Where | Text |
|---|---|
| Window title | `CasparCG Client v2.3.1 build 323 - RUST` (`- SAFE START` after it in a safe start) |
| About box | `CasparCG Client 2.3.1`, `Built on <commit date>`, `From revision <commit>` |
| `--version` | `CasparCG Client 2.3.1.<commit>` (Qt's `applicationVersion`) |
| Bug report about.txt | `CasparCG Client 2.3.1 build 323 (<commit>)` |
| Updater, relay check-in, startup markers | `2.3.1 build 323` / build `323` |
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

`release.yml` guards this with `packaging/check-build-number.sh`, before
anything is built for a tag and again just before publishing (a C++ build may
go out in between). It refuses a build at or below `LAST_CPP_BUILD`, and a
tag whose build number or version is at or below any release already in
`inkvolcano/casparcg-builds` (or this repository, which has had none since
releases moved). Both clients read casparcg-builds and builds are told apart
by tag, so a second build with the same number would hide one of them. If
casparcg-builds cannot be read, a tag fails; a dispatch only warns.
`packaging/test-check-build-number.sh` tests the script (CI job `checks`,
step "Release scripts").

### Where releases go

Every release is published to **`inkvolcano/casparcg-builds`**, the
repository the C++ client's updater reads, so C++ venues are offered the
first Rust build like any other build, and Rust builds update from the same
place. It is fixed in `release.yml` (`RELEASE_REPO`) and is the only update
source compiled into release builds (`CASPAR_UPDATE_SOURCE` in
`release-windows.yml` and `release-unix.yml`, `KNOWN_SOURCES` in
`caspar_common::client_release`); caspar-client-rust itself is not a source
(docs/security.md).

The workflow's own token cannot write to another repository, so publishing
needs one repository secret, set once by nick:

- **`RELEASE_TOKEN`**: a fine-grained personal access token, resource owner
  `inkvolcano`, repository access *Only select repositories* =
  `inkvolcano/casparcg-builds`, permission *Contents: Read and write*.
  Settings > Secrets and variables > Actions > New repository secret in
  caspar-client-rust. Without it a tag stops at `publish` with an error;
  dispatches (dry runs) do not need it.

`publish` creates the release and a tag of the same name on casparcg-builds'
default branch (as `publish-build.ps1` did for C++ builds), refuses to
overwrite an existing release of that name, and reads the assets back.

### When to raise the number

Raise `DEV_BUILD_ID` by one for every new build someone will run, not only for
published releases, so the title bar tells two builds apart. Never hand out
changed code under a number already used. 322 was used for local builds and
never published.

### Cutting a release

1. Raise `DEV_BUILD_ID` in `shell.rs` above the latest build in
   casparcg-builds, if it is not already. It is the only line to change; the
   title tests read it.
2. Merge, then tag `v2.3.1-<build>` on that commit. `release.yml` refuses a
   tag that does not match `shell.rs`.

### Release notes

A release's notes are written by the `notes` job of `release.yml` with
`packaging/release-body.sh`: first `## What's new`, which is what
`docs/user/CHANGES.md` gained since the newest build below this one in
casparcg-builds (`release-notes --since-build N`, crates/caspar-docs, the port
of `tools/release-notes.py`), then `## Installing` from
`packaging/release-notes.md`. Check for Updates shows the *What's new* part of
every build between the running one and the one chosen, so a user-visible
change has to be in CHANGES.md (and CHANGES.html) before the tag.

Since a C++ build (at or below `LAST_CPP_BUILD`) the notes are the whole
*The Rust Client* section: the C++ changelog is this repository's first
CHANGES.md without that section. A dry run keeps the notes as the
`release-body` artifact; read it before tagging. Try it locally with
`RELEASE_REPO=inkvolcano/casparcg-builds packaging/release-body.sh 2.3.1-322`
(`packaging/test-release-body.sh` tests the script).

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
and ALSA on the machine, which desktop distributions have
(`packaging/linux/appimage-runtime.txt` lists them; the AppImage smoke job
installs that list first). Windows uses the
WebView2 runtime that Windows 10 and 11 carry; macOS uses WKWebView.

Try a release build locally with
`cargo build --release -p caspar-client --features release`.

## Debug symbols

Every release keeps its debug symbols as assets (`-symbols.zip` for Windows,
`-<platform>-symbols.tar.xz` for macOS and Linux), so a crash report from a
venue can be read back to function and line with `cargo xtask symbolicate`.
The packages themselves carry none. See [crash-reports.md](crash-reports.md).

## Reproducible builds

A release build of a commit is the same, byte for byte, wherever and whenever
it is built: paths remapped, every package time the commit's, the AppImage
runtime pinned. The Linux build runs through `packaging/linux/build-release.sh`,
which `.github/workflows/reproducible.yml` runs twice and compares. What is
done, how to check a release, and what still differs on Windows and macOS
(signatures, the dmg container) is in
[reproducible-builds.md](reproducible-builds.md).

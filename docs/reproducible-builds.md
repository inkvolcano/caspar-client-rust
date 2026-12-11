# Reproducible release builds

The same commit, built in another folder, by another user, at another time,
gives the same bytes in the client binary and in every Linux package. Anyone
can rebuild a release from its tag and check it against the published
SHA256SUMS.txt, and a release can't carry anything its commit doesn't.

Checked on Linux by `.github/workflows/reproducible.yml` (pull requests that
touch packaging, the lock file or a build script; Mondays; by dispatch).
Windows and macOS get the same fixes but are not checked by a job: see
[Windows](#windows) and [macOS](#macos).

## Checking it yourself

```sh
packaging/linux/check-reproducible.sh [work-dir]   # default target/reproducible
```

Builds the Linux release twice from `HEAD` (two git worktrees at different
depths, each with its own target folder, a couple of seconds apart, umask 022
then 077, time zone UTC then Pacific/Auckland) and compares:

| File | |
|---|---|
| `casparcg-client-v<version>-linux-amd64.deb` | what the updater installs |
| `casparcg-client-v<version>-linux-x86_64.AppImage` | |
| `casparcg-client-v<version>-linux-x86_64-symbols.tar.xz` | line tables for `cargo xtask symbolicate` |
| `caspar-client.binary` | the binary the packages are made from: line tables split off by `symbols.sh`, symbol table not yet stripped |

On a difference it unpacks the packages and names the files inside that
differ, and runs diffoscope when it is installed (the CI job installs it and
keeps the report as the `reproducible-diff` artifact). Needs what
`packaging/linux/build-release.sh` needs: `libasound2-dev`,
`libwebkit2gtk-4.1-dev`, `desktop-file-utils`, `squashfs-tools` (only for
the report), cargo-about 0.9.3 and appimagetool (`APPIMAGETOOL`). Two builds
take about 25 minutes on 4 cores.

To check a published release, check out its tag and run
`packaging/linux/build-release.sh <tag> out`, then compare
`sha256sum out/*` with the release's SHA256SUMS.txt.

## What makes it reproducible

`packaging/reproducible-env.sh` prints the environment every release build
uses (`>> $GITHUB_ENV` in the workflows; `build-release.sh` evals it):

| Variable | Why |
|---|---|
| `CARGO_ENCODED_RUSTFLAGS` with `--remap-path-prefix` | Panic messages (`file!()`), `#[track_caller]` locations and line tables carry source paths. The checkout becomes `/build`, `CARGO_HOME` (crates.io sources) `/cargo`, a target folder outside the checkout `/target`. Encoded so a folder with a space can't split a flag. Any `RUSTFLAGS` already set (Windows' `+crt-static`) is kept in it, because cargo ignores `RUSTFLAGS` once the encoded form is set. |
| `CFLAGS`, `CXXFLAGS` with `-ffile-prefix-map` | The same for C that `-sys` crates compile (aws-lc-sys under rustls): `__FILE__` in assertions, DWARF. The cc crate splits these on spaces, so the checkout and `CARGO_HOME` must not contain one (CI's never do). |
| `-Clink-arg=/Brepro` (Windows) | link.exe writes the time of the link into the PE header and derives the PDB GUID from it otherwise. The PDB path in the exe is already only its file name: rustc passes `/PDBALTPATH:%_PDB%` itself since 1.78. |
| `-Clink-arg=-Wl,-oso_prefix,<checkout>/` (macOS) | ld64 records every object file's full path (N_OSO) for dsymutil, which rustc runs from the checkout (`split-debuginfo=packed`), as `symbols.sh` does when there is no `.dSYM`. Relative instead. |
| `SOURCE_DATE_EPOCH` | The commit's time (`git log -1 --format=%ct`). Every time a package records is this one, not the time of the build. |
| `TZ=UTC`, `LC_ALL=C` | Any tool that formats a date or sorts names. |
| `CARGO_PROFILE_RELEASE_LTO=fat`, `CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1` | Not for reproducibility: the release size settings ([binary-size.md](binary-size.md)). They live here so the release jobs and `check-reproducible.sh` build exactly the same configuration; with one codegen unit the build is, if anything, more deterministic. |

And in the packaging scripts:

| Where | What |
|---|---|
| `make-deb.sh` | Every staged file's time set to `SOURCE_DATE_EPOCH` before `dpkg-deb`, which also gets it. `Installed-Size` counted from file sizes (as dpkg-gencontrol does) instead of `du`, whose answer depends on the file system the package was staged on. |
| `make-appimage.sh` | The AppImage runtime (the ELF stub in front of the squashfs) is release 20251108 of AppImage/type2-runtime, checked by SHA-256. appimagetool otherwise downloads its `continuous` runtime on every run, which changes under us (it did between November 2025 and October 2026). Every file's time set to the commit's with mksquashfs `-all-time`: appimagetool rewrites the desktop file (adding `X-AppImage-Version`) after the script could touch it, which left that file and the root folder with the time of the build. appimagetool sets the image's own time and mksquashfs refuses `SOURCE_DATE_EPOCH` beside it ("can't be used at the same time"), so the tool runs without it. |
| `symbols.sh` | tar with names sorted, owner 0, every time the commit's, no PAX atime/ctime; `xz -T1` (multithreaded xz splits blocks by thread count). |
| `package.ps1` (Windows) | Zips written by `New-ReproducibleZip`: entries in ordinal order, every entry's time the commit's (rounded to the zip format's two seconds). Compress-Archive and 7-Zip, used before, take file times as they are and can't be told otherwise. |
| `package.sh` (macOS) | Every file in the dmg's folder gets the commit's time. |

What stays as it is, on purpose:

- **The version and the commit.** `--version`, the About box and the Windows
  file properties show `BUILD_VERSION` (the commit hash) and
  `BUILD_TIMESTAMP` (the commit's date, `git log %ai`, as the C++ client's
  CMake did). Both come from the commit, not the build, so they are the same
  in every build of it. There is no build date anywhere else in the binary.
- **The GNU build ID** (Linux) and the **Mach-O UUID** (macOS) are hashes of
  the linked output, so they are the same when the rest is.

## Windows

Built with `/Brepro`, the paths remapped and the zips written as above, so an
unsigned build should come out the same. Not checked by a job: the CI check is
Linux only (item 304). What can still differ, and why:

- **Signing.** An Authenticode signature carries the time stamp server's
  countersignature, made at signing time. A signed `casparcg-client.exe`
  differs from every other signing of the same build; compare the exe with
  its signature removed (`osslsigncode remove-signature`), or compare the
  unsigned dry-run artifact.
- **The NDI runtime DLL** is NDI's, copied as it comes from their installer.
  The zip is only the same when the same runtime version was installed.
- **The .pdb** holds the linker's absolute object paths for the incremental
  data it keeps; `/Brepro` does not touch those. The symbols zip may differ
  between folders. The exe does not depend on it.

## macOS

Built with the remaps and `-oso_prefix`, symbols archive and dmg folder
times fixed. What still differs, and why:

- **The dmg.** `hdiutil create` writes its own UUIDs and HFS+ creation times
  and has no option for them. What is inside it is the same: compare the
  mounted contents (`diff -r`), not the dmg.
- **Signing and notarization.** As on Windows: `codesign --timestamp` and the
  notarization ticket are made at signing time. The ad-hoc signature the
  arm64 linker adds to an unsigned build is a hash, and is the same.

# Release dry run

How to try a whole release without publishing one, and what the last dry run
found (work item 138). How the build number and release notes are chosen is in
`docs/releasing.md`; the packages themselves are in `packaging/README.md`.

## Running one

A dispatch of the `release` workflow is the dry run. It does everything a tag
does except create the GitHub release, and it pushes no tag:

```
gh workflow run release.yml --ref <branch> -f version=v2.3.1-<DEV_BUILD_ID>
# or: gh api -X POST repos/inkvolcano/caspar-client-rust/actions/workflows/release.yml/dispatches \
#       -f ref=<branch> -f 'inputs[version]=v2.3.1-<DEV_BUILD_ID>'
```

The version must be the one in `crates/caspar-ui/src/shell.rs` (`meta` checks
it), and its build must be above 321, the last C++ build, or no venue is
offered it and the `updater` job fails with "Up to date".

| Job | What it proves |
|---|---|
| `meta` | the version names the source being built |
| `windows` (release-windows.yml) | static exe builds, signed when the `WINDOWS_SIGN_*` secrets exist, zipped with the NDI DLL, symbols and relay PHP; imports only system DLLs; the updater installs it over a C++ installation and puts the C++ build back |
| `unix` (release-unix.yml) | deb and AppImage on Ubuntu 22.04, both dmgs (signed and notarised when the Apple secrets exist); the deb installs with apt and opens a window under Xvfb; each dmg mounts and has the right architecture |
| `assemble` | every asset in one place with `SHA256SUMS.txt` over them, kept as the `release-dist` artifact: the exact files a tag would publish |
| `updater` (Ubuntu, Windows, macOS) | a build 321 updater is served that release as GitHub serves a published one, is offered it, picks its platform's package, downloads it and verifies it against that `SHA256SUMS.txt` (`end_to_end -- release_dry_run`); on Windows the real zip is then installed over a C++ installation, restarted and put back; on Linux the deb is installed with apt and reports the new version |
| `publish` | skipped: it runs on a tag only, and on a tag only after `updater` passed |

On a tag, `publish` uploads the `release-dist` files unchanged, so what was
checked is what venues download.

The updater check can run against any assembled release on a developer
machine too: put the assets and their `SHA256SUMS.txt` in a folder, then

```
CASPAR_DRY_RUN_DIST=<folder> CASPAR_DRY_RUN_VERSION=2.3.1-322 \
  cargo test -p caspar-updater --test end_to_end -- release_dry_run
```

## Results, 2026-12-10

### Local, Linux (Ubuntu 24.04 container)

Source: main at `cc35f27` with `DEV_BUILD_ID` raised to 322 (what PR #115 does).

1. `cargo build --release --locked -p caspar-client` with the release
   workflows' `CASPAR_UPDATE_SOURCE`: built in 3 min 32 s.
2. `make-deb.sh v2.3.1-322`: `casparcg-client-v2.3.1-322-linux-amd64.deb`,
   11,153,868 bytes. `make-appimage.sh` with appimagetool 1.9.0 (hash checked):
   `casparcg-client-v2.3.1-322-linux-x86_64.AppImage`, 14,985,720 bytes.
3. Smoke test as release-unix.yml runs it: the deb installs with apt,
   `casparcg-client --version` prints `CasparCG Client 2.3.1`, the window
   stays up 10 s under Xvfb (exit 124, the pass), the AppImage runs `--version`.
4. Upgrade: a 2.3.1-321 deb installed, then the 322 deb: apt reports
   "Unpacking casparcg-client (2.3.1-322) over (2.3.1-321)".
5. `SHA256SUMS.txt` over the two Linux packages and stand-ins for the
   Windows and macOS assets (built on their own runners), then
   `release_dry_run`: "2.3.1 build 322 is available. You are on 2.3.1 build
   321.", `casparcg-client-v2.3.1-322-linux-amd64.deb` downloaded and verified
   (sha256 `82ec71f7…aaca6b`), Install hidden ("works on Windows only", as in
   the C++ client). Passed.

### CI

See the dispatched run linked from the pull request that added this file;
results are added here when it finishes.

### Findings

- **main cannot be released yet.** `DEV_BUILD_ID` is 321, the last C++
  build, so no venue on 321 would be offered it. PR #115 raises it to 322 and
  adds a check against every published build; a dry run with 321 is useful
  only for the build and package jobs.
- **`--version` does not name the build.** It prints `CasparCG Client 2.3.1`;
  PR #115 adds the commit (`2.3.1.<commit>`) as the Qt client printed it.
  Neither shows 322, so the deb's version (`dpkg-query -W casparcg-client`) is
  how to tell builds apart on Linux.
- **The release built only the default features.** release-unix.yml and
  release-windows.yml build `-p caspar-client` without features, so template
  previews and audio are left out; PR #115 adds the `release` feature set.
- **Before this change a release was published without the updater ever
  seeing it**: `publish` recomputed `SHA256SUMS.txt` and uploaded straight
  away. Now the same files go through `updater` first and `publish` uploads
  them as checked.
- **Signing was not exercised.** The secrets cannot be read from here; the
  signing steps run only where they exist (item 107 is the certificates).

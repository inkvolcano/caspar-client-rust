# Packaging

Release packages for each platform, built by `.github/workflows/release.yml` on
a tag. The names are the ones the C++ client's updater already matches on
(`ClientRelease::assetFor`), so a venue on the C++ client can update to the Rust
one from **Help → Check for Updates**.

| Asset | Built by | Picked by the updater on |
|---|---|---|
| `casparcg-client-<tag>-windows.zip` | `packaging/windows/` | Windows |
| `casparcg-client-<tag>-macos-arm64.dmg` | `packaging/macos/package.sh` | Apple silicon |
| `casparcg-client-<tag>-macos-x86_64.dmg` | `packaging/macos/package.sh` | Intel Macs |
| `casparcg-client-<tag>-linux-amd64.deb` | `packaging/linux/make-deb.sh` | Linux |
| `casparcg-client-<tag>-linux-x86_64.AppImage` | `packaging/linux/make-appimage.sh` | nothing (for non-Debian machines) |
| `SHA256SUMS.txt` | release.yml, over all of the above | verifying each download |

`<tag>` is the release tag, `v2.3.1-321` style: three numbers, then optionally
a dash and the build. The scripts refuse anything else.

## macOS

```
cargo build --release -p caspar-client --target aarch64-apple-darwin
packaging/macos/package.sh arm64 v2.3.1-321 target/aarch64-apple-darwin/release/caspar-client
```

Produces a dmg holding `CasparCG Client.app`, the licence and change log when
the repository has them, and a link to `/Applications`, as the C++ dmg does.
The bundle keeps the C++ client's identifier (`com.casparcg.client`), executable
name (`casparcg-client`) and icon. Signing and notarisation use the same
environment variables as the C++ `tools/build-macos.sh`
(`MACOS_SIGN_NAME`, `APPLEID`, `APPLEIDPASS`, `APPLEIDTEAM`) and the same
entitlements; without them the dmg is unsigned.

Differences from the C++ build:

- `LSMinimumSystemVersion` is 11.0 (`MACOS_MINIMUM_SYSTEM_VERSION` overrides).
  The C++ build needed 13 for its Boost; the Rust build has no such floor.
- `CFBundleShortVersionString` is the version and `CFBundleVersion` the build;
  the C++ plist said 1.0 for both.
- The x86_64 dmg is cross-compiled on an arm64 runner.

## Linux

```
cargo build --release -p caspar-client
packaging/linux/make-deb.sh v2.3.1-321 target/release/caspar-client
APPIMAGETOOL=/path/to/appimagetool packaging/linux/make-appimage.sh v2.3.1-321 target/release/caspar-client
```

The deb has the C++ CPack deb's package name (`casparcg-client`) and paths
(`/usr/bin/casparcg-client`, the same desktop file and icon), so installing it
upgrades a C++ installation in place and `apt remove casparcg-client` still
works. Its `Depends` is what `dpkg-shlibdeps` finds plus the X11, xkbcommon
and OpenGL libraries the window opens at run time, which no linker sees.

It is built on Ubuntu 22.04 so it runs on 22.04 and later. The C++ client
published one deb per Ubuntu release because it linked that release's Qt; the
Rust binary links only libc, so one deb serves both.

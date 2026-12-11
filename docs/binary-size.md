# Binary and package size

How big the client and its packages are, what was tried to make them smaller,
what was kept, and what holds the size from now on (item 370).

## The figures

Linux x86-64, the release feature set (`--features release`: NDI and preview
sound, HTML template preview), measured with `tools/size/report.sh` on a
4-core container (2026-12-10). The binaries are stripped the way the packages
strip them (`strip --strip-unneeded`); the deb is `packaging/linux/make-deb.sh`
with the client and Template Push in it.

| Build | Client | Template Push | .deb | Build time (client) |
|---|---:|---:|---:|---:|
| main before item 369/370 | 46.7 MiB | | 18.4 MiB | 7 min 50 s |
| + dependency changes (item 369) | 46.1 MiB | 11.9 MiB | 17.1 MiB | 7 min 50 s |
| + `codegen-units = 1` | 41.3 MiB | 10.8 MiB | 16.4 MiB | 8 min 05 s |
| + `lto = "thin"` | 46.1 MiB | 11.9 MiB | 16.9 MiB | 7 min 35 s |
| + thin LTO and one codegen unit | 42.2 MiB | 10.9 MiB | 16.4 MiB | 6 min 35 s |
| **+ fat LTO and one codegen unit (kept for releases)** | **39.1 MiB** | **9.9 MiB** | **15.9 MiB** | 13 min |
| + `opt-level = "s"` on everything (not kept) | 27.9 MiB | | | |

Every row from the second on has the dependency changes (the sysinfo and zip
feature trims came after the `codegen-units` row; on Linux they change less
than 0.1 MiB, they matter on Windows). Build times are one run each on a
machine doing nothing else; on a CI runner the fat LTO build takes about 5
minutes more than before.

So a release is about 16 % smaller than before (client 46.7 → 39.1 MiB, deb
18.4 → 15.9 MiB).

Windows and macOS: the `Binary size` workflow (`.github/workflows/size.yml`)
builds the same release feature set with the same settings on both and puts
the figures in its job summary (Windows: the two exes and a zip of just the
exes, while the release zip also carries the NDI runtime DLL, the licence
and the notices; macOS: the two binaries stripped with `strip -S -x`, as
`packaging/macos/package.sh` and `packaging/push/make-app.sh` strip the
app's binaries), next to the C++ client's last release's assets.

### Against the C++ packages

The C++ client's packages are not comparable file for file:

* the C++ deb ships only its executable and depends on the system's Qt 6,
  VLC, GStreamer and Boost packages (installed separately, well over 100 MiB);
  the Rust deb carries everything it needs except GTK/WebKitGTK and ALSA;
* the C++ Windows zip carries the Qt DLLs, plugins and the VLC libraries next
  to the exe; the Rust zip has the two exes, the NDI runtime DLL (with its
  licence file when the runtime has one), LICENSE.txt and the notices;
* the C++ dmg carries the Qt frameworks inside the app bundle.

The `cpp-packages` job of the size workflow lists the asset sizes of the C++
client's last release: the newest release in inkvolcano/casparcg-builds, where
both clients publish, whose build number is at most `LAST_CPP_BUILD`
(`crates/caspar-ui/src/shell.rs`). It reads with `ORACLE_SOURCE_TOKEN` when
that secret is set. The C++ figures were not readable from the session that
wrote this page, so the table above has none of its own.

## What was kept

* **Fat LTO and one codegen unit for release builds.** Set as
  `CARGO_PROFILE_RELEASE_LTO=fat` and `CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1`
  by `packaging/reproducible-env.sh`, which the release jobs
  (`release-unix.yml`, `release-windows.yml`, `packaging/linux/build-release.sh`)
  and the reproducibility check (`check-reproducible.sh`) all use, so the
  check covers what ships. `size.yml` and `symbols.yml` load them from the
  same script. Not in
  `[profile.release]`: every test, perf, soak and latency workflow also builds
  `--release`, and would all pay the longer link for nothing. A local
  `cargo build --release` is therefore bigger than the shipped binary; use
  `eval "$(packaging/reproducible-env.sh --export)"` to build what ships.
* **`panic = "unwind"` is unchanged.** The window catches a panel's panic and
  keeps playout running (docs/panics.md), which needs unwinding; LTO does not
  change that. The packaged LTO build was started under Xvfb (it ran until
  stopped, as the release smoke test checks).
* **Crash reports still resolve.** A fat-LTO build made with
  `reproducible-env.sh` and `symbols.sh` was made to panic (stripped binary,
  libxkbcommon-x11 hidden), and `cargo xtask symbolicate` turned its frames
  block into functions and lines with the symbols archive, down to
  `caspar_ui::app::run` and `caspar_client::main`. LTO inlines more, so a
  frame lists more "inlined into" lines; nothing is lost (2026-12-10).
* **No `strip = true` in the profile.** The release jobs split the line tables
  into the symbol files (`packaging/symbols.sh`) before the packaging scripts
  strip the binary; stripping in the profile would leave nothing to split.
* Dependency trims from item 369 (docs/dependencies.md): one TLS crypto
  provider instead of two, one digest stack, sysinfo with only its process
  table, zip without zlib-rs and the zopfli compressor.

## What was not kept

* **`opt-level = "s"`** gives another 11 MiB (39.1 → 27.9) but makes
  everything slower: start to first frame with a 2,000-item rundown went from
  about 450 to 505 ms here, and OSC dispatch, Library loads and egui's
  tessellation would pay the same. A playout client should not trade speed
  for megabytes. Setting it for single dependencies (the WebKitGTK bindings,
  image decoders) is possible with `[profile.release.package.<name>]` if size
  becomes a problem; measure with the perf gates first.
* **Thin LTO** alone saves nothing measurable; with one codegen unit it is
  between the two.
* **Dropping egui or eframe features**: the shell already uses eframe with
  `default-features = false` and only `default_fonts`, `glow`, `wayland`,
  `x11`, plus wgpu with one API per OS for the fallback where OpenGL cannot
  draw (`caspar-renderer`, item 247), plus accesskit, which the accessibility work
  needs. egui_extras only has `image`. The image decoders (`bmp`, `gif`,
  `jpeg`, `png`, and `tga`, `tiff`, `webp` in caspar-preview) are the formats
  the C++ client's Qt image plugins read for previews and thumbnails.

Startup with and without fat LTO measured the same within the noise (perf
gates `startup` workload, interleaved runs: 319-335 ms against 320-323 ms,
446-489 ms against 492-517 ms with the 2,000-item rundown).

## What holds it

* The perf gates (docs/performance-gates.md) have a `size` workload and a
  `client_binary_mib` gate: the client binary stripped as the packages strip
  it, at most 56 MiB, and no more than 5 % + 0.5 MiB over main's. The
  ceiling was 50 MiB until item 247 (PR #257) added wgpu as the fallback
  renderer where OpenGL cannot draw (Remote Desktop, VMs): about +4.3 MiB,
  measured on Template Push with fat LTO (11.6 → 15.9 MiB), accepted by the
  owner. Until main's figure includes wgpu, the gate allows 6 MiB more
  (`WGPU_ALLOWANCE_MIB` in `crates/caspar-perf-gates/src/gates.rs`): the
  `size` workload also records `client_binary_wgpu` (1 when the binary has
  wgpu's crates in it), and the extra applies only while some main run being
  compared has none. It ends by itself: on pull requests once their merge
  base has #257, in main's and the nightly's history once the last five runs
  pooled all have wgpu. On pull
  requests it measures the plain `--release` build `perf.yml` makes.
* `size.yml` measures the shipped configuration on all three systems on pull
  requests that change dependencies or the build profile, weekly, and by
  hand, and holds it to the same budget.

To measure locally:

```sh
export CARGO_PROFILE_RELEASE_LTO=fat CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1
cargo build --release --locked -p caspar-client --features release
cargo build --release --locked -p caspar-push
tools/size/report.sh target/release/caspar-client target/release/caspar-push
```

Build the two in separate cargo runs: one run unifies their features and
measures something no package contains.

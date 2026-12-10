# Dependencies and feature flags

## Shared versions

Every outside crate that more than one of our crates uses has its version in
`[workspace.dependencies]` in the root `Cargo.toml`. A crate opts in with

```toml
tokio = { workspace = true, features = ["rt", "sync"] }
```

and adds only the features it needs on top of the workspace's. Rules:

- Add a new shared crate (or bump one) in the root `Cargo.toml`, never with a
  version in a crate's own `Cargo.toml`. A crate that is the only user of a
  dependency may keep its own version line; move it to the root when a second
  crate needs it.
- The workspace entry turns default features off wherever our crates turned
  them off (`chrono`, `criterion`, `eframe`, `futures-util`, `image`,
  `reqwest`, `tokio`, `tokio-tungstenite`), so members can only add features.
  `eframe` is `default_fonts, glow, system_fonts, wgpu_no_default_features,
  wayland, x11`: glow draws the window, wgpu is the fallback where OpenGL
  cannot (`caspar-renderer`, docs/software-rendering.md). caspar-renderer
  turns on one wgpu API per OS (`dx12`, `metal`, `vulkan`); eframe's `wgpu`
  feature would add OpenGL ES, WebGPU and Vulkan everywhere. `system_fonts` is egui's system font provider
  (fontique over DirectWrite, CoreText or fontconfig, which it dlopens):
  characters no bundled font has, such as Japanese, Chinese and Korean, come
  from the system's fallback, as Qt's do (`crates/caspar-ui/tests/cjk_fonts.rs`).
- wgpu's Direct3D 12 backend needs `gpu-allocator` built against the same
  `windows` version as wgpu-hal (0.62). With cpal 0.15 Cargo picked 0.54 for
  it and the Windows build failed (PR #25); a second `windows` version coming
  back would do the same. `cargo check -p caspar-renderer --target
  x86_64-pc-windows-msvc` shows it from Linux.
- `caspar-preview` keeps its own `egui = { version = "0.38", default-features
  = false }` line because inherited dependencies cannot turn defaults off. The
  version must move with the workspace one.
- The `md5` crate on crates.io is a different crate: we use `md-5`, which is
  imported as `md5`.

### Duplicate versions left in the tree

`cargo tree -d --workspace --all-features` still lists these. None of them
comes from a version line of ours; each is two upstream crates disagreeing
(checked 2026-12-10, item 369):

| Crate | Old version pulled in by |
|---|---|
| base64 0.22, webpki-roots 0.26, ring, getrandom 0.2 | `ureq` 2 in caspar-push (only the Template Push binary; see below) |
| thiserror 1, quick-xml 0.41, rustix 0.38, linux-raw-sys 0.4 | winit, smithay and wayland-scanner under eframe |
| nix 0.26, bitflags 1 | `serialport` under tokio-serial (caspar-gpi) |
| syn 2 / 3 | proc macros on either side of the syn 3 move |
| phf 0.12 | chrono-tz 0.10 (accesskit has moved to phf 0.14) |
| miniz_oxide 0.8 | png (flate2 is on 0.9) |
| system-deps 7 | soup3-sys / webkit2gtk-sys under wry |
| mach2 0.4 (macOS) | sysinfo; cpal 0.18 is on 0.6 |

`libc`, `log`, `smallvec`, `fastrand` and `serde_core` also show up, but as
one version built with two feature sets (host and target), not as two
versions.

Gone in item 369: the second digest stack (sha1/sha2/md-5 0.10 beside 0.11,
with block-buffer, crypto-common and cpufeatures twice) by moving to
tokio-tungstenite 0.30 and the digest family to 0.11 together; `sha1_smol`
(caspar-common and caspar-push use `sha1` + `hex` like everyone else); rand
0.8 and its chain (tungstenite 0.30 uses rand 0.10); `windows` 0.54 and `ndk`
0.8 (cpal 0.18); and the second TLS crypto provider in the client.

**One TLS crypto provider.** reqwest's `rustls` feature builds aws-lc-rs into
the client (caspar-updater, caspar-sheets), and caspar-web used ring, so the
client carried both. caspar-web now uses aws-lc-rs too (the workspace
`rustls` entry). rustls itself deprecates its ring provider (no post-quantum
key exchange). Building aws-lc-sys for Windows needs NASM on PATH (and
CMake), as reqwest already did: install them, or set `AWS_LC_SYS_PREBUILT_NASM=1`
to use the objects aws-lc-sys ships. Do not turn ring back on in a client crate:
`cargo tree -p caspar-client --features release -i ring` must print nothing.

**ureq 2 stays in caspar-push.** ureq 3 has only per-phase total timeouts,
not the per-read and per-write inactivity timeouts that stand in for Qt's
`setTransferTimeout(20000)` (a slow upload that keeps moving must not be cut
off; a stalled one must). Its ring and old base64 only reach the Template
Push binary.

**libloading stays on 0.8** in caspar-ndi: glutin (under eframe) is on 0.8,
so 0.9 would add a second copy.

Check new ones with `cargo tree -d --workspace --all-features -e normal,build,dev`
and `cargo tree -i <crate>@<version>` to see who asks for the old one. For
what actually ships, use `cargo tree -p caspar-client --features release
--target all -e normal -d`.

### Unused dependencies

Run `cargo machete` (needs a recent stable to install). It cannot see:

- `md-5`, imported as `md5` (ignored in caspar-panel-rundown, caspar-rundown-io
  and caspar-sheets);
- `image` in caspar-ui, which turns on the decoders behind egui_extras' image
  loaders.

Both are listed under `[package.metadata.cargo-machete]` in the crate.

## Feature flags

Only `caspar-ops`, `caspar-panel-library` and `caspar-rundown-tabs` have default
features.

| Crate | Feature | Default | What it does | Turned on by |
|---|---|---|---|---|
| qtcompat | `url` | no | QUrl, QUrlQuery, IDNA (pulls in `idna`) | core, web, repository, panel-rundown |
| qtcompat | `net` | no | QTcpServer::listen on tokio (socket2, libc) | osc, sheets |
| qtcompat | `tls` | no | rustls on the system's trust store, refusals and socket failures in Qt's `errorString()` words (rustls, rustls-platform-verifier) | updater, push |
| qtcompat | `tls-testing` | no | the servers of `oracle/network/cases.txt` (tests only) | updater, push (dev) |
| caspar-common | `egui` | no | egui stand-ins for Qt widget behaviour (QLineEdit clear button) | panel-library, panel-rundown |
| caspar-ndi | `playback` | no | play receiver audio with cpal; Linux needs libasound2-dev | panel-ndi `playback`, preview `audio-out` |
| caspar-panel-ndi | `playback` | no | viewers play their source's audio | nothing yet |
| caspar-preview | `audio-out` | no | play Live and clip sound on this machine (cpal) | caspar-ui `audio-out` |
| caspar-preview | `webview` | no | HTML/OGraf preview with wry; Linux needs libwebkit2gtk-4.1-dev | caspar-ui `webview` |
| caspar-ui, caspar-client | `audio-out`, `webview` | no | pass the two above through to the shell and the binary | release builds that want them |
| caspar-rundown-tabs | `open-from-url` | yes | download a repository rundown into its tab (HTTP client) | default |
| caspar-panel-library | `core` | yes | bridge to caspar-core's event bus | default |
| caspar-ops | `ui` | yes | egui panels and dialogs | default (caspar-updater turns it off) |
| caspar-updater | `ui` | no | egui dialogs | caspar-ui |
| caspar-ops, caspar-panel-inspector, caspar-preview | `mock` | no | the `mock` module of in-memory stand-ins | the crate's own tests and examples; caspar-ui for caspar-preview |

CI builds Linux with `--all-features`, so every flag above is compiled there.
A plain `cargo build --release -p caspar-client` leaves out `audio-out`,
`webview` and the NDI viewers' `playback`; pass `--features
audio-out,webview` to get them.

## Test-only code in release builds

`mock` modules are compiled only for the crate's own tests and examples, or
when a crate asks for the `mock` feature. The crate's dev-dependency on
itself (`caspar-ops = { path = ".", features = ["mock"] }`) is what turns it
on for its integration tests and examples; unit tests get it from
`cfg(test)`. Do the same for a new crate's mocks rather than leaving the
module public in every build.

Still in release builds on purpose, because the shell runs on them until the
real wiring lands:

- `caspar-preview`'s `mock` feature (`deps::mock::Mocks`, `media::mock::MockMedia`),
  which caspar-ui turns on to run the media panels without a database;
- `caspar-panel-library::mock::MockViewModel` (the Library without a database);
- `caspar-panel-settings::mock` (`MemoryBackend`, `RecordingServices`,
  `FixedPanels`, `SimpleLayoutRules`, used by caspar-ui's settings host and
  help menu).

Gate each behind `mock` once caspar-ui stops using it.

## Updates and the MSRV

Dependabot (`.github/dependabot.yml`) opens grouped PRs on Mondays: one for
minor and patch updates of all crates, one for the egui family (egui,
eframe, egui_extras and egui's support crates, any update type),
one for the fuzz crate's own lockfile, and one for GitHub Actions. Major
updates outside egui come one PR per crate. The digest family (`sha1`,
`sha2`, `md-5`, `digest`) and tungstenite form a third group for patch
updates, and a new minor or major line of `sha1`, `sha2` or `md-5` is
ignored: tungstenite picks the `sha1` line, so bump the three by hand together
with tokio-tungstenite once it has moved, or the tree carries two digest
stacks (which CI would not notice: `deny.toml` allows duplicates). An egui PR is a port: follow
[upgrading-egui.md](upgrading-egui.md).

The workspace declares its minimum supported Rust in the root `Cargo.toml`
(`rust-version`, inherited by every crate with `rust-version.workspace =
true`). It is 1.96 because parlance 0.1 (fontique, which eframe's system
fonts bring in for CJK labels) needs it; egui 0.38 and sysinfo
0.40 need 1.95. Our own code builds on it too. The `msrv` job in `ci.yml` runs `cargo
check --workspace --all-targets --locked` on exactly that toolchain, so:

- a dependency update that needs a newer Rust fails `msrv`. Either hold the
  update or raise `rust-version` in the same PR, with the crate that needs it
  in the comment above the line;
- using a language or std feature newer than the MSRV fails it too (clippy's
  `incompatible_msrv` lint also flags std APIs). Raise the MSRV only when
  something we need requires it, not to follow stable;
- a new crate must add `rust-version.workspace = true` next to
  `edition.workspace = true`.

Tools that are installed rather than built into the client (cargo-machete,
cargo-about, cargo-fuzz on nightly) are not held to the MSRV.

Check locally with `rustup toolchain install 1.96 --profile minimal` and
`cargo +1.96 check --workspace --all-targets --locked`.

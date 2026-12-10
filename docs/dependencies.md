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
  `eframe` is `default_fonts, glow, system_fonts, wgpu, wayland, x11`: glow
  draws the window, wgpu is the fallback where OpenGL cannot
  (`caspar-renderer`, docs/software-rendering.md). `system_fonts` is egui's system font provider (fontique over
  DirectWrite, CoreText or fontconfig, which it dlopens): characters no
  bundled font has, such as Japanese, Chinese and Korean, come from the
  system's fallback, as Qt's do (`crates/caspar-ui/tests/cjk_fonts.rs`).
- `gpu-allocator` (under wgpu's Direct3D 12 backend) accepts `windows`
  0.53 to 0.62, and Cargo resolves it to 0.54 because cpal 0.15 needs that;
  wgpu-hal passes it 0.62 types and the Windows build fails (as in PR #25).
  `Cargo.lock` therefore names `windows 0.62.2` under `gpu-allocator`, edited
  by hand. A `cargo update` that puts 0.54 back breaks the Windows build;
  restore the line (`cargo check -p caspar-renderer --target
  x86_64-pc-windows-msvc` shows it from Linux).
- `caspar-preview` keeps its own `egui = { version = "0.38", default-features
  = false }` line because inherited dependencies cannot turn defaults off. The
  version must move with the workspace one.
- The `md5` crate on crates.io is a different crate: we use `md-5`, which is
  imported as `md5`.

### Duplicate versions left in the tree

`cargo tree -d --workspace --all-features` still lists these. None of them
comes from a version line of ours; each is two upstream crates disagreeing:

| Crate | Old version pulled in by |
|---|---|
| base64 0.22, webpki-roots 0.26 | `ureq` 2 in caspar-push (ureq 3 changes the API) |
| thiserror 1, quick-xml 0.41, rustix 0.38 | winit, smithay and wayland-scanner under eframe |
| nix 0.26, bitflags 1 | `serialport` under tokio-serial (caspar-gpi) |
| syn 2 / 3 | proc macros on either side of the syn 3 move |
| itertools 0.13 | criterion (benches only) |
| hashbrown 0.15, foldhash 0.1 | `hashlink` under rusqlite |
| getrandom 0.2 | ring and rand 0.8 (tungstenite) |
| miniz_oxide 0.8 | png |
| system-deps 7 | soup3-sys / webkit2gtk-sys under wry |

`libc`, `log`, `smallvec` and `serde_core` also show up, but as one version
built with two feature sets (host and target), not as two versions.

Check new ones with `cargo tree -d --workspace --all-features -e normal,build,dev`
and `cargo tree -i <crate>@<version>` to see who asks for the old one.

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

- `caspar-ui::mock` (`MockData`, the panels still drawn from example data);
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
eframe, egui_extras, egui_dock and egui's support crates, any update type),
one for the fuzz crate's own lockfile, and one for GitHub Actions. Major
updates outside egui come one PR per crate. The digest family (`sha1`,
`sha2`, `md-5`) is ignored past 0.10, as above. An egui PR is a port: follow
[upgrading-egui.md](upgrading-egui.md).

The workspace declares its minimum supported Rust in the root `Cargo.toml`
(`rust-version`, inherited by every crate with `rust-version.workspace =
true`). It is 1.95 because egui 0.38, egui_dock 0.23 and sysinfo 0.40 need
it; our own code builds on it too. The `msrv` job in `ci.yml` runs `cargo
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

Check locally with `rustup toolchain install 1.95 --profile minimal` and
`cargo +1.95 check --workspace --all-targets --locked`.

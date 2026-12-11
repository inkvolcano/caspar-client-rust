# Upgrading egui

egui breaks its API in most minor releases. Dependabot opens one grouped PR (the
`egui` group in `.github/dependabot.yml`) for egui, eframe, egui_extras
and the egui support crates. Treat that PR as a port, not a bump:
it needs the code changes below and a look at every panel.

## What happened last time

There has been no egui upgrade in this repository yet. Every crate started on
egui 0.38 / eframe 0.38 (and egui_dock 0.23 until EL-10 replaced it with
`caspar_ui::dock`) (the latest when the shell was
written, December 2026), and the only egui-related dependency change since was
item 99 (PR #113), which moved the version lines into
`[workspace.dependencies]` and dropped `egui_system_font_provider`. When you
do the first upgrade, replace this section with what broke, so the next one
starts from real notes.

What we already know is fragile, from the code as it is:

- **Version lines that must move together.** `egui` and `eframe` in the root
  `Cargo.toml`; `egui_extras` in `crates/caspar-ui/Cargo.toml`;
  and caspar-preview's own `egui = { version = "...", default-features =
  false }` line, which cannot inherit from the workspace (see
  [dependencies.md](dependencies.md)). If one is left behind, Cargo builds two
  egui versions and the types stop matching across crates.
- **The panel layout.** `caspar-ui/src/dock.rs` draws the panels' frames,
  tabs and handles itself with `Ui::new`, `Ui::interact`, the painter and
  AccessKit node builders; those egui calls are where a new egui breaks it.
  `cargo test -p caspar-ui --lib dock` pins the geometry.
- **The theme.** `caspar-ui/src/theme` sets `egui::Style`, `Visuals`,
  `Spacing` and `dock::FrameStyle` field by field to match the Qt
  stylesheets. Renamed or new fields compile fine but change how things look,
  so read egui's CHANGELOG for anything under Style,
  Visuals, Spacing, rounding, strokes or text styles, not only the compile
  errors.
- **eframe's App trait and the backend.** 0.38 calls `App::ui(&mut self, ui,
  frame)`; earlier versions had `update(ctx, frame)`. Every example
  (`crates/*/examples`) and the shell implement it. eframe draws with
  `glow`, and `caspar-renderer` falls back to wgpu (eframe's
  `wgpu_no_default_features` plus one wgpu API per OS, see
  [software-rendering.md](software-rendering.md)): check the new eframe
  still offers both, that `caspar-renderer`'s `wgpu` version matches the one
  the new egui-wgpu uses, and that egui-wgpu from crates.io builds against
  the workspace's patched epaint. Run the `software-rendering` workflow.
- **Native windows.** caspar-preview's `webview` feature hands eframe's
  window to wry through `raw-window-handle`. A winit or raw-window-handle
  bump under eframe has to match what wry wants.
- **Patched copies in `third_party/`.** `egui`, `epaint` and `egui_glow` are
  used from patched copies (`[patch.crates-io]`; ClearType: see
  [cleartype.md](cleartype.md); right-to-left text: see
  [bidi-text.md](bidi-text.md); both listed in `third_party/README.md`). An
  upgrade has to copy in the new releases and re-apply the marked hunks
  (`tools/third-party-diff.sh` shows them); otherwise Cargo warns that the
  patch was not used, Windows text goes back to grey and Hebrew and Arabic
  read backwards. Then run `cargo test -p caspar-ui --test bidi_text`.
- **MSRV.** egui raises its `rust-version` often. If the new release needs a
  newer Rust than the workspace's `rust-version`, the `msrv` CI job fails:
  raise `rust-version` in the same PR (see [dependencies.md](dependencies.md)).

## How to upgrade

1. Bump every line listed above to the new versions, then `cargo update -p
   egui -p eframe -p egui_extras` (not a plain `cargo update`,
   so the lockfile only moves where it has to).
2. `cargo tree -d -i egui --workspace` must show one egui version.
3. Fix compile errors with `cargo clippy --workspace --all-targets -- -D
   warnings`, then `cargo test --workspace`.
4. Do the visual check below, before and after, and compare.
5. Write down what broke in "What happened last time" above.

## Checking the panels visually

The tests check models and behaviour, not pixels, so look at the window.
Take the "before" screenshots on main first, then the "after" ones on the
upgrade branch, with the same commands.

Text: run `tests/visual/text/run.sh` before and after and compare its table
with [visual/text.md](visual/text.md). egui's text options and their defaults
change between releases; that page says which ones the client sets and why.

On Linux without a display (CI or a cloud box), run under Xvfb. eframe needs
`libxkbcommon-x11-0` (`apt install xvfb libxkbcommon-x11-0 imagemagick`).

```sh
cargo build -p caspar-ui --example shell --example theme_gallery

# The theme against the Qt oracle's screenshots: compare
# /tmp/<Theme>.png with crates/caspar-ui/tests/golden/theme/<Theme>.png.
for t in Flat Curve Light; do
  xvfb-run -a -s "-screen 0 1600x1000x24" \
    target/debug/examples/theme_gallery $t /tmp/$t.ppm
  convert /tmp/$t.ppm /tmp/$t.png
done

# The whole shell with its demo rundown, one theme at a time.
for t in Flat Light; do
  xvfb-run -a -s "-screen 0 1600x1000x24" sh -c "
    target/debug/examples/shell Theme=$t & sleep 15
    import -window root /tmp/shell-$t.png; kill \$!"
done
```

The shell opens with the What's New window over the left side; the panels
behind it are checked through their own examples. Each panel crate has one
(`cargo run -p caspar-panel-library --example library`, and likewise for
`caspar-panel-rundown`, `-status`, `-settings`, `-action`, `-inspector`,
`-ndi`, `caspar-ops`, `caspar-sheets`, `caspar-preview`, `caspar-screens`,
`caspar-updater`); screenshot them the same way.

For the status panels there is a scripted comparison with the C++ client:
`tests/visual/status/run.sh ../casparcg-client` renders each fixture with
both and writes side-by-side and difference images (see
[visual/status.md](visual/status.md)). Run it before and after.

Look in particular at:

- tab bars and the dock (tab height, selected-tab colour, the drop overlay
  when dragging a tab, close buttons);
- the rundown rows: selection colour, row height, the coloured on-air and
  error rows, the duration and timer columns lining up;
- text: Open Sans in every face, the clock's digit font, and no text cut off
  in the Server Status buttons or the Trigger Banks row;
- line edits with the clear button, combo boxes, and the scroll bars;
- the same at 1.5x and 2x scale (`WINIT_X11_SCALE_FACTOR=2`), compared with
  the DPI screenshots from item 70 if you have them.

Attach the before and after screenshots to the PR.

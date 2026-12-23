# Patched third-party crates

Copies of crates.io releases with small patches, used through
`[patch.crates-io]` in the root `Cargo.toml`. Each patch closes a toolkit
limit from `docs/egui-limits.md`; every changed place is marked
`Patch (CasparCG client)` in the code.

| Crate | Release | Patch | Why |
|---|---|---|---|
| `epaint` | 0.38.0 | `src/text/lcd.rs` (new), `text/mod.rs`, `text/font_face.rs`, `text/glyph_atlas.rs` | Sub-pixel (ClearType) glyphs in the font atlas: EL-12b, `docs/cleartype.md` |
| `egui_glow` | 0.38.0 | `src/lcd.rs` (new), `lib.rs`, `painter.rs`, `shader/fragment.glsl` | Draws those glyphs with dual-source blending and Qt's gamma blend: EL-12b |
| `epaint` | 0.38.0 | `Cargo.toml` (`unicode-bidi`), `text/text_layout.rs`, `text/text_layout_types.rs`, `text/galley_cache.rs`, `text/mod.rs`, `shapes/text_shape.rs` | Unicode bidi: right-to-left runs shaped right to left and reordered per row, Qt's cursor positions, grapheme cursor steps: EL-13, `docs/bidi-text.md` |
| `egui` | 0.38.0 | `lib.rs`, `text_selection/visuals.rs`, `widgets/text_edit/builder.rs`, `widgets/text_edit/text_buffer.rs` | Selection in mixed-direction rows, right-to-left fields lined up on the right like `QLineEdit`, Delete removes a whole grapheme: EL-13 |
| `epaint` | 0.38.0 | `text/font_tweak.rs`, `text/family.rs` | Colour emoji where Qt draws them on Linux: `FontTweak::skip_in_fallback`, emoji sequences to the face that has all of them (item 421, `docs/emoji.md`) |
| `egui` | 0.38.0 | `style/text_style.rs` | The font tweak editor ignores the field above (item 421) |
| `egui` | 0.38.0 | `containers/scroll_area.rs` | `State::set_offset` and `State::shown_bars`, so Qt's scroll bars (`caspar_common::qt_chrome`) move the area they belong to and read which bars it shows (item 385) |
| `egui` | 0.38.0 | `context.rs` | Debug builds only: using a `Context` inside its own `read`/`write`/`data` closure panics at once. It used to freeze the window for good, and only when another thread asked for a repaint in between |
| `epaint` | 0.38.0 | `src/text/whole_pixel.rs` (new), `text/mod.rs`, `text/text_layout.rs`, `text/galley_cache.rs` | Windows GDI layout: whole-pixel advances and no kerning, switched by `set_whole_pixel_advances`, part of the galley cache key; Qt's elision tie rule for `…`: EL-12a, `docs/visual/text.md` (On Windows) |
| `eframe` | 0.38.0 | `src/native/viewport_owner.rs` (new, `eframe::viewport_owner`), `native/mod.rs`, `lib.rs` (also re-exports `winit`), `native/glow_integration.rs`, `native/wgpu_integration.rs` | A viewport can name its owner window (set at creation on Windows) and its live winit window can be looked up, for dialogs owned by their window and blocked like Qt's `exec()`: EL-2, `crates/caspar-ui/src/native_dialogs.rs`; tested by `crates/caspar-ui/tests/native_dialog_window.rs` |

The copies drop the crates' `Cargo.lock`, benches and examples (and their
`[[bench]]` / `[[example]]` sections), and eframe's `src/web/` (the wasm
backend, never built for the client); nothing else differs from the release
outside the files listed.

## Rules

- Keep a patch small and in its own marked hunks, so it can go upstream and so
  a newer release can be taken by copying it in and re-applying the hunks.
- `tools/third-party-diff.sh` downloads each release and prints the copy's
  difference from it. Check it lists only the files above.
- Upgrading egui: copy the new release of each crate here, re-apply the hunks
  (the diff from the script), run `cargo test -p caspar-cleartype` under
  `xvfb-run`, `cargo test -p caspar-ui --test bidi_text` and the egui_glow / epaint unit tests:
  `cargo test --manifest-path third_party/egui_glow/Cargo.toml --lib --config 'patch.crates-io.epaint.path="<abs>/third_party/epaint"'`.
- Another limit that needs a patch to one of these crates adds its hunks to the
  same copy and a row to the table.

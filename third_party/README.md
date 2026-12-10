# Patched upstream crates

Each directory is a published crate copied unchanged from crates.io, plus the
small patch described here, used through `[patch.crates-io]` in the workspace
`Cargo.toml`. Keep the patch small and marked with a
`caspar-client-rust patch` comment, so it can be carried to a new upstream
version and offered upstream. When upgrading the crate: copy the new release
here, re-apply the patch, and run the tests named below.

## eframe 0.38.0 (EL-2: dialogs as real modal system windows)

egui's `ViewportBuilder` has no owner or parent window, so a dialog opened as
its own viewport was a free-standing top-level window. Qt dialogs belong to
the window that opened them.

- `src/native/viewport_owner.rs` (new, re-exported as `eframe::viewport_owner`):
  `set_owner(child, owner)` names the window that owns a viewport before its
  window is created; `window(id)` returns a viewport's live winit window
  (held weakly, so a closed window is gone); `open_viewports()` lists them.
  `eframe::winit` is re-exported for the window type.
- `src/native/glow_integration.rs`, `src/native/wgpu_integration.rs`: every
  window creation (root and other viewports) passes its attributes through
  `viewport_owner::apply_owner` and records the window with
  `viewport_owner::created`. On Windows the owner becomes
  `WindowAttributesExtWindows::with_owner_window`; winit 0.30 has no
  creation-time owner elsewhere, so the client sets X11/macOS hints afterwards
  (`caspar_screens::modal`).

Tested by `crates/caspar-ui/tests/native_dialog_window.rs` (a real window
under Xvfb) and `caspar_common::os_window` unit tests. Upstream: a
`ViewportBuilder::with_parent` field would replace this patch (to offer as an
egui PR).

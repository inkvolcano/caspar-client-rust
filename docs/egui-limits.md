# egui limits: every one, and how each gets closed

nick's rule (2026-12-10): the Rust client matches the C++ client in every
way. A difference that exists only because egui, eframe, egui_dock, winit,
wry or rfd cannot do what Qt did is **not** accepted; it gets closed. The
deliberate differences nick approved (C++ bugs fixed, accessibility and
contrast, the " - RUST" title, playout that never blocks, and the rest of
[decisions-for-nick.md](decisions-for-nick.md)) stay and are not listed here.

This page is item 384's register. It lists every difference whose stated
cause is the toolkit, from three places:

- `crates/*/DIFFERENCES.md` on `main` (entries that name egui, eframe,
  egui_dock, winit, wry, rfd or "the toolkit"),
- the "egui limit" tags of the item 341/342 triages (PRs #316 and #311),
- the "accepted" lists of `docs/visual/*.md` and the toolkit entries that
  open PRs add (#259, #272, #291, #305, #343).

Each row says how it will be closed, the size, and what it waits for. Ids are
the `<!-- difference: id -->` ids, so `tools/differences-index.py` and this
page can be cross-checked. When a row is closed, delete its DIFFERENCES entry
(and its `// difference:` test tag) and strike the row here with the PR.

## Ways to close a limit

| Code | Way | What it means here |
|---|---|---|
| **W** | Our own widget | A widget in `caspar-widgets` (PR #272) or `caspar_common` that draws and behaves like the Qt one from the ported style sheets. No egui change. |
| **P** | Painter-level drawing | Draw it with `egui::Painter` (shapes, meshes, textures) inside the existing widget. |
| **F** | egui fork patch | A small patch to egui / epaint / egui-winit / eframe / egui_dock kept in `third_party/<crate>` and wired with `[patch.crates-io]` (path, not git, so `cargo deny` and reproducible builds stay as they are, see [dependencies.md](dependencies.md)). Every patch also goes upstream as a PR, and the fork is dropped when a release has it ([upgrading-egui.md](upgrading-egui.md) gets a line per patch). |
| **O** | OS / winit call | A platform call through `raw-window-handle` (Win32, X11, Cocoa) or winit's platform extensions. Any `unsafe` goes into [unsafe.md](unsafe.md). |
| **R** | Replace the part | Replace a dependency outright (for example egui_dock by our own Qt-style dock layout). |

Sizes are working time for one thread including tests and pictures against
Qt: **S** under 1 h, **M** 1-4 h, **L** 1-2 days, **XL** 3+ days.

## Summary

74 rows (some rows group several ids): 9 need no work (they already behave as
Qt; the wording only names egui), 9 are closed by open PRs once merged
(#206, #257, #272, #305, #313, #316, #342), and 56 need work. The work falls
into 16 work items (EL-1 to EL-14b at the end); the S/M ones are listed first.

## 1. Keyboard input (egui-winit drops what winit knows)

winit's `KeyEvent` carries `location` (`KeyLocation::Numpad`), the physical
key and the layout's text. egui-winit turns that into `egui::Event::Key { key,
physical_key, modifiers, .. }` and drops the location; eframe gives the app
no raw winit events. One fork patch closes the whole group: carry
`KeyLocation` (and the unmodified layout text) through to the app.

| Id | Difference | Way | Plan | Size |
|---|---|---|---|---|
| `ui/no-keypad-flag-one-enter` | No keypad flag; keypad Enter is Return; `Num+` hotkeys never match | F | egui-winit: add `location` to `Event::Key` (or an `Event::KeyLocation` side event right after the key, which keeps egui's public enum unchanged for upstream). `shortcuts` maps `Numpad` to Qt's `KeypadModifier`. Upstream PR to emilk/egui. | L (EL-1) |
| `panel-inspector/keypad-enter-does-not-accept-key` | Keypad Enter does not accept the key/value dialog | F | Falls out of EL-1: the value box's filter checks the keypad flag, as the C++ event filter does. | S after EL-1 |
| `panel-settings/keypad-enter-cannot-captured` | Hotkey capture cannot record keypad Enter | F | Falls out of EL-1: the capture button writes `Num+Enter` like `QKeySequenceEdit`. | S after EL-1 |
| `ui/layout-keys-without-egui-key` (PR #305) | A key whose character egui has no `Key` for is taken as the US key at that place (AZERTY `$` = Ctrl+]) | F | Same patch: pass winit's `key_without_modifiers` text with each key so `egui_input::possible_keys` can follow Qt (`QXkbCommon::possibleKeys`) exactly instead of egui's US fallback. | M after EL-1 |
| `ui/azerty-banks-without-shift` (PR #305) | AZERTY banks are Ctrl+& ... Ctrl+ç instead of Qt's Ctrl+Shift+digit | F | With the layout text from EL-1 the matcher can tell AZERTY's Shift+& from US Shift+2 and use Qt's rule. | M after EL-1 |
| `ui/text-fields-treated-one-line-fields` | Every focused text field gets `QLineEdit`'s key rules | W | Not egui-bound in practice: route every multi-line field through one `caspar_widgets::text_edit_multiline` that sets `Focus::TextEdit`. Grep for `TextEdit::multiline` and replace; a test fails on any direct use. | M (EL-5) |
| `ui/ctrl-k-u-never-edit` | Ctrl+K / Ctrl+U never edit, though Qt's plain X11 scheme does | W | PR #348 adds `Scheme { Windows, Mac, X11 }`; under `X11` let egui's Emacs keys through (`is_emacs_edit_key`) as Qt's X11 `KEY_BINDINGS` table does. | S after #348 (EL-5) |
| `ui/one-click-and-drag-distance` (PR #343) | One distance for click and drag | F | egui has one `max_click_dist`. Patch `InputOptions` with a separate drag threshold (Qt `startDragDistance` 10) and no double-click distance. Upstream PR. | M (EL-6) |
| `ui/shift-wheel-pages-window-height` (PR #343) | Shift/Ctrl+wheel page by the window height, not the list's viewport | W | Handle the wheel in our scroll area (EL-3) with `pageStep` = the list's own viewport height. | S inside EL-3 |
| `panel-settings/hotkeys-captured-button` | Hotkey capture is a button, not `QKeySequenceEdit` | W | `caspar_widgets::KeySequenceEdit`: line-edit look, "Press shortcut" placeholder, the recorded text, clear button, as Qt 6.4 draws it. Also closes the visual "Hotkeys" row in [visual/settings.md](visual/settings.md). | M (EL-5) |

## 2. Dialogs, modality and separate windows

Qt dialogs are separate system windows (own title bar, can leave the main
window, task-switcher behaviour) and `exec()` makes them application-modal.
The Rust dialogs are egui windows painted inside the main window. Behaviour
that is already right (playout never stops, answers handled in the same
order) stays: Qt's nested event loop also kept timers running.

Plan (EL-2): every dialog becomes an **egui deferred viewport**
(`Context::show_viewport_deferred`), which eframe opens as its own winit
window. Then:

- **Title bar and size**: the viewport gets the dialog's Qt title, size from
  the .ui file, no minimize/maximize buttons (`ViewportBuilder::with_minimize_button(false)` etc.),
  centred on the parent as `QDialog` does.
- **Owner and modality** (O): winit can set an owner (`WindowAttributesExtWindows::with_owner_window`,
  X11 `with_x11_parent`/`transient_for`), but eframe's `ViewportBuilder` does
  not pass it. Small F patch to eframe: a `with_parent_viewport` field that
  sets the owner. Modality: Windows `EnableWindow(main, FALSE)` while a modal
  dialog is up (what Qt does); X11 `_NET_WM_STATE_MODAL` + `WM_TRANSIENT_FOR`;
  macOS sheet-less modal (`NSWindow` level) as Qt's `exec()`.
- **Native message boxes** stay Qt-drawn message boxes (`caspar_common::dialog::MessageBox`)
  in a viewport, not rfd, because QMessageBox is Qt-drawn on every OS.

| Id | Difference | Way | Plan | Size |
|---|---|---|---|---|
| `ui/prompts-do-not-block` | Close Rundown / Quit / Recover / warnings drawn over the window | O+F | Viewport per box (EL-2); answering order unchanged. | in EL-2 |
| `ui/help-windows-not-modal` | Check for Updates, Download Server, bug report, What's New are not modal; panels stay clickable | O+F | Viewport + modality (EL-2); one Download window per server rule removed, as the C++ allows one modal at a time. | in EL-2 |
| `ui/export-run-log-boxes-egui-windows` | As-Run export boxes are egui windows | O+F | Viewport; `QInputDialog` look with `ButtonBox`. | in EL-2 |
| `panel-settings/dialogs-egui-modals-windows` | Settings and its sub-dialogs are egui modals | O+F | Viewport for Settings, Server, OSC Output, Server Config. | in EL-2 |
| `panel-rundown/dialog-egui-modal` | Open Rundown from URL is an egui modal | O+F | Viewport sized 679x521 from the .ui. | in EL-2 |
| `panel-status/process-menu-actions` | Process confirmations in an egui modal | O+F | Viewport message box. | in EL-2 |
| `ui/safe-start-question-platform-s-message` | Safe start question is rfd's native box (OK/Cancel on old Windows) | O+F | Before the main window exists: open the Qt-style `MessageBox` as the first viewport (eframe can start with it as the root), then open the main window. Same texts and buttons as the C++ `QMessageBox`. | M (in EL-2) |
| visual: [find-replace](visual/find-replace.md), [readiness](visual/readiness.md), [rundown-versions](visual/rundown-versions.md), [settings](visual/settings.md) "Window chrome" | egui title bar inside the client instead of a system window | O+F | Closed by EL-2 for every dialog at once. | in EL-2 |
| `ui/file-dialogs-do-not-stop-playout` (PR #291) | File dialogs open without blocking; the window ignores input meanwhile | – | No change needed after EL-2: rfd's dialogs are already system windows with the main window as owner (`set_parent`), as `QFileDialog` uses the native dialog on Windows and macOS. On Linux Qt picks its own widget dialog unless a platform theme is set; check against the C++ capture in EL-2 and use the XDG portal (rfd `xdg-portal`) only where Qt does. | S check |

EL-2 size: **XL** (about 4 days: the eframe parent patch 0.5 d, a
`caspar_ui::dialog_window` helper 0.5 d, moving ~25 dialogs 2 d, Windows /
X11 / macOS modality and pictures 1 d). Risk: deferred viewports repaint on
their own; the 50 ms frame watchdog ([ui-thread.md](ui-thread.md)) must cover
them.

## 3. Rich text (no QTextDocument)

Qt shows HTML in tooltips, status messages, `QLabel` rich text and
`QTextBrowser`. Item 328 (PR #313) ported `setMarkdown` to
`caspar_common::markdown`, with block layout checked against Qt. EL-4 extends
it to a **`caspar_common::rich_text`** widget: the subset of Qt's HTML reader
the client actually feeds it (`<b> <i> <u> <br> <p> <font color> <span style>
<a> <img src=data:> <ul>/<ol>/<li> <table>` as Qt 6.4 lays them out), with a
Qt oracle (`QTextDocument::setHtml` → block/fragment dump, like
`oracle/markdown`).

| Id | Difference | Way | Plan | Size |
|---|---|---|---|---|
| `updater/release-notes-shown-plain-text` | Release notes as plain text | W | Closed by PR #313 (Qt-shaped Markdown). Delete the entry when #313 merges. | done in #313 |
| `panel-settings/what-s-new-renders-release-notes` | What's New is a reduced renderer, not `QTextBrowser` | W | `rich_text` view with Qt's `QTextBrowser` metrics (document margin 4, line height rule from release-notes.md). | in EL-4 |
| `panel-rundown/reference-image-hover` | Reference picture tooltip shows picture + plain note, not the C++ HTML | W | Tooltip body drawn by `rich_text` from the C++'s exact HTML (`<img src="data:...">` + note). | in EL-4 |
| `panel-status/reference-picture-hover` | Same for the status panels | W | Same. | in EL-4 |
| `panel-status/status-bar-messages-read-rich-text` | Status messages: block tags and HTML colours not laid out | W | `rich_text` one-line mode. | in EL-4 |
| `panel-ndi/notice-markup` | NDI notices are egui labels | W | Draw `Notice::rich_text()` (already the C++ HTML) with `rich_text`. | in EL-4 |
| `panel-settings/templates-intro-shown-without-bold-markup` (PR #316 fixes) | Templates intro bold | – | Fixed by #316 (`bold_runs`); `rich_text` replaces it later. | done in #316 |

EL-4 size: **L** (2 days with the oracle).

## 4. Scroll bars, tooltips, selection, focus (item 385)

egui's `ScrollArea` draws its own floating bar and has no place for widgets
inside the bar. Item 385 already plans `caspar-widgets` scroll bars,
tooltips, selection and focus drawn from the style sheets. EL-3 is that item
plus the rows here.

| Id | Difference | Way | Plan | Size |
|---|---|---|---|---|
| `panel-action/vertical-scroll-bar-egui-s-wrap` | egui's bar (wrap points already keep Qt's width free) | W | `caspar_widgets::ScrollArea`: Qt-width bar (17 px Flat, 12 px Curve/Light), handle/arrows/hover from the sheet, always reserving its width as `QAbstractScrollArea` does. Built on egui's `ScrollArea` with `scroll_bar_visibility(AlwaysHidden)` plus our painted bar reading/writing `ScrollAreaOutput::state.offset`. | in EL-3 |
| `panel-rundown/go-top-bottom-buttons` | Go to top/bottom sit in the tab bar, not in the ends of the scroll bar | W | The same scroll area takes optional end widgets, drawn inside the bar's ends as `addScrollBarWidget` does, shown only when the C++ shows them. | M in EL-3 |
| `panel-rundown/selection-alternating-row-colours-2` | Selection/alternate colours from egui theme | P | Already painted from the ported sheet in PR #206 ([visual/rundown.md](visual/rundown.md)); the entry is stale there. Delete when #206 merges. | done in #206 |
| visual: [library.md](visual/library.md) "Branch arrows and the tree frame" | ▾/▸ and no bar until hover | W | Tree branch images from the sheet (`branch-closed/open`) and the EL-3 bar. | S in EL-3 |
| `ui/shift-wheel-pages-window-height` | see section 1 | W | In EL-3. | S |

EL-3 size: **L** (item 385 is the home; 2 days for bars + end widgets).

## 5. Widgets that egui draws its own way

Most of these are closed by PR #272 (`caspar-widgets`: Qt `SpinBox`,
`ComboBox`, editable combo, `CheckBox`, button, ≡ in the tab bar). What is
left after #272:

| Id | Difference | Way | Plan | Size |
|---|---|---|---|---|
| visual: inspector / media / library / settings "Spin boxes", "Combo boxes", "Check boxes", "Number boxes", "Row pitch" | egui drag values, ▼, egui ticks | W | Closed by #272 (+ #305 for typing). Update the four visual pages' accepted lists when it merges. | done in #272 |
| visual: inspector / library / sheets / shotbox / trigger-banks / status "Inspector twice", "one header" | Panel title row under the dock tab | W | Closed by #272 (`panel_header` / `in_tab`) and #342. | done in #272/#342 |
| `panel-library/one-header-window` | Library's own header replaced by the dock tab | W | Same; entry rewritten when #272 merges. | done in #272 |
| `panel-inspector/invoke-function-column-text-box-dropdown` | Invoke Function is text box + dropdown | W | `caspar_widgets::editable_combo` from #272. | S after #272 (EL-7) |
| `sheets/sheets-panel` (template field, colour picker, grid) | Template field is a text field + pick list; egui colour picker; egui grid | W | Template field: `editable_combo` (S). Grid: a `QTableWidget`-look table widget with header sections, gridlines and `resizeColumnToContents` (shared with the Inspector invoke/HTTP tables and the Settings server list), M. Colour picker: EL-8. | S + M (EL-7) |
| visual: [inspector.md](visual/inspector.md) "Invoke table", "Key/value cells", "HTTP data table" | Grid of egui widgets, centred cells, table as tall as its rows | W | Same table widget: header, left-aligned cells, fixed 400 px HTTP table. | in EL-7 |
| `widgets/disabled-controls-faded-egui` (PR #272/#305) | Disabled controls faded by opacity | W | `caspar-widgets` draws disabled state itself with `QWidget:disabled` colours instead of `ui.add_enabled` fading (`Ui::disable` sets `fade_out`; our widgets read `ui.is_enabled()` and paint). | M (EL-7) |
| `ui/gradients-egui-widgets-flat` | Curve/Light button and tab gradients are flat in egui-drawn widgets | P | `caspar_widgets::button` and the tab bars paint with `theme::paint_fill` (two-stop mesh) instead of a single `fill`; after #272 almost every button is ours. | M (EL-7) |
| `panel-settings/colour-pickers-egui-s-not-qcolordialog` | egui colour picker, not `QColorDialog` | W | Port `QColorDialog` (Qt 6.4 non-native: basic colours grid, custom colours, hue/sat field, value bar, HSV/RGB/HTML/alpha spin boxes, Pick Screen Color via an OS screen grab) as a dialog in its own viewport (EL-2). Also closes "Look: checkerboard swatches" in visual/settings.md. | L (EL-8) |
| visual: settings "Hotkeys" | Centred narrow key boxes, no "Press shortcut" | W | `KeySequenceEdit` (EL-5). | in EL-5 |
| visual: settings "Servers list", "Server and OSC output dialogs", "Server Config" (tabs, splitter, bold headings), "Disabled rows" | Different layout from the .ui files | W | Not an egui limit: lay them out from the .ui files (icon buttons are in PR #334). The Server Config tabs need `caspar_common::panel_tabs`, the splitter a `caspar_widgets::Splitter` (M). | L (EL-9) |
| visual: media "Presenter View form", "Loudness readout" font | egui drag values; egui monospace instead of Consolas→DejaVu Sans Mono Bold | W | Form after #272. Monospace: bundle the face Qt resolves (Consolas is not redistributable: use the system Consolas on Windows via `system_fonts`, DejaVu Sans Mono Bold elsewhere, as Qt's fallback does). | M (EL-9) |
| visual: find-replace "Look in group has a border" | QGroupBox look | W | `caspar_widgets::GroupBox` from the sheet. | S (EL-9) |
| visual: find-replace "Buttons as wide as their text" | Flat's `min-width: 55px` | W | Theme rule in `caspar_widgets::button` (shotbox already does it). | S (EL-9) |
| visual: simple-mode "Glyphs drawn at 14 px on 16 px buttons" | Qt draws them at full size and clips | P | Draw at Qt's size and clip to the button rect. | S (EL-9) |
| visual: shotbox "label ends in an ellipsis; Qt cuts mid-letter" | Elision | P | Clip at the rect instead of `elide_right` (only where Qt clips). | S (EL-9) |

## 6. Dock, panel heights and the window frame

The C++ main window lays panels out in `QSplitter` columns of `QVBoxLayout`s
with fixed-height side panels and a `PanelResizeHandle`; egui_dock is a
tab-tree with its own splitters, tab bars and a 6 px body margin. PRs #245,
#269, #272, #281 and #342 already reshape egui_dock to look like Qt. What
egui_dock cannot do (fixed heights, handles, Qt's tab widget) is cheaper to
own than to fork.

| Id | Difference | Way | Plan | Size |
|---|---|---|---|---|
| `ui/no-panelresizehandle` | No drag handle under fixed-height side panels | R | EL-10: replace egui_dock with `caspar_ui::layout`: the C++ layout tree (columns, `QVBoxLayout` stacks with fixed heights, `PanelResizeHandle`, `QTabWidget` per panel with corner ≡) drawn by us; drag-to-dock is not a C++ feature, so nothing is lost. `dock::plan` already computes the C++ column plan. | XL (EL-10) |
| `panel-ndi/heights` | Panel height owned by egui_dock | R | Panel asks for `DEFAULT_LIVE_HEIGHT` / `COMPACT_LIVE_HEIGHT` and the layout applies it, as `applyExpandedHeight`. | in EL-10 |
| `panel-inspector/panel-s-move-size-anchor-menu` | Collapsed height applied by the shell | R | Same. | in EL-10 |
| visual: status / library / sheets "Tab bars and the tab body margin" (21 vs 24 px, 6 px margin, accent colour) | egui_dock tab bar | R | Mostly closed by #342/#272 (flat tabs, corner ≡); the remaining tab height and margin come free with EL-10's `QTabWidget` look. If EL-10 is postponed: an F patch to egui_dock for per-tab body margin 0 and tab height (M). | in EL-10 |
| `ui/no-nativeevent-resize-zone` | No 6 px top resize zone on Windows | O | Subclass the window (`SetWindowSubclass` on the HWND from `raw-window-handle`) and answer `WM_NCHITTEST` with `HTTOP` for the top 6 px, as `MainWindow::nativeEvent`. One `unsafe` block, listed in unsafe.md; test on the Windows harness (PR #351). | M (EL-11) |
| `ui/new-window-frame-fitted-work-area` (PR #259) | Rust also fits the frame, Qt only the client size | O | Do as Qt: `constrainToScreen` caps the inner size only. Remove the extra fit (behaviour, no limit). | S (EL-11) |
| `ui/gl-context-across-rdp` (PR #259) | Lost GL context not recreated | – | Open. PR #257 only falls back to wgpu when OpenGL fails at start; a window that started on glow and loses its context mid-show is not recreated or moved to wgpu (docs/software-rendering.md). Windows that started on wgpu recreate their surface. | open |

## 7. Text drawing (items 211 and 386)

[visual/text.md](visual/text.md) measured the egui text options against Qt
and picked the closest. What is left is in epaint's rasteriser and layout.

| Id | Difference | Way | Plan | Size |
|---|---|---|---|---|
| `panel-action/labels-measured-egui-s-fonts-layout`, visual "Text rendering" rows (inspector, media, rundown, status, window-chrome) | Glyph edges and advances differ by up to a pixel; egui advances 0.39 px wider per line (Linux, and Windows at 150 % / 250 %) | F | EL-12a, part 1: epaint patch for **per-face ascent / line height** (Qt: `ascent = round(px × 1.0688)`, `height = ascent + descent` in whole logical pixels at any scale, see text.md), a `FontTweak` addition; upstream PR. | M (EL-12a) |
| ~~visual: "GDI advances" (Windows at 100 %, item 386)~~ | Qt 6.5 at 100 % draws with GDI: every glyph advances a whole pixel (`round(advance × px / 2048)`) and nothing is kerned. egui keeps fractional advances and kerns, so a line differs by up to 10 px (14 px: 300 against 290) and 3 of 16 elisions cut elsewhere ([visual/text.md](visual/text.md#on-windows)) | F | Done in PR #427 (EL-12a, part 2): `epaint::text::whole_pixel` in `third_party/epaint` (marked hunks) rounds every advance to whole pixels and shapes without `kern`; `theme::whole_pixel_advances` turns it on on Windows while high DPI scaling is off. Against the Windows capture: 15 of 16 widths to the pixel (the line with → is 2 px narrower: Qt draws that arrow from a Windows fallback font), 16/16 elisions, which also needed Qt's elision tie rule in epaint's `…` truncation (a start that ends exactly at the width less the ellipsis is cut). Test: `crates/caspar-ui/tests/gdi_text_widths.rs`. Upstream PR as an opt-in option still to offer. | M (EL-12a) |
| visual: "ClearType" (Windows, item 386) | egui has no sub-pixel (LCD) anti-aliasing | F | EL-12b: three-channel coverage glyph atlas in epaint and dual-source blending in the glow and wgpu painters (egui-glow / egui-wgpu shaders). Read the system ClearType setting (`SPI_GETFONTSMOOTHINGTYPE`) as Qt does; grayscale when off. Done in PR #363. Measured in item 386 (PR #356): at 100 % the luminance-only difference (8.16) is nearly the whole difference (8.31), so ClearType's colour is a small part of what is left on Windows; GDI advances (above) come first. | XL (EL-12b, #363) |
| `ui/no-bidi-or-shaping` (PR #305) | No bidi reordering, no Arabic joining, no Indic/Thai shaping | F | EL-13: shape with **parley** (Linebender; HarfRust + ICU4X bidi) and hand the shaped glyph runs to epaint as a `Galley` (epaint accepts pre-laid-out galleys through `Galley` + `Fonts`; the patch adds a "positioned glyph run" layout job). Upstream egui has no shaping yet; offer the patch there. | XL (EL-13) |
| `ui/cursor-steps-characters` (PR #305) | Cursor and Backspace step by char, not grapheme | F | TextEdit cursor by grapheme (`unicode-segmentation`) in the egui fork; part of EL-13 or alone. | M (EL-13) |
| `ui/emoji-sequences-drawn-as-parts` (PR #305) | Emoji one-colour, sequences drawn as parts | F | EL-13 shaping gives the ZWJ/flag ligatures; colour needs COLR/CBDT glyphs in epaint (skrifa's colour outlines painted into the atlas as RGBA). | L in EL-13 |
| `ui/symbols-emoji-come-from-bundled-fonts`, `panel-rundown/fonts`, `panel-status/symbols-drawn-not-typed`, `preview/transport-menu-glyphs-painted` | Symbols drawn or taken from bundled fonts | – | No visible difference left: the original's glyphs, from the faces Qt's fallback would use. PR #320 / #334 put the C++ PNGs where the C++ uses pictures. Check each against the C++ capture in the item 385/386 sweeps; close by deleting the entry or by drawing from the same font Qt falls back to (S each). | S (EL-14) |

## 8. Screens, scale and the desktop

| Id | Difference | Way | Plan | Size |
|---|---|---|---|---|
| `ui/wayland`, `screens/wayland-has-no-answer` | No screen positions on Wayland; window never moved | O | Qt's Wayland plugin reads `xdg_output` logical positions. Read them with `wayland-client` + `wayland-protocols` (`zxdg_output_manager_v1`) in caspar-screens. Moving the window stays impossible for both (compositor rule); only the cap/size logic changes. | M (EL-11) |
| `screens/x11-scale-factor` | Scale from winit's rules, not Qt's | O | Compute the scale as Qt does (`QT_SCALE_FACTOR`, `QT_SCREEN_SCALE_FACTORS`, `Xft.dpi`, physical DPI rule, Qt 6 rounding policy `PassThrough`) and apply it with `ctx.set_zoom_factor` on top of winit's. | M (EL-11) |
| ~~`ui/no-drag-between-clients` (PR #343)~~ | ~~Rows cannot be dragged between the C++ and Rust clients~~ Closed for Windows and Linux X11 by PR #371 (crate caspar-dnd); macOS and Wayland stay open as `ui/no-drag-between-programs-macos-wayland` | O | winit has no drag source and accepts only files. EL-14b: OS drag-and-drop for the two mime types: OLE `DoDragDrop` / `IDropTarget` on Windows, XDND on X11 (x11rb), `NSDraggingSession` on macOS, Wayland `wl_data_device`. Big for a rare use; offer to nick as low priority. | XL (EL-14b) |
| `preview/scroll-bars-hidden-style-sheet` | Scroll bars hidden by CSS; wry has no `ShowScrollBars` | – | No visible difference (oracle/template_view/compare.sh shows none). Rewrite the entry as "same result" or delete. | S (EL-14) |
| `panel-ndi/frames-flight-while-tile-resized` | Frames arriving during a resize are stretched textures | P | Scale the texture with the C++'s `Qt::SmoothTransformation`-equivalent (fast_image_resize) on the receiver thread until the resized frame arrives. Rarely visible. | M (EL-14) |

## 9. Already the same as Qt (only the wording names egui)

These need no work. They are listed so nobody looks for them again; their
DIFFERENCES wording can be tightened in the next pass.

| Id | Why it is not a difference to close |
|---|---|
| `ui/egui-s-ctrl-zoom-off` | Switches off an egui feature Qt never had. |
| `ui/os-light-dark-setting-does-not` | Pins egui to the theme, as Qt's stylesheet does. |
| `ui/text-blended-linearly` | Chosen to match Qt's raster engine. |
| `ui/no-wheelguard` | PR #305 ports `WheelGuard` (`SpinBox::wheel_needs_focus`); delete when it merges. |
| `ui/sheet-cache-bypass-greyed-from-setting` | No visible difference (an open menu is redrawn every frame either way). |
| `panel-inspector/undo-finds-field-probes-not-event`, `panel-inspector/rundown-keeps-undo-capture-not-watcher` | Internal wiring; the undo steps match the C++ (undo oracle, PR #337). |
| `panel-rundown/original-s-markers-...`, `ui/item-timers-run-window-s-thread`, `ui/hidden-window-keeps-playing` | Same result as the C++ (timeline oracle). |
| `panel-settings/osc-input-ports-stream-port-repository` | Same value written; focus stays in the field after Enter in Qt, which `caspar_widgets` fields can copy in EL-7 (S). |
| `updater/about-txt-names-ui-toolkit-version`, `ui/bug-report-s-about-txt-reads`, `panel-settings/about-says-based-egui-where-original` | Honest facts about this build (a bug report must say which client sent it), like the " - RUST" title nick chose. Ask nick only if he wants them to read "Qt". |

Not egui at all (language or library limits, kept): lone UTF-16 surrogates
(`common/lone-utf-16-surrogate-json-reads`, `common/half-surrogate-pair-becomes-u-fffd`,
`settings/json-parsing`, `ops/cut-surrogate-pairs`), `osc/monitor-batch-interval-0-or-less`,
`settings/null-empty-strings`, `settings/null-byte-arrays-inside-variant`,
`common/reference-images-encoded-image-crate-not`. See
[differences-triage-engine](../crates) (PR #311).

## Work items for the main thread

In order of value per hour. S/M items first; the XL items need nick's nod on
the approach because they fork or replace a toolkit part.

| Item | Title | Closes | Size | Waits for |
|---|---|---|---|---|
| EL-7 | caspar-widgets follow-ups: editable combo in Invoke and Sheets, Qt table widget, disabled colours, gradient buttons | 7 rows | L (1.5 d) | #272 |
| EL-5 | Keys without the fork: multi-line field focus, X11 Emacs keys, `KeySequenceEdit` | 4 rows | M (4 h) | #348 |
| EL-9 | Dialog layouts from the .ui files: Settings servers/Server/OSC/Server Config, Presenter, GroupBox, Flat min width, clipping | 8 visual rows | L (2 d) | #272, #334 |
| EL-11 | Window/OS calls: Windows top resize zone, Qt window fitting, Wayland xdg_output, Qt scale factor | 5 rows | L (1 d) | #259, #351 for pictures |
| EL-14 | Small leftovers: symbol glyph checks, preview scroll-bar entry, NDI resize frames | 7 rows | M (4 h) | – |
| EL-1 | egui-winit fork: key location and layout text (+ upstream PR) | 5 rows | L (1.5 d) | – |
| EL-6 | egui fork: separate drag distance (+ upstream PR) | 1 row | M | EL-1 (same fork setup) |
| EL-4 | `caspar_common::rich_text` (Qt HTML subset + oracle) | 5 rows | L (2 d) | #313 |
| EL-3 | Qt scroll bars with end widgets (item 385) | 4 rows | L (2 d) | #272 |
| EL-12a | epaint: Qt line height; ~~GDI whole-pixel advances on Windows at 100 %~~ (PR #427) (+ upstream) | text rows | L (1.5 d) | item 386 measured it (PR #356) |
| EL-2 | Dialogs as real modal system windows (deferred viewports + owner patch) | 10 rows | XL (4 d) | – |
| EL-8 | `QColorDialog` port | 2 rows | L (1.5 d) | EL-2 |
| EL-10 | Own Qt-style layout instead of egui_dock | 5 rows | XL (5 d) | #342, #281 |
| EL-13 | Text shaping, bidi, grapheme cursor, colour emoji via parley | 3 rows | XL (1-2 wk) | EL-12a |
| EL-12b | ClearType sub-pixel text on Windows | Windows text | XL (1 wk) | #351, item 386 |
| ~~EL-14b~~ | ~~OS drag and drop between clients~~ Windows + X11 done in PR #371; macOS, Wayland left | 1 row | XL (1 wk) | nick approved |

Small fixes done in item 384 itself: none landed. Every S-sized row
depends on an open PR (#272, #305, #343, #348) that changes the same code;
they are in EL-5, EL-7 and EL-14 to do right after those merge.

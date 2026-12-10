# caspar-panel-ndi: deliberate differences

Port of `src/Widgets/NdiPanelWidget.{h,cpp,ui}` and `src/Widgets/NdiViewerWidget.{h,cpp}`.
Everything else (config rows and their values, grid rules, the saved JSON, the
overlay texts and timings, the menus and their order, the notices' wording and
colours, when NDI starts) follows the C++.

- **Frames in flight while a tile is resized.** The C++ rescales a frame that
  does not fit the label with `QPixmap::scaled(..., scalingMode_)`. The port
  draws the frame as a texture fitted to the tile (aspect kept, same size as
  `QSize::scaled(KeepAspectRatio)`), sampled linearly for Smooth and nearest for
  Fast. The receiver still scales every later frame to the tile on its own
  thread, as in the C++, so this only touches the first frames and the one
  arriving during a resize. <!-- difference: panel-ndi/frames-flight-while-tile-resized -->
- **Layout entries of the ≡ menu.** `PanelHelper::addMoveActions` (Size Mode,
  Anchor, Move, Span) is shared by every panel and belongs to the shell. The
  panel draws whatever the shell passes as `layout_entries` at the top of its
  menu, with a separator, where the C++ puts them. <!-- difference: panel-ndi/layout-entries-menu -->
- **Heights.** The C++ fixes the panel's height (`Panel::DEFAULT_LIVE_HEIGHT`,
  `COMPACT_LIVE_HEIGHT` when collapsed, `applyExpandedHeight`). In egui_dock the
  layout owns heights; a collapsed panel stops drawing its grid, and a spanned
  panel still asks the shell to rebuild the layout as the C++ does. <!-- difference: panel-ndi/heights -->
- **Notice markup.** The safe-start and runtime-missing notices are the C++'s
  rich-text labels drawn as egui labels: the bold title, a blank line, the body
  and (runtime missing) the `#6af` link to https://ndi.video/for-developers/ndi-sdk/.
  `Notice::rich_text()` returns the C++'s exact HTML and is tested against it. <!-- difference: panel-ndi/notice-markup -->

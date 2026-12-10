# Deliberate differences from the original Library

Each was checked against the original source (`src/Widgets/Library`,
`src/Widgets/PresetDialog`); where the oracle covers it, the case is listed in
`tests/golden/library.divergent`.

- **Drag payloads keep `%N` in names.** The original builds the
  `application/library-item` text with chained `QString::arg`, so a clip named
  `50%2 off.mov` was dragged as `501 off` with the columns after it shifted.
  The port writes each column as it is. <!-- difference: panel-library/drag-payloads-keep-n-names -->
- **The sort control is shown.** `LibraryWidget::buildSortControl` looks for a
  `QGridLayout` after the constructor has already replaced it with a
  `QVBoxLayout`, so it returns early and the combo box never appears, although
  the stored `LibrarySortBy` is still applied. The port shows it in the filter
  row, as the code's own comments intend. <!-- difference: panel-library/sort-control-shown -->
- **A malformed drag payload is refused** instead of indexing past the end
  (`dataSplit.at(7)`), which crashes the original. <!-- difference: panel-library/malformed-drag-payload-refused -->
- **A device filter name the device manager no longer knows is skipped**
  instead of dereferencing a null model in `getDeviceFilter`. <!-- difference: panel-library/device-filter-name-device-manager-no -->
- **A preset drag with nothing selected does nothing** instead of
  `selectedItems().at(0)` on an empty list. <!-- difference: panel-library/preset-drag-nothing-selected-does-nothing -->
- **A big Library is read on another thread.** From 5,000 clips on, the
  media lists' database read, sort and rows are made off the window's thread
  and shown when ready (the old rows stay until then); the original read
  them on the GUI thread on every Library change, which with 50,000 clips
  took about 0.6 s a time. The rows and their order are the same. The size
  is what the last read found (counted after a filtered one), so the first
  refresh after a library grows past 5,000 clips is still read on the
  window's thread, and the ones after it are not.
  <!-- difference: panel-library/big-library-read-on-another-thread -->

Kept on purpose, although odd:

- The filter applies on Enter only; clearing the box with its clear button does
  not refresh the lists until Enter. <!-- difference: panel-library/filter-applies-enter-only-clearing-box -->
- When any server is removed, the device filter is rebuilt with "All" and every
  server checked and its text cleared; a newly connected server joins unchecked. <!-- difference: panel-library/when-any-server-removed-device-filter -->
- A click on a Tools category selects it for the Inspector (an empty item)
  before the selection is cleared, and a double click on one adds an item with
  no type, as the original does; the rundown ignores it. <!-- difference: panel-library/click-tools-category-selects-inspector-empty -->
- The OGraf walk's rules are `caspar_common::ograf_library` and
  `ograf_manifest` (no copy here). Their depth and count limits are `i32`, as
  in the original, and are compared against the walk's counters widened to
  `i64`; a manifest name is trimmed with Qt's `trimmed` (Unicode spaces too). <!-- difference: panel-library/ograf-walk-s-rules-caspar-common -->

## Visual parity (item 183)

Checked against Qt renders of the original in `docs/visual/library.md`.

- **One header in the window.** The panel draws `tabWidgetLibrary`'s own
  tab bar ("Library" tab, ≡ corner button) as the original does, and the
  shell gives it a bare box with no dock tab over it (item 418). A host that
  shows the title itself can turn the bar off (`set_own_header(false)`) and
  draw `menu_button` instead; the original has no such switch. <!-- difference: panel-library/one-header-window -->
- **Light's Tools category rows** use the theme's text colour. The original
  sets them white in `LibraryWidget.ui` while Light's
  `QTreeView::item:has-children` paints them white, so its "Library" and
  "Mixer" labels cannot be read. <!-- difference: panel-library/light-s-tools-category-rows -->
- **Icons** are the original's `*Small.png` files, embedded (`icons.rs`). <!-- difference: panel-library/icons -->

## Large fonts (item 121)

- **Fixed sizes grow with the font size setting.** Tree rows (17 px tools,
  19 px media), tool box headers (24 px), the header and CH/L rows and the CH/L spin boxes
  (45x22, 50x22) keep the original's sizes at the 12 px default and grow
  with the text above it (`caspar_common::text_fit`), so rows do not overlap
  at large font sizes. <!-- difference: panel-library/fixed-sizes-grow-font-size-setting -->

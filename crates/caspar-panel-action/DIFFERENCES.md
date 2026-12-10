# caspar-panel-action: differences from the original

The original `ActionWidget` is a placeholder: `setupUi` and a commented-out
block of 13 sample tiles. `MainWindow` hides it at start
(`widgetAction->setVisible(false)`) and nothing shows it again.
`AddActionItemEvent` is declared and built but never posted or handled.
The port is the same placeholder, checked against Qt by
`oracle/panel_action/build.sh` (tile sizes, every wrap point for widths
150-520 px, colours and the tab size, in all three themes).

Differences:

- `ActionList::handle(&AddActionItemEvent)` adds a tile. The original has no
  handler. Nothing calls it unless the shell wires it, so behaviour is the
  same. <!-- difference: panel-action/actionlist-handle-addactionitemevent-adds-tile-original -->
- Labels are measured with egui's fonts. The layout rules are Qt's, but a
  label's width can differ by a pixel or so from Open Sans under Qt, which can
  move a wrap point for labels wider than the 64 px minimum tile. <!-- difference: panel-action/labels-measured-egui-s-fonts-layout -->
- Up/Down move to the tile in the row above/below whose centre is nearest.
  Qt's `QListView::moveCursor` uses a rectangle hit-test; the result is the
  same for equal-width tiles but was not checked by the oracle for uneven ones. <!-- difference: panel-action/up-down-move-tile-row-above -->
- The vertical scroll bar is egui's. The wrap points still keep the theme's
  Qt scroll-bar width free (17 px Flat, 12 px Curve/Light), as Qt does, so
  tiles wrap where they did in the original. <!-- difference: panel-action/vertical-scroll-bar-egui-s-wrap -->

Stand-in to move at merge: `event::AddActionItemEvent` belongs in
`caspar-core`'s `events` module, which now has it
(`Event::AddActionItemEvent`); this crate's own copy, which caspar-ui's
`host/action.rs` uses, is still to be dropped.

# Drag and drop, seen and felt (work item 403)

What a drag looks like and how it behaves in the C++ client, and where the
Rust client does the same. The Qt facts are from qtbase 6.4.2 (the Qt the
oracles build against); the code is `caspar_common::drag_look`.

| | C++ client (Qt 6.4) | Rust client |
| --- | --- | --- |
| When a press becomes a drag | Manhattan distance >= `startDragDistance()` (10 on Windows, 10 on X11 at <= 100 dpi) from the press in `RundownTreeBaseWidget`, the Library trees and Shotbox rows; > 10 for a `QTabBar` tab. A press held still is never a drag. | `drag_look::drag_started` / `tab_drag_started` on rundown rows, Library rows, Shotbox rows and rundown tabs (egui's own rule is 6 px, or 0.8 s held). A press that moves less, or is held still for any time, is a click when let go, as in Qt (`pointer::Habits::apply`: 10 px, no time limit). |
| What follows the cursor: rundown rows, Library items, presets, stored data | Nothing but the drag cursor: these `QDrag`s set no pixmap. X11 shows an empty shaped window; Windows uses the plain drag cursors (`QWindowsOleDropSource::createCursors`). | Nothing. The Library's "N items" label is gone. |
| What follows the cursor: a Shotbox row | The row (`frame->grab()`), top left 10 px right of and below the cursor (Qt's default hot spot -10, -10). | The row's own shapes copied above everything at the same place (`drag_look::show_picture`). |
| What follows the cursor: a rundown tab dragged out of its bar in split view | The tab (`tabBar->grab(tabRect)`) centred on the cursor. | The tab and its close button, centred on the cursor. |
| Drop line in the rundown | 2 px, rgb(45, 140, 255), full viewport width, at the row's top or last pixel by `DropRules::indicatorY`; past the end on the last row's last pixel; none in an empty rundown (the drop is still taken). Worked out in `dragMoveEvent` only: while the tree auto-scrolls under a still cursor the line stays on the same screen pixel. | The same, including the line staying put while the tree scrolls. |
| Stored data over the selected template row | No sign; the drag cursor says yes. | No sign (the old outline is gone). |
| Auto-scroll near a list edge | `QAbstractItemView`: a drag move inside the 16 px margin restarts a 50 ms timer and the step; each tick scrolls 1, 2, 3 ... px. The rundown tree takes drags without entering `DraggingState`, so the tick reads the cursor where the last move left it *in the content*: held still at the edge it scrolls about 21 px and stops, and the next mouse move scrolls again; a mouse that keeps moving faster than every 50 ms does not scroll. Locked rundowns and a single picture file do not scroll. | `drag_look::AutoScroll`, checked against Qt by `oracle/drag_look` (`tests/golden/drag_autoscroll.golden`), driven by the rundown panel. |
| Auto-expand of a group under a hovered drag | None (`autoExpandDelay` is -1). | None. |
| Esc | Ends the drag with any modifiers held. | `drag_look::cancel_on_escape` at the start of every frame (egui ends one on a bare Esc only). |
| Ctrl | At the start of a rundown row drag it makes the drop a linked clone (`application/rundown-clone`). Pressed later it changes nothing: every content drag is `CopyAction` only. | The same (`linked_clone` is read when the drag starts). |
| Cursors | Qt's drag cursors (copy, move, forbidden). | PR #362 (`caspar_common::cursor`, native cursors). |
| Dropping onto other programs | `QDrag` goes through the window system: rundown and Library rows reach another C++ client. | PR #371 (`caspar-dnd`, X11 and Windows). |

| Tabs dragged along their bar | `QTabBar::setMovable(true)`: the press selects the tab; past more than 10 px it slides with the cursor (clipped to the bar), changes places live once it is more than half the next tab along, and the tab it passes slides over in 250 ms; let go, it slides home over `min(250, offset * 250 / width)` ms. In split view, leaving the bar (only as wide as its tabs; the ≡ button is a corner widget) ends the slide and starts the tab drag to the other pane. | `drag_look::TabSlide` in the rundown tab bar (`slide_tabs`): the same, moving the drawn shapes. |
| Settings layout editor lists | `QAbstractItemView::startDrag`: the item stays in its list; a picture of it drawn selected follows the cursor at the offset it was grabbed. No colour change over the list. | `drag_look::list_drag_source`; the lists no longer light up under a drag. |

Still different: the layout editor's lists show no drop line (`QListWidget`
draws Qt's 1 px indicator above or below the item, by halves) and drop on
an item's place rather than by halves; the editor itself is laid out
differently from the C++ `QListWidget` strip, which is the Settings visual
work.

# Library, drag and drop, and presets in the window (item 164)

Re-audit of the Library area against the C++ client at `inkvolcano/casparcg-client`
main (`src/Widgets/Library/*`, `src/Core/LibraryManager.cpp`,
`src/Core/ThumbnailWorker.cpp`, `src/Widgets/Library/DeviceFilterWidget.cpp`,
`RundownTreeWidget::insertRundownItem`, `insertPresetItem`, `saveAsPreset`,
`RundownTreeBaseWidget::dropMimeData`, `RundownTemplateWidget::dropEvent`,
`MainWindow` File and Library menus), checked in the window
(`caspar-ui`: `hosted.rs`, `app.rs`, `rundown_vm.rs`, `host/*`).

Status: **same** = the window does what the C++ client does; **fixed here** =
it did not, and this PR makes it; **handed on** = larger work listed at the end;
**difference** = deliberate, listed in a DIFFERENCES.md.

## Refresh

| Behaviour | C++ | Window | Status | Checked by |
|---|---|---|---|---|
| Library > Refresh Library (Ctrl+R) | `RefreshLibraryEvent()` (delay 0); `LibraryManager::refresh` after the delay; the media info cache forgets | `RefreshLibraryEvent::new(0)` on the bus; the ops host forgets the media info cache; without a database the mock Library reloads | same | `host/commands.rs` tests |
| Refresh: what it asks each server | `refreshServerVersion`, `refreshChannels`, `refreshMedia`, `refreshTemplate`, `refreshData`, `refreshThumbnail` on each connected, non-shadow server; nothing without servers | `caspar_core::library_manager::refresh`, same order and filters | same | caspar-core `library_manager` tests |
| Status bar on refresh | "Refreshing library..." | same text, through `StatusbarEvent` | same | caspar-core tests, status bar host |
| Auto refresh | `AutoRefreshLibraryEvent(AutoRefreshLibrary == "true", RefreshLibraryInterval * 1000)` at start; the timer interval re-read after each refresh | same in `LibraryManager::initialize` / `auto_refresh_library`; Settings fires the event on change | same | caspar-core tests, `settings_host.rs` |
| Refresh on connect | `connectionStateChanged`: the six refreshes for that server only, not for a shadow server | same | same | caspar-core tests |
| Server removed | `MediaChanged`, `TemplateChanged`, `DataChanged` fired; the device filter is rebuilt | same | same | caspar-core tests, `bridge::deliver_device` |
| List merge | by name; deletes, inserts, size/date detail rows only when changed; `MediaChangedEvent` only when something changed | same | same | caspar-core tests |

## Thumbnails

| Behaviour | C++ | Window | Status |
|---|---|---|---|
| Which to fetch | name + timestamp + size not already stored; nothing new means no worker and no `MediaChangedEvent` | same (`thumbnail_worker.rs`) | same |
| Stored only with the setting | `StoreThumbnailsInDatabase == "true"` | same | same |
| Pace | first request after the wait, the next on the answer or after the gap; removed and shadow servers dropped, not retried | same | same |
| Status bar | "Retrieving thumbnail NAME..." | same | same |
| Shown in the Library | not shown: the trees carry the thumbnail id in a hidden column only | the same hidden column | same |

## Filters and search

| Behaviour | C++ | Window | Status |
|---|---|---|---|
| Filter box | applies on Enter (`filterLibrary`): orange border while not empty, `LibraryFilterChangedEvent`, then the four lists re-read | same | same (the box's clear button does not refresh until Enter: kept, caspar-panel-library DIFFERENCES.md) |
| `LibraryFilterChangedEvent` reaches the Inspector | `InspectorTemplateWidget` / target boxes filter by it | was fired on the bus with no listener in the window | **fixed here**: `HostedPanels::library_requests` hands it to `InspectorHosting::library_filter_changed` |
| Presets and the filter | filtered by name, never by server | same | same |
| Device filter | "All" plus each connected non-shadow server (unchecked); picking a server unchecks All; none left checks All; orange while filtered; the four lists re-read | same (`device_filter.rs`) | same |
| Device filter after a server is removed | rebuilt: All and every server checked, text cleared | same | same (kept: DIFFERENCES.md) |
| Sort | combo never shown (a layout bug), `LibrarySortBy` still applied | shown | difference (DIFFERENCES.md) |
| Drop frame notation | `UseDropFrameNotation`: the last `:` of a timecode becomes `.` | same | same |
| Counts in the page titles | `Audio (n)`, `Images (n)`, `Videos (n)`, `Templates (n)`, `Stored Data (n)`, `Presets (n)` | same | same |
| Repository rundown | every tree disabled; no menus, double clicks or drags | same (`on_repository_rundown` from the bus) | same |

## Adding from the Library without dragging

| Gesture | C++ | Window before | Status |
|---|---|---|---|
| Double click on Tools, Audio, Images, Templates, Videos; context menu "Add item", "Add image" | `AddRudnownItemEvent(model)`; the active tab's `insertRundownItem`: new row below the current one (end without one), Library's CH/L, one "Add Item" undo step; a gateway type adds entrance and first exit | fired on the bus, nothing answered: **nothing happened** | **fixed here**: `CoreRundownVm::add_library_item` |
| Images > "Add as image scroller" | the same with type `IMAGESCROLLER` | same gap | **fixed here** |
| Double click / "Add item" on a preset | `AddPresetItemEvent(xml)`; `insertPresetItem`: pasted below the current row as one undo step (clone links cleared), then `selectItemBelow` | same gap | **fixed here**: `CoreRundownVm::add_preset` |
| Double click / "Add stored data" on Stored Data | `AddTemplateDataEvent(name, true)`; the Inspector's template data becomes one `f0` row with stored data on, for a selected template row | same gap | **fixed here**: `InspectorHosting::add_template_data` |
| Selecting a row | `LibraryItemSelectedEvent` (not for Stored Data; Presets enable File > Export Preset... instead) | same; Inspector and Preview listen | same |

## Drag into the rundown, per tree

| Tree | C++ | Window | Status |
|---|---|---|---|
| Tools, Audio, Images, Templates, Videos | `application/library-item`, every selected row; `dropMimeData` aims at the row half, makes rows at the drop on the Library's CH/L, one "Drag & Drop" step | `drag_drop::drop_library_items` | same, except several rows dropped on an upper half keep their order (difference, caspar-ui DIFFERENCES.md) |
| Presets | `<treeWidgetPreset>`, the first selected preset; `presetItemDropped` pastes it where the cursor aimed and moves the selection down | was "Dropping presets: waits..." | **fixed here**: `drag_drop::drop_preset` from the window's rundown |
| Stored Data on a selected template row | `application/library-dataitem`; `RundownTemplateWidget::dropEvent` fires `AddTemplateDataEvent(name, true)` | was "Stored data on a template row: waits..." | **fixed here**: the rundown hands it to the Inspector |
| Stored Data on the Inspector's template data table | `TemplateDataTreeBaseWidget::dropMimeData` fires `AddTemplateDataEvent` | the Inspector's table takes no Library drop | handed on (1) |
| Rows of a locked Library (repository rundown) | no drag | no drag | same |

## Presets

| Entry | C++ | Window before | Status |
|---|---|---|---|
| File > Import Preset... | open dialog "Import Preset", home folder, "Preset (*.xml)"; a non-empty file becomes a preset named by `QFileInfo::baseName`; `PresetChangedEvent` | "ImportPreset: waits for the part of the client that does it" | **fixed here**: `host/presets.rs` |
| File > Export Preset... | only with a preset selected (menu follows `ExportPresetMenuEvent`); save dialog "Export Preset" starting on the preset's name; the XML written as is | "waits" | **fixed here**; the native dialog now starts on a file name when given one instead of a folder |
| File > Save as Preset... and the rundown's "Save as Preset..." | `copySelectedItems` (the XML also goes on the clipboard), Save Preset dialog, `insertPreset`, `PresetChangedEvent`; the menu follows the selection | "waits" | **fixed here**; rows are written as the window's file writes them, so rows read from a file or a preset keep everything they carried |
| Presets: Delete key and context menu "Delete" | `deletePreset` for each selected, `PresetChangedEvent` | same | same |
| Preset rows saved after insertion | full properties | a preset's rows are remembered as read (`OneRundown::absorb_pasted`), like rows opened from a file | **fixed here** |

## Mark used / unused

| Entry | C++ | Window | Status |
|---|---|---|---|
| Rundown > Mark > As Used / As Unused / All as Used / All as Unused | `MarkItemAsUsedEvent` etc.; the active tab's `setUsed` / `setAllUsed` | `RundownCommand::MarkAsUsed` ... on the hosted rundown | same (`host/commands.rs` tests) |
| Rundown context menu Mark | the same, on that tab | `ContextCommand::MarkAsUsed` ... | same |
| Settings "Mark used items" | rows played are marked | `MarkUsedItems` read by the on-air host | same (item 160 covers playout) |

## Handed on to the main thread

1. **Stored data dropped on the Inspector's template data table.** The
   Inspector's table (`caspar-panel-inspector` template section) accepts no
   `application/library-dataitem` drop; the C++ `TemplateDataTreeBaseWidget`
   does. Small, but in the Inspector crate (item 161's area).
2. **The rundown's own Add menu.** `ContextCommand::AddItem(type)` inserts a
   row labelled with the type name, without the Library's CH/L and without a
   gateway pair. The C++ menu fires `fireAddRudnownItemEvent(type)`
   (`NEW_ITEM_LABELS` labels, then `insertRundownItem`). The fix is to route it
   through `CoreRundownVm::add_library_item` with
   `caspar_core::event_manager::NEW_ITEM_LABELS`; it belongs with the rundown
   menu audit, so it is not changed here.
3. **Presets and the tabs workspace.** Once the window hosts
   `caspar_rundown_tabs::Workspace`, `AddPresetItemEvent` and
   `AddRundownItemEvent` must go to the active tab only (the C++ checks
   `active`), and `HostedPanels::library_requests` should hand them to the
   workspace instead of the one rundown.
4. **A preset group that cannot land.** When a paste skips a group (a group
   dropped inside a group), the window cannot pair the landed rows with the
   preset's rows and saves those rows with their type's defaults. This goes
   away when the rundown holds the real commands.

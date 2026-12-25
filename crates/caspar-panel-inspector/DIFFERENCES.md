# Deliberate differences from the original Inspector

Checked against `src/Widgets/Inspector`, `src/Widgets/InspectorUndo.*`,
`src/Widgets/SimpleInspectorWidget.*`, `src/Widgets/DialogPosition.*` and
`src/Widgets/KeyValueDialog.*`. Nothing the Inspector does reaches a wire or a
file of its own (it writes item properties through the host), so there is no
oracle; the number and text rules are unit-tested against the Qt behaviour
they copy.

## Fixed

- **Out-of-range channel lookups are guarded.** The original indexes
  `getChannelFormats().split(",")` with the item's channel, which crashes for a
  channel past the server's list; the port treats it as no format. <!-- difference: panel-inspector/out-range-channel-lookups-guarded -->
- **`deviceChanged` no longer leaves signals blocked** after its early return
  for an unknown server, which left the section dead until reselection. <!-- difference: panel-inspector/devicechanged-no-longer-leaves-signals-blocked -->
- **The dead `reset*` slots are not ported.** They are wired to
  `linkActivated` on labels that hold plain text, so they never run. <!-- difference: panel-inspector/dead-reset-slots-not-ported (no test: nothing was ported, so nothing runs) -->
- **The template's expected-result box** keeps a QMap's rule (with a key in
  the table twice, the later row answers), but `%N` in field names or values is
  not substituted again (the project-wide `QString::arg` rule). <!-- difference: panel-inspector/template-s-expected-result-box -->

- **Light's white section titles can be read.** The C++ colours 22 header
  titles white: the five `InspectorWidget.cpp` adds (Simple Mode, Template
  Settings, Embedded Transform, Shell Command, NDI Input, by `setForeground`)
  and the 17 `InspectorWidget.ui` items with a white `SolidPattern`
  foreground (Channel Snapshot, Clear Output, Group, Solid Color, OSC Output,
  Playout Command, Fade Out, Free Transform, Rotation, Anchor Point, Crop,
  HTTP GET/POST Request, HTML Page, Route Channel, Route Video Layer,
  Gateway). Light's `QTreeView::item:has-children` paints every header bar
  white, so those titles vanish in the C++ Light theme (once its style sheets
  are in the build, known issue 54). The port draws them in the tree's text
  colour where the bar is light; the other headers, and Flat and Curve, look
  as in the C++. <!-- difference: panel-inspector/light-white-header-titles-readable -->

- **Selecting a Crop row never writes it.** The original's
  `blockAllSignals` leaves the Left spin box unblocked and `setPositionValues`
  truncates, so selecting a Crop row whose Left was read back from a file or
  an undo snapshot stores one pixel less (C++ known issue 105). <!-- difference: panel-inspector/crop-selection-never-writes-left -->

## Redesigned (nick, 2026-12-21)

- **Embedded Transform has a layout of its own.** The original is one grid
  with the numbers of all parts always there. The port groups the parts
  (Position, Picture, Sound, Going on air), shows the numbers of a part only
  once it is ticked, draws where the item will be on the screen
  (`TransformData::outline`, the server's own sum), puts a part back to where
  it changes nothing with the arrow behind it, and says beside the section's
  title how many parts are set. Bright. and Saturat. are written out. The
  ranges, steps and what is saved are the original's. <!-- difference: panel-inspector/embedded-transform-layout -->
- **A part starts from its defaults on every item.** The original's fields
  keep the numbers of the item selected before, and ticking a part saves
  them into this one. <!-- difference: panel-inspector/embedded-transform-defaults-on-each-item -->
- **Ticking a part leaves the picture where it is.** The server puts the
  anchor point at the fill's position, so with Fill set, ticking Rotation or
  Anchor in the original throws the picture up and to the left; the port moves
  Fill's X and Y along. A new entrance gets 25 frames (the original's 0 sends
  nothing), and one of rotation ticks Anchor, as Rotation does. <!-- difference: panel-inspector/embedded-transform-ticking-keeps-the-picture -->
- **What the section has no fields for is named.** Perspective, levels, blend
  mode and keyer can only come from the rundown file; the original plays them
  without showing them anywhere. <!-- difference: panel-inspector/embedded-transform-names-other-parts -->

## Different because of the toolkit

- **Undo finds the field by probes, not an event filter.** Every input the
  panel draws reports its presses and keys through `undo::probe`; the panel
  hands them to `InspectorUndo`. Presses outside the Inspector are never seen,
  which is the original's rule that a popup or dialog opened from a field still
  belongs to that field. <!-- difference: panel-inspector/undo-finds-field-probes-not-event -->
- **The rundown keeps the undo capture, not the watcher.** `serializeTree()`
  text is replaced by `UndoTarget::begin_capture` / `commit_capture`, which the
  shell backs with caspar-rundown's own edit capture
  (`Rundown::begin_edit_capture` / `commit_edit_capture_as`). A rundown
  operation started mid-edit records the edit first, as `s_beforeUndoStep` does.
  The shell hands the watcher the field events reported before each write, so a
  new field's capture is taken before its first change (egui reports an input
  in the same frame that changes the value). <!-- difference: panel-inspector/rundown-keeps-undo-capture-not-watcher -->
- **Properties are read by name.** The C++ widgets call the command's getters
  and setters directly; here a section asks for `"transitionDuration"` and
  `command_props` (generated from caspar-commands by
  `tools/gen-inspector-props.py`) maps it onto `Command`. Two getters were
  renamed in Rust and answer to the C++ names: `"loop"` (`looping()`) and the
  OSC output's `"type"` (`osc_type()`). <!-- difference: panel-inspector/properties-read-name -->
- **Keypad Enter does not accept the key/value dialog.** The original's event
  filter on the value box accepts on keypad Enter; egui reports one Enter for
  both keys, so Enter in the value box starts a new line, as Return did. OK
  (or Alt+O) accepts. <!-- difference: panel-inspector/keypad-enter-does-not-accept-key -->
- **The invoke Function column is a text box with a dropdown arrow** listing
  the discovered functions; egui has no editable combo box. <!-- difference: panel-inspector/invoke-function-column-text-box-dropdown -->
- **Simple Inspector values are edited inline in the Value column** and the key
  by double click; the original's tree did both on a double click (inline
  editor and the dialog at once). <!-- difference: panel-inspector/simple-inspector-values-edited-inline-value (no test: which egui widget edits the value; drawing only) -->
- **The template table does not reorder by drag.** Neither does the original:
  its rows drag out under `<treeWidgetTemplateData>`, which its own drop handler
  refuses. The HTTP tables do reorder, as in the original. <!-- difference: panel-inspector/template-table-does-not-reorder-drag -->
- **Server lists come from the host** (`ListKind::Device`) instead of a
  `DeviceManager` singleton, and every other database or singleton read goes
  through `InspectorHost`. <!-- difference: panel-inspector/server-lists-come-from-host -->
- **Metadata notes hide when nothing is selected** rather than keeping the last
  item's text greyed out. <!-- difference: panel-inspector/metadata-notes-hide-when-nothing-selected -->
- **The collapsed height is the shell's to apply.** The C++ panel sets its
  own height when it collapses. <!-- difference: panel-inspector/panel-s-move-size-anchor-menu -->
- The hidden Flash layer row of the template section is not drawn. <!-- difference: panel-inspector/hidden-flash-layer-row-template-section -->

## Kept on purpose, although odd

- SolidColor and FadeToBlack never load "Use auto" on selection. <!-- difference: panel-inspector/solidcolor-fadetoblack-never-load-use-auto -->
- A pasted HTTP or template row is not written to the item until the current
  row changes. <!-- difference: panel-inspector/pasted-http-or-template-row-not -->
- A resolution of 0 writes `inf` into the width/height ratios. <!-- difference: panel-inspector/resolution-0-writes-inf-into-width -->
- A new invoke row (+) is not written to the item until a row's text changes. <!-- difference: panel-inspector/new-invoke-row-not-written-item -->
- The Simple Inspector appends a new key at the end; the full inspector puts it
  after the current row. <!-- difference: panel-inspector/simple-inspector-appends-new-key-end -->
- The template section's Import Fields reports "Imported N fields" counting
  every parsed pair, duplicates included. <!-- difference: panel-inspector/template-section-s-import-fields-reports -->
- A spin box is two fields to the undo watcher, as Qt's event filter sees it:
  a press in its text lands on the line edit, the arrows and every key on the
  box (the line edit's focus proxy). So clicking into a spin box ends the
  gesture its keys began, and editing the same spin box twice is two undo
  steps. The editable lists (Target, the Group's watch Folder, the NDI
  Source, an invoke's function) are the same: a press in the text is the line
  edit's, the keys and the drop-down are the box's. <!-- difference: panel-inspector/spin-box-two-undo-fields -->
- A press on a disabled field still ends the gesture in progress (the
  application-wide filter sees it before `QWidget::event` drops it). <!-- difference: panel-inspector/press-on-disabled-field-ends-gesture -->
- The Target label follows a typed target only when the label equals the text
  the list had at the last press on its drop-down (`TargetComboBaseWidget`);
  a press in the text keeps nothing, and the text kept carries over to the
  next item selected. <!-- difference: panel-inspector/target-label-previous-text-drop-down-press -->

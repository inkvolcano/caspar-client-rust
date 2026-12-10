# caspar-panel-rundown: deliberate differences

The view half of `src/Widgets/Rundown`, drawn with egui. What it shows and
what it asks for follow the original; these are the places it does not, and
why.

## Kept for now, to be closed by other crates

- **Fonts.** The row texts are the original's, with its symbols (⏳ ⏱ ⧉ ⇥ 🔌
  🔗). egui's built-in fonts lack several; the window bundles fonts that have
  them (caspar-ui `assets/fonts`), and the example loads DejaVu Sans where it
  is installed. <!-- difference: panel-rundown/fonts -->
- **The playing clip's time display** draws what `OscTimeWidget` shows
  (time, in and out points, progress bar, paused colour, loop mark) in the
  row's status strip rather than in its own 220x31 widget layout. The values
  come from caspar-panel-status's `OscTime` port, fed by the shell
  (`CoreRundownVm::movie_progress`): Settings > Count video progress down
  (`ReverseOscTime`) and Disable in and out points (`DisableInAndOutPoints`)
  apply as in the original. Before a clip plays, the row shows no start time
  (the original shows the Library timecode there). <!-- difference: panel-rundown/playing-clip-s-time-display -->
- **Reference image hover** decodes the stored data URI and shows it with
  `egui::Image`, which needs the app to install egui's image loaders
  (`egui_extras::install_image_loaders`). The original's tooltip is HTML; here
  it is the picture and the note as plain text. <!-- difference: panel-rundown/reference-image-hover -->
- **Channel colours, the Colorize menu, row sizes and the missing-media
  rules** are `caspar_common`'s (`global`, `media_check`, `reference_image`);
  `src/palette.rs` only arranges them for the view. Switching revealed one
  difference: the missing-media tooltip now carries `MediaCheck::explain`'s
  full text ("\"clip\" was not found." and which sources were checked)
  instead of the scanner's own short line. <!-- difference: panel-rundown/channel-colours-colorize-menu-row-sizes -->

## Layout

- **Go to top / bottom buttons** sit at the right of the tab bar instead of
  inside the ends of the scroll bar, and are always shown. egui's scroll area
  has no place for widgets in its bar. <!-- difference: panel-rundown/go-top-bottom-buttons -->
- **Tab close buttons** are a small × after each tab title rather than
  inside the tab. What closing does (`tabs::close_effect`) is the original's. <!-- difference: panel-rundown/tab-close-buttons -->
- **Tabs are dragged and dropped, not slid.** A tab dragged along its bar
  moves when it is let go on another tab (`tab_drop`), where `QTabBar` slid
  it live; dragged onto the other split pane it moves there, as in the
  original. <!-- difference: panel-rundown/tabs-dragged-dropped-not-slid -->
- **Selection and alternating-row colours** come from the egui theme; the
  original's came from the application style sheet, which the shell ports. <!-- difference: panel-rundown/selection-alternating-row-colours-2 -->
- **Selection and alternating-row colours** are the theme's own rules
  (`DisplaySettings::tree`, which the shell reads from the stylesheets). The
  visual comparison with the original is docs/visual/rundown.md; what it
  accepts as different is listed there. <!-- difference: panel-rundown/selection-alternating-row-colours -->

## Behaviour that has no counterpart

- **Log lines for drags and the timing bar.** "Tab drag entered/dropped over
  ..." names the pane's tab widget (`tabWidgetRundown`,
  `tabWidgetRundownSecondary`), where the original names whichever widget
  is under the cursor. "Rundown timing took N ms" is written at most once a
  second: the bar is computed on every frame it is drawn, the original's only
  when the rundown changed. <!-- difference: panel-rundown/drag-and-timing-log-lines -->

- The original's markers (`SimpleModeMarker`, `ReferenceImageMarker`,
  `MissingMediaScanner`) are QLabels hung on each row and kept in step by
  sweeps, signal connections and timers, with a history of those getting out
  of step (build 232). egui draws every row from data every frame, so each
  mark is a function of the row and there is nothing to keep in step. The
  missing-media scan itself (Library read once, folders checked, names kept
  inside their folder) is ported whole in `markers::scan`. <!-- difference: panel-rundown/original-s-markers-simplemodemarker-referenceimagemarker-missingmediascanner -->
- The timing bar recomputes every frame it is drawn instead of every two
  seconds and on selection change; the result is the same and only a visible
  rundown is drawn, as before. <!-- difference: panel-rundown/timing-bar-recomputes-every-frame-drawn -->

## Found by the method-level audit (item 93)

`tools/method-parity-widgets.py` (report in `docs/method-parity/widgets.md`)
walks every member, menu entry and key of the original widgets. What it found
missing here is now drawn; where the port still differs:

- **Gateway exit buttons are drawn from the row's data every frame**
  (`rows::exit_buttons`, `Gateway::exits`/`selected_exit`). The original
  rebuilt its QPushButtons on a signature change and re-ran a timer while a
  time condition was on; the highlighted exit here follows the condition the
  next time the row is drawn. <!-- difference: panel-rundown/gateway-exit-buttons-drawn-from-row -->
- **The preview channel badge goes back as soon as a row leaves the
  selection.** The original changed the badge of the rows selected when the
  Preview Modifier went down or the selection changed, and put back only the
  rows still selected when it came up, so a row deselected while the key was
  held kept showing the preview channel. <!-- difference: panel-rundown/preview-channel-badge-goes-back-soon -->
- **Library drags reach the rundown.** The rundown reads the Library's own
  drag payload (`DragPayload::from_dnd`), so it depends on
  `caspar-panel-library` for that one type. <!-- difference: panel-rundown/library-drags-reach-rundown -->
- **Stored data dropped on a template row** outlines the row while it hovers;
  the original gave no sign. <!-- difference: panel-rundown/stored-data-dropped-template-row -->

## Open Rundown from URL (`open_from_url`)

The listing, row names, selected path, rundown download, MD5 and repository
subscription match the original byte for byte (oracle/open_from_url runs the
original dialog against a local server). What differs:

- **The dialog is an egui modal** sized like the .ui file (679x521); the tree's
  hidden Description and Url columns are not drawn. Clicking outside it does
  nothing, as with a Qt dialog; Escape rejects it. <!-- difference: panel-rundown/dialog-egui-modal -->
- Kept, though odd: the listing's last line is always dropped (a listing
  without a trailing newline loses a rundown), the HTTP status is ignored (an
  error page's lines are listed), and accepting with no row selected gives an
  empty path, so nothing opens. <!-- difference: panel-rundown/kept-though-odd-listing-s-last -->
- **The tree is one Tab stop and its rows are not** (item 120), as one
  QTreeWidget is. Rows were Tab stops of their own before, and the tree itself
  could not be reached with Tab, so the arrow keys only worked after a click.
  The Go to top/bottom buttons are not Tab stops (`Qt::NoFocus`, as in the
  original). Rows read out as tree items: label, type, server, channel, layer
  and states. <!-- difference: panel-rundown/tree-one-tab-stop-rows-not -->

## Readable row text (item 121)

- **Row text follows the theme and its contrast.** The original's rows take
  the theme's `QLabel` colour; the port had fixed light grey, unreadable on
  Light. The label, the second line and the status icons now use the theme's
  text colour, switched to black or white where the item's colour (or the
  selection over it) would put it under WCAG AA (`caspar_common::contrast`).
  Stored item colours are unchanged. <!-- difference: panel-rundown/row-text-follows-theme-contrast -->
- The Hard out field's "none" hint is in the bar's own 11 px font, so a large
  font size setting does not push it out of the bar. <!-- difference: panel-rundown/hard-out-field-s-none-hint -->

## Context menu (item 232)

- **Colorize Item, Save as Preset... and Remove follow the selection.**
  `customContextMenuRequested` disables entries by position, and its positions
  were not moved on when Add Gateway Exit was inserted: `actions().at(16)`,
  `at(18)` and `at(20)` are now separators, so in the original those three
  entries stay enabled with nothing selected and in a repository rundown (where
  Remove then removes rows the repository owns). The port disables them where
  the original's comments say it means to. <!-- difference: panel-rundown/colorize-item-save-preset-remove-follow -->

## Row texts against the original (item 411)

`oracle/row_text` dumps every label each C++ row widget shows, for every item
type in every state; `caspar-ui`'s `row_text_oracle` test draws the same rows
and compares. Where the original shows something stale or nothing at all, the
port shows the row's real state; each case is a rule in
`crates/caspar-ui/tests/golden/row_text.known`.

- **A movie row shows its time display while it plays.** The original's
  `OscTimeWidget` has no layout, so the `frameStatus` overlay lays it out at
  zero width and none of it (in point, time, out point, bar) is ever seen
  (C++ KI 75). The port draws it. <!-- difference: panel-rundown/movie-time-display-shown -->
- **A row's channel badge reads its channel and layer from the start.** In the
  original, rows with no channel slot (Custom Command, GPI/OSC Output, HTTP
  GET/POST, Playout Command, Shell Command) keep the constructor's "1-10", and
  Clear Output, Commit, File Recorder, Print and Reset keep layer 10, until
  the row is first deselected and the tree rewrites the badge (C++ KI 76). The
  port shows the rewritten badge at once. <!-- difference: panel-rundown/badge-channel-from-start -->
- **A linked clone shows what it was synced to.** The original syncs linked
  clones with the sibling's signals blocked, so a row keeps showing its old
  notes and bank badge after its command took the source's (C++ KI 77). The
  port's rows show the command as it is. <!-- difference: panel-rundown/linked-clone-rows-show-synced -->

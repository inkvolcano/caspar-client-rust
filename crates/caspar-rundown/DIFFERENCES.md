# caspar-rundown: deliberate differences from the C++ client

Each was checked against `src/Widgets/Rundown/RundownTreeBaseWidget.cpp` and
`RundownTreeWidget.cpp`. The original has no test suite for this code, so the
port's tests state the behaviour chosen here.

- **Moving or grouping a row keeps the row.** Group, Ungroup, Move Up/Down,
  Move Into and Move Out rebuilt each moved row through `cloneItem()`, which
  copies a subset of the command. A moved row lost its disabled flag, clone
  link, note, story id and (for anything but a group) its trigger bank. The
  port moves the row itself, so it keeps its id and everything on its command
  (`edit::tests::grouped_rows_keep_everything_on_their_commands`). <!-- difference: rundown/moving-or-grouping-row-keeps-row -->
- **A linked clone and a Ctrl+drag copy keep the whole command** but for the
  trigger bank and the Simple Mode slot. The original made them through the
  same `cloneItem()`, so the copy of a disabled item was enabled, lost its
  note, story id and embedded transforms, and took the preview channel as its
  own channel when it was made during a preview
  (`command_impl::tests::a_duplicate_keeps_the_command_but_not_its_bank_or_simple_mode_slot`). <!-- difference: rundown/linked-clone-ctrl-drag-copy-keep -->
  `oracle/clone_factory` gives the original's Create Linked Clone the same
  whole-command copy, so its random cases check everything else.
- **An inner group moves up and down inside its outer group.** The original
  took the row number inside the outer group and used it at the top level, so
  Move Up put an inner group somewhere in the top level and Move Down never
  moved it. The port swaps it with its neighbour like any other row
  (`an_inner_group_moves_within_its_outer_group`). <!-- difference: rundown/inner-group-moves-up-down-inside -->
- **After Undo/Redo, trigger banks are registered again at every depth.** The
  original re-registered only top level rows, so a bank on a row inside a
  group stopped answering after any undo until it was assigned again
  (`bank_assignments_follow_the_rebuilt_rows_at_every_depth`). <!-- difference: rundown/after-undo-redo-trigger-banks-registered -->
- **A pasted bank number is settled on top-level rows and the rows directly
  in them**, as in the original (taken when free, dropped when another row
  holds it); a row inside an inner group keeps the number it arrived with
  (`a_row_inside_an_inner_group_keeps_a_duplicate_bank`). This entry once
  said "at every depth"; the port was changed back to the original's rule. <!-- difference: rundown/pasted-bank-number-settled-every-depth -->
- **Removed and moved rows are forgotten by autoplay completely.** The
  original removed the row itself from its queue but left rows under a removed
  group in the queues, kept queues whose group was gone, and kept the autoplay
  and autostep pointers at a deleted widget (a use after free on the next
  report). The port drops the whole subtree from the queues, drops queues
  whose group is gone, and clears those pointers
  (`removing_a_group_drops_its_queue`). <!-- difference: rundown/removed-moved-rows-forgotten-autoplay-completely -->

- **Extract Transforms keeps what it cannot make rows of.** The original
  makes rows for fill, opacity, rotation, brightness, contrast, saturation and
  volume, then clears the whole `TransformData`: a clip, crop, anchor,
  perspective, levels, blend mode, keyer or entrance on the item was deleted
  with no row to show for it (and an item with only those got "Extracted 0
  transform(s)" and lost them all). The port leaves them on the item; the
  status line is unchanged (`differs-extract-clears-clip-crop-anchor`,
  `differs-extract-only-unextractable` in `tests/golden/transforms.cases`). <!-- difference: rundown/extract-transforms-keeps-what-cannot-make -->
- **An extracted Fill keeps its mipmap.** Absorb copies a Fill row's mipmap
  into the item, but Extract made the new Fill row with mipmap off. The port
  carries it back (`differs-extract-fill-mipmap`). <!-- difference: rundown/extracted-fill-keeps-mipmap -->
- **Absorb and Extract Transforms are undo steps.** The original made none,
  so Ctrl+Z after Absorb undid whatever came before it and the absorbed rows
  were gone for good. <!-- difference: rundown/absorb-extract-transforms-undo-steps -->

- **An Auto-Loop switch or delay set to the value it has is not reported.**
  The C++ command's `setAutoLoop`/`setAutoLoopDelay` emit their signal on
  every call, and the row's widget answers `autoLoopChanged(true)` with
  `restartCountdown`. The Inspector box never calls them with an unchanged
  value, but Enable Auto-Loop over a selection where some rows are already on
  and a multi-row Inspector edit do: in the C++ those rows' running loops
  started their countdown again, so their next fire moved. Here
  `set_item_auto_loop`/`set_item_auto_loop_delay` report an `AutoLoopChanged`/
  `AutoLoopDelayChanged` effect only for a row whose value changed, and the
  on-air engine never restarts a countdown that is already running. <!-- difference: rundown/auto-loop-unchanged-not-reported -->
- **A command gateway that leads back to itself stops.** When the row after
  the exit is the entrance itself, or another command gateway whose exit
  leads back, `RundownTreeWidget::executeCommand` calls itself on that row
  (RundownTreeWidget.cpp:3148-3153, no guard) until the stack overflows and
  the client crashes mid-show. The port stops at the second visit and says
  `Gateway "<row label>" leads back to itself; stopped` in the status bar
  (`a_command_gateway_that_leads_back_to_itself_stops_instead_of_overflowing_the_stack`). <!-- difference: rundown/command-gateway-leads-back-stops -->
- **Autoplay gateways that lead round in a circle do not freeze the window.**
  The original steps over an entrance whose exit is above it only when nothing
  playable lies between them. With two entrances jumping over the playable rows
  between them in turn, the hand-over loops for ever on the UI thread. The port
  steps over an entrance met a second time in one hand-over, so the chain goes
  on with the row after it (`entrances_that_lead_round_in_a_circle_do_not_freeze_the_hand_over`). <!-- difference: rundown/autoplay-gateway-circle-skipped -->

- **An auto-play chain started on preview stays on preview.** With the
  preview redirect (PVW) the original sets the channel override on the
  chain's first row only, so the rows it hands over to play on program while
  Stop stops them on preview (C++ known issue 66, on air). The queue
  remembers the redirect (`AutoPlayQueue::preview`) and every row it hands
  over to, or starts a loop with, plays on the preview channel; a chain
  started on program clears an override left from an earlier preview. <!-- difference: rundown/pvw-auto-play-chain-stays-on-preview -->

## Kept on purpose

Odd, but something may rely on it; each has a test or a comment at the code.

- Stepping the selection above or below an inner group uses the group's row
  number at the top level. <!-- difference: rundown/stepping-selection-above-or-below-inner -->
- `ItemScheduler` truncates the frame rate to a whole number (29.97 is 29). <!-- difference: rundown/itemscheduler-truncates-frame-rate-whole-number -->
- A template in an autoplay group is played with the group and not queued,
  but a queue rebuilt after a gateway does take templates. <!-- difference: rundown/template-autoplay-group-played-group-not -->
- At the end of a chain the autoplay tint is removed while the "current
  autoplay item" pointer stays. <!-- difference: rundown/end-chain-autoplay-tint-removed-while -->
- A movie followed by a gateway is not asked to report at its end, whatever
  follows the gateway's exit. <!-- difference: rundown/movie-followed-gateway-not-asked-report -->
- Play Now is logged as "Play". <!-- difference: rundown/play-now-logged-play -->
- A repository change whose items have no story id waits while nothing is
  selected (both read as the empty story). <!-- difference: rundown/repository-change-whose-items-have-no -->

- **OSC triggers of single rows and trigger banks are rundown methods**
  (`item_remote_trigger`, `bank_remote_trigger`, `item_controls`). The verbs each item type
  answers are a table checked against every `Rundown*Widget.cpp`. As in the original, a row's
  own control ignores the disabled flag (the widget executed itself), checks the lock after
  clearing the preview override, and a bank checks the lock before clearing it. <!-- difference: rundown/osc-triggers-single-rows-trigger-banks -->
- Extract Transforms' status line counts the Commit row: one opacity reads
  "Extracted 2 transform(s) from item". <!-- difference: rundown/extract-transforms-status-line-counts-commit -->
- The rows Extract makes read volume, saturation, contrast, brightness,
  rotation, opacity, fill, then Commit: each is inserted at the item's row,
  so they end up in the reverse of the order the code handles them in. <!-- difference: rundown/rows-extract-makes-read-volume-saturation -->
- Absorb and Extract compare and copy the effective channel, so on an item
  redirected to the preview channel they use the preview channel. <!-- difference: rundown/absorb-extract-compare-copy-effective-channel -->

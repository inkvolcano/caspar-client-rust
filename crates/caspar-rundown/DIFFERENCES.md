# caspar-rundown: deliberate differences from the C++ client

Each was checked against `src/Widgets/Rundown/RundownTreeBaseWidget.cpp` and
`RundownTreeWidget.cpp`. The original has no test suite for this code, so the
port's tests state the behaviour chosen here.

- **Moving or grouping a row keeps the row.** Group, Ungroup, Move Up/Down,
  Move Into and Move Out rebuilt each moved row through `cloneItem()`, which
  copies a subset of the command. A moved row lost its disabled flag, clone
  link, note, story id and (for anything but a group) its trigger bank. The
  port moves the row itself, so it keeps its id and everything on its command
  (`edit::tests::grouped_rows_keep_everything_on_their_commands`).
- **A linked clone and a Ctrl+drag copy keep the whole command** but for the
  trigger bank and the Simple Mode slot. The original made them through the
  same `cloneItem()`, so the copy of a disabled item was enabled, lost its
  note, story id and embedded transforms, and took the preview channel as its
  own channel when it was made during a preview
  (`command_impl::tests::a_duplicate_keeps_the_command_but_not_its_bank_or_simple_mode_slot`).
- **An inner group moves up and down inside its outer group.** The original
  took the row number inside the outer group and used it at the top level, so
  Move Up put an inner group somewhere in the top level and Move Down never
  moved it. The port swaps it with its neighbour like any other row
  (`an_inner_group_moves_within_its_outer_group`).
- **After Undo/Redo, trigger banks are registered again at every depth.** The
  original re-registered only top level rows, so a bank on a row inside a
  group stopped answering after any undo until it was assigned again
  (`bank_assignments_follow_the_rebuilt_rows_at_every_depth`).
- **A pasted bank number is settled at every depth** in the same way (taken
  when free, dropped when another row holds it); the original looked at top
  level rows only.
- **Removed and moved rows are forgotten by autoplay completely.** The
  original removed the row itself from its queue but left rows under a removed
  group in the queues, kept queues whose group was gone, and kept the autoplay
  and autostep pointers at a deleted widget (a use after free on the next
  report). The port drops the whole subtree from the queues, drops queues
  whose group is gone, and clears those pointers
  (`removing_a_group_drops_its_queue`).

## Kept on purpose

Odd, but something may rely on it; each has a test or a comment at the code.

- Stepping the selection above or below an inner group uses the group's row
  number at the top level.
- `ItemScheduler` truncates the frame rate to a whole number (29.97 is 29).
- A template in an autoplay group is played with the group and not queued,
  but a queue rebuilt after a gateway does take templates.
- At the end of a chain the autoplay tint is removed while the "current
  autoplay item" pointer stays.
- A movie followed by a gateway is not asked to report at its end, whatever
  follows the gateway's exit.
- Play Now is logged as "Play".
- A repository change whose items have no story id waits while nothing is
  selected (both read as the empty story).

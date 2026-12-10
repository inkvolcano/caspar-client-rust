# Selection and current row after every rundown operation (work item 425)

Which rows are selected and which row is current after each rundown
operation, in the C++ client and in the port. `oracle/selection` drives the
C++ client's own rundown (the real `RundownTreeWidget`, built from the
client's CMake) with real key presses, so `QGuiApplication::keyboardModifiers()`
reads what an operator holds; `crates/caspar-ui/tests/selection_differential.rs`
replays the same steps on the window's rundown model and must print the same.
The committed golden has the 70 hand-written cases below and 400 random ones
(seed 425); a 3,000-case run with seed 7 matched too.

Both apps now give the same result in every case. Before this item 174 of
the 470 cases differed; the fixes are listed after the table.

## Rules the oracle showed

- **The keys are held while the rundown changes.** Every rundown shortcut
  but Delete is Ctrl+key, and `setCurrentItem` inside the handlers reads the
  held modifiers: with Ctrl held it *toggles* the new current row instead of
  selecting it alone (Qt's `extendedSelectionCommand`). So Ctrl+Up with two
  rows selected moves the current one and leaves both selected; Ctrl+L
  (Reload) calls `setCurrentItem(first row)` twice, so the first row ends up
  current but not selected.
- **A removed row leaves the selection; the current row moves to the row
  above, else below, else none** (`QItemSelectionModel` on
  `rowsAboutToBeRemoved`). Inserted rows are not selected.
- **Rows that the C++ client rebuilds** (Ctrl+Right/Left, Ctrl+G, Ctrl+U take
  the row out of the tree or clone it) come back unselected.
- **Selection order is pick order** (`selectedItems()`): Copy, Group, Delete
  and a drag walk the rows in the order they were selected, not top down.
- **A new current row in a closed group opens the group**
  (`QAbstractItemView::currentChanged` calls `scrollTo`, and
  `QTreeView::scrollTo` expands the parents) when the rundown is on screen.
- **Undo and Redo leave nothing selected and nothing current**
  (`restoreFromSnapshot` rebuilds every row).
- **Paste and Duplicate leave the selection and the current row as they
  were**; a row added from the Library becomes current and is selected
  alone.
- **A drop selects the row below the drop spot** (`selectItemBelow`).

## Table

The rows before the last step, the last step, and the rows after it, in both
apps. `Group+[...]` is an open group, `Group-[...]` a closed one; `sel` is
the selected rows in document order, `pick` in the order they were
selected, `cur` the current row (paths are row numbers, `1.0` is the first
row in row 1's group).

| Case | Before | Step | After (both apps) |
|---|---|---|---|
| delete the current row in the middle | `A,B,C,D,E sel=2 pick=2 cur=2` | `key delete` | `A,B,D,E sel=- pick=- cur=1` |
| delete the first row | `A,B,C,D,E sel=0 pick=0 cur=0` | `key delete` | `B,C,D,E sel=- pick=- cur=0` |
| delete the last row | `A,B,C,D,E sel=4 pick=4 cur=4` | `key delete` | `A,B,C,D sel=- pick=- cur=3` |
| delete two rows, current the upper | `A,B,C,D,E sel=1,3 pick=1,3 cur=1` | `key delete` | `A,C,E sel=- pick=- cur=0` |
| delete two rows, current the lower | `A,B,C,D,E sel=1,3 pick=3,1 cur=3` | `key delete` | `A,C,E sel=- pick=- cur=1` |
| delete a row that is not current | `A,B,C,D,E sel=1 pick=1 cur=3` | `key delete` | `A,C,D,E sel=- pick=- cur=2` |
| delete everything | `A,B,C,D,E sel=0,1,2,3,4 pick=0,1,2,3,4 cur=0` | `key delete` | `sel=- pick=- cur=-` |
| delete a row in a group | `A,Group+[B,C],D,E sel=1.1 pick=1.1 cur=1.1` | `key delete` | `A,Group+[B],D,E sel=- pick=- cur=1.0` |
| delete a group's first row | `A,Group+[B,C],D,E sel=1.0 pick=1.0 cur=1.0` | `key delete` | `A,Group+[C],D,E sel=- pick=- cur=1.0` |
| delete a group | `A,Group+[B,C],D,E sel=1 pick=1 cur=1` | `key delete` | `A,D,E sel=- pick=- cur=0` |
| delete a group while a row in it is current | `A,Group+[B,C],D,E sel=1 pick=1 cur=1.0` | `key delete` | `A,D,E sel=- pick=- cur=-` |
| cut the current row | `A,B,C,D,E sel=2 pick=2 cur=2` | `key cut` | `A,B,D,E sel=- pick=- cur=1` |
| cut two rows | `A,B,C,D,E sel=1,3 pick=1,3 cur=1` | `key cut` | `A,C,E sel=- pick=- cur=0` |
| cut and paste | `A,C,D,E sel=3 pick=3 cur=3` | `key paste` | `A,C,D,E,B sel=3 pick=3 cur=3` |
| copy and paste after the current row | `A,B,C,D,E sel=3 pick=3 cur=3` | `key paste` | `A,B,C,D,B,E sel=3 pick=3 cur=3` |
| paste two rows | `A,B,C,D,E sel=3 pick=3 cur=3` | `key paste` | `A,B,C,D,A,B,E sel=3 pick=3 cur=3` |
| paste with nothing current | `A,B,C,D,E sel=- pick=- cur=-` | `key paste` | `A,B,C,D,E,A sel=- pick=- cur=-` |
| paste into a group | `A,Group+[B,C],D,E sel=1.0 pick=1.0 cur=1.0` | `key paste` | `A,Group+[B,A,C],D,E sel=1.0 pick=1.0 cur=1.0` |
| paste a group | `A,Group+[B,C],D,E sel=3 pick=3 cur=3` | `key paste` | `A,Group+[B,C],D,E,Group+[B,C] sel=3 pick=3 cur=3` |
| paste with several rows selected | `A,B,C,D,E sel=2,3 pick=2,3 cur=2` | `key paste` | `A,B,C,A,D,E sel=2,4 pick=2,4 cur=2` |
| duplicate one row | `A,B,C,D,E sel=1 pick=1 cur=1` | `key duplicate` | `A,B,B,C,D,E sel=1 pick=1 cur=1` |
| duplicate two rows | `A,B,C,D,E sel=1,2 pick=1,2 cur=1` | `key duplicate` | `A,B,B,C,C,D,E sel=1,4 pick=1,4 cur=1` |
| duplicate the last row | `A,B,C,D,E sel=4 pick=4 cur=4` | `key duplicate` | `A,B,C,D,E,E sel=4 pick=4 cur=4` |
| duplicate a row in a group | `A,Group+[B,C],D,E sel=1.0 pick=1.0 cur=1.0` | `key duplicate` | `A,Group+[B,B,C],D,E sel=1.0 pick=1.0 cur=1.0` |
| duplicate a group | `A,Group+[B,C],D,E sel=1 pick=1 cur=1` | `key duplicate` | `A,Group+[B,C],Group+[B,C],D,E sel=1 pick=1 cur=1` |
| move up | `A,B,C,D,E sel=2 pick=2 cur=2` | `key up` | `A,C,B,D,E sel=1 pick=1 cur=1` |
| move up the first row | `A,B,C,D,E sel=0 pick=0 cur=0` | `key up` | `A,B,C,D,E sel=0 pick=0 cur=0` |
| move down | `A,B,C,D,E sel=2 pick=2 cur=2` | `key down` | `A,B,D,C,E sel=3 pick=3 cur=3` |
| move down the last row | `A,B,C,D,E sel=4 pick=4 cur=4` | `key down` | `A,B,C,D,E sel=4 pick=4 cur=4` |
| move up with two rows selected | `A,B,C,D,E sel=2,3 pick=2,3 cur=2` | `key up` | `A,C,B,D,E sel=1,3 pick=3,1 cur=1` |
| move up past a group | `A,Group+[B,C],D,E sel=2 pick=2 cur=2` | `key up` | `A,D,Group+[B,C],E sel=1 pick=1 cur=1` |
| move down past a group | `A,Group+[B,C],D,E sel=0 pick=0 cur=0` | `key down` | `Group+[B,C],A,D,E sel=1 pick=1 cur=1` |
| move up inside a group | `A,Group+[B,C],D,E sel=1.1 pick=1.1 cur=1.1` | `key up` | `A,Group+[C,B],D,E sel=1.0 pick=1.0 cur=1.0` |
| move up a group's first row | `A,Group+[B,C],D,E sel=1.0 pick=1.0 cur=1.0` | `key up` | `A,Group+[B,C],D,E sel=1.0 pick=1.0 cur=1.0` |
| move down a group's last row | `A,Group+[B,C],D,E sel=1.1 pick=1.1 cur=1.1` | `key down` | `A,Group+[B,C],D,E sel=1.1 pick=1.1 cur=1.1` |
| move a group up | `A,Group+[B,C],D,E sel=1 pick=1 cur=1` | `key up` | `Group+[B,C],A,D,E sel=0 pick=0 cur=0` |
| move a row out of its group | `A,Group+[B,C],D,E sel=1.0 pick=1.0 cur=1.0` | `key out` | `A,Group+[C],B,D,E sel=2 pick=2 cur=2` |
| move a group's only row out | `A,Group+[C],D,E sel=1.0 pick=1.0 cur=1.0` | `key out` | `A,C,D,E sel=0,1 pick=1,0 cur=0` |
| move a row into the group above | `A,Group+[B,C],D,E sel=2 pick=2 cur=2` | `key into` | `A,Group+[B,C,D],E sel=1.2 pick=1.2 cur=1.2` |
| move a row into a closed group above | `A,Group-[B,C],D,E sel=2 pick=2 cur=2` | `key into` | `A,Group+[B,C,D],E sel=1.2 pick=1.2 cur=1.2` |
| group two rows | `A,B,C,D,E sel=1,2 pick=1,2 cur=1` | `key group` | `A,Group+[B,C],D,E sel=1 pick=1 cur=1` |
| group two rows, current the lower | `A,B,C,D,E sel=1,2 pick=2,1 cur=2` | `key group` | `A,Group+[C,B],D,E sel=1 pick=1 cur=1` |
| group rows that are apart | `A,B,C,D,E sel=1,3 pick=1,3 cur=1` | `key group` | `A,Group+[B,D],C,E sel=1 pick=1 cur=1` |
| group one row | `A,B,C,D,E sel=2 pick=2 cur=2` | `key group` | `A,B,Group+[C],D,E sel=2 pick=2 cur=2` |
| group with the current row not selected | `A,B,C,D,E sel=1,2 pick=1,2 cur=0` | `key group` | `A,Group+[B,C],D,E sel=1 pick=1 cur=1` |
| ungroup | `A,Group+[B,C],D,E sel=1 pick=1 cur=1` | `key ungroup` | `A,B,C,D,E sel=0 pick=0 cur=0` |
| ungroup from a row inside | `A,Group+[B,C],D,E sel=1.1 pick=1.1 cur=1.1` | `key ungroup` | `A,Group+[B],C,D,E sel=2 pick=2 cur=2` |
| undo a delete | `A,B,D,E sel=- pick=- cur=1` | `key undo` | `A,B,C,D,E sel=- pick=- cur=-` |
| redo a delete | `A,B,C,D,E sel=- pick=- cur=-` | `key redo` | `A,B,D,E sel=- pick=- cur=-` |
| undo a move | `A,C,B,D,E sel=1 pick=1 cur=1` | `key undo` | `A,B,C,D,E sel=- pick=- cur=-` |
| undo a group | `A,B,C,D,E sel=- pick=- cur=-` | `key redo` | `A,Group+[B,C],D,E sel=- pick=- cur=-` |
| undo a paste | `A,B,B,C,D,E sel=1 pick=1 cur=1` | `key undo` | `A,B,C,D,E sel=- pick=- cur=-` |
| drag a row down after another | `A,B,C,D,E sel=1 pick=1 cur=1` | `drag 3 after` | `A,C,D,B,E sel=3 pick=3 cur=3` |
| drag a row up before another | `A,B,C,D,E sel=3 pick=3 cur=3` | `drag 1 before` | `A,D,B,C,E sel=3 pick=3 cur=3` |
| drag two rows | `A,B,C,D,E sel=0,1 pick=0,1 cur=0` | `drag 3 after` | `C,D,A,B,E sel=2 pick=2 cur=2` |
| drag a row to the end | `A,B,C,D,E sel=1 pick=1 cur=1` | `drag - end` | `A,C,D,E,B sel=4 pick=4 cur=4` |
| drag a row into an open group | `A,Group+[B,C],D,E sel=3 pick=3 cur=3` | `drag 1.0 into` | `A,Group+[E,B,C],D sel=1.2 pick=1.2 cur=1.2` |
| drag a row into an empty group | `A,Group+[],D,E sel=3 pick=3 cur=3` | `drag 1 intoempty` | `A,Group+[E],D sel=2 pick=2 cur=2` |
| drag a row out of a group | `A,Group+[B,C],D,E sel=1.0 pick=1.0 cur=1.0` | `drag 3 after` | `A,Group+[C],D,E,B sel=4 pick=4 cur=4` |
| add from the Library after the current row | `A,B,C,D,E sel=1 pick=1 cur=1` | `new MOVIE F` | `A,B,F,C,D,E sel=2 pick=2 cur=2` |
| add from the Library with nothing current | `A,B,C,D,E sel=- pick=- cur=-` | `new MOVIE F` | `A,B,C,D,E,F sel=5 pick=5 cur=5` |
| add from the Library in a group | `A,Group+[B,C],D,E sel=1.0 pick=1.0 cur=1.0` | `new MOVIE F` | `A,Group+[B,F,C],D,E sel=1.1 pick=1.1 cur=1.1` |
| add from the Library with several rows selected | `A,B,C,D,E sel=1,3 pick=1,3 cur=1` | `new MOVIE F` | `A,B,F,C,D,E sel=2 pick=2 cur=2` |
| find and replace shows a hit | `A,B,C,D,E sel=0,1 pick=0,1 cur=0` | `show 3` | `A,B,C,D,E sel=3 pick=3 cur=3` |
| find and replace shows a hit in a group | `A,Group+[B,C],D,E sel=0 pick=0 cur=0` | `show 1.1` | `A,Group+[B,C],D,E sel=1.1 pick=1.1 cur=1.1` |
| reload | `A,B,C,D,E sel=3,4 pick=3,4 cur=3` | `key reload` | `A,B,C,D,E sel=- pick=- cur=0` |
| reload with nothing current | `A,B,C,D,E sel=- pick=- cur=-` | `key reload` | `A,B,C,D,E sel=- pick=- cur=0` |
| reload a rundown with a group | `A,Group+[B,C],D,E sel=1.1 pick=1.1 cur=1.1` | `key reload` | `A,Group+[B,C],D,E sel=- pick=- cur=0` |
| close a group with a row in it current | `A,Group+[B,C],D,E sel=1.1 pick=1.1 cur=1.1` | `collapse 1` | `A,Group-[B,C],D,E sel=1.1 pick=1.1 cur=1.1` |
| open a group | `A,Group-[B,C],D,E sel=0 pick=0 cur=0` | `expand 1` | `A,Group+[B,C],D,E sel=0 pick=0 cur=0` |

Steps: `select <current> <rows...>` selects rows in that order and makes
`<current>` current without changing the selection (`-` for none);
`key delete|cut|copy|paste|duplicate|up|down|out|into|group|ungroup|undo|redo|reload`
presses Delete, Ctrl+X/C/V, Ctrl+Shift+D, Ctrl+Up/Down/Left/Right, Ctrl+G/U,
Ctrl+Z/Y, Ctrl+L; `drag <row> before|after|into|intoempty|end` drags the
selected rows inside the rundown; `new <TYPE> <label>` adds a Library row;
`show <row>` is Find and Replace's Show; `save` saves the rundown so Reload
reads it back.

## Fixes in the port

- `caspar_rundown::selection` ports `QItemSelectionModel`'s ranges, current
  selection and merge, and `QAbstractItemView::extendedSelectionCommand` for
  `setCurrentItem`. `Rundown::set_held` takes the modifiers the window holds
  (the window sets them every frame from the keyboard).
- Delete, Cut, Group, Ungroup and the drag walk the selection in pick order.
- Ctrl+Up/Down/Left/Right, Group and Ungroup take rebuilt rows out of the
  selection as the original does.
- Reload makes the first row current twice, as `reloadRundown` does.
- A new current row opens the closed groups above it while its rundown is
  the current tab of a pane (`Rundown::set_shown`).

## Left out, and why

- **Several rows dropped before a row, or into a group above its first row:**
  the original put them on both sides of the drop spot; the port keeps them
  in order (`crates/caspar-ui/DIFFERENCES.md`,
  `ui/several-rows-dropped-upper-half`). The oracle skips these drops.
- **A drag no longer goes through the clipboard:** the original's drag copied
  the dragged rows to the clipboard, so a Paste after a drag pasted them
  (`ui/drag-leaves-clipboard-alone`).
- **Two crashes in the C++ client** are skipped by the oracle ("skipped
  (crash)"): Ctrl+Left on a group inside a group (known issue 95), and
  Delete, Cut or a drag with a group and a row inside it both selected (known
  issue 96). The port handles both; tests in `selection_differential.rs`.
- **Ctrl+Up/Down on a group that holds a group with rows** empties the inner
  group in the C++ client (known issue 97); the oracle skips it ("skipped
  (#97)") and the port keeps the rows.

## Running it

    oracle/selection/build.sh <casparcg-client checkout> [cases=400] [seed=425]
    cargo test -p caspar-ui --test selection_differential

`BUILD=<dir>` reuses a C++ client build. Another seed writes
`oracle/selection/build/selection.golden`; replay it with
`SELECTION_GOLDEN=<absolute path>`. `SELECTION_OUT=<file>` writes the
port's transcript for a diff.

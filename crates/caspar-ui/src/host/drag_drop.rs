//! Drag and drop in the window: what lands in a rundown, and where.
//!
//! The original's rules live in `RundownTreeBaseWidget::dropMimeData`,
//! `aimAtDropSpot` and `RundownTreeWidget::insertRundownItem`. The cursor
//! rule itself (which half of which row) is `caspar_common::drop_rules`, which
//! the rundown panel already applies on the way in; this module is the other
//! half, the drop:
//!
//! - [`aim`]: the panel's anchor row and [`DropPlace`] to the rundown's
//!   current row and [`Place`], as `aimAtDropSpot` sets the current item, the
//!   paste offset and the drop group.
//! - [`drop_library_items`]: Library rows (every tree but Presets and Data)
//!   become new rows at the drop, one undo step.
//! - [`drop_within`]: rows dragged inside one rundown move there, or with
//!   Ctrl are linked clones.
//! - [`drop_between`]: rows dragged from another rundown (the other split
//!   pane or another tab) are pasted and taken from the source, unless the
//!   source is locked, when they are copied.
//!
//! The rundown panel reads the Library's drag itself
//! (`DragPayload::from_dnd`), so a Library row arrives here as
//! `DragPayload::LibraryItem` with the Library's text, read by
//! [`read_library_item`].
//!
//! Every function is generic over the command type, so the single rundown the
//! window hosts today and the tabs workspace use the same rules.
//!
//! Deliberate differences (DIFFERENCES.md):
//! - Several Library rows dropped on the upper half of a row keep their order.
//!   The original inserted each one at the anchor's row with offset 0, after
//!   making the previous one current, so they landed reversed.
//! - A linked clone moved by dragging stays linked. The original pasted the
//!   moved rows without `preserveCloneLinks`, which unlinked them.

use caspar_common::drop_rules::{self, Place as DropPlace};
use caspar_panel_library::drag::{decode, Dropped};
use caspar_panel_library::{LibraryDrag, LibraryModel, LIBRARY_ITEM_MIME};
use caspar_rundown::{Item, ItemData, ItemId, PasteOptions, Place, Rundown, RundownCommand};

/// What a Library drop carries, read as the rundown reads it.
#[derive(Debug, Clone, PartialEq)]
pub enum LibraryDropped {
    /// Rows from Tools, Audio, Images, Templates or Videos.
    Items(Vec<LibraryModel>),
    /// A preset's XML.
    Preset(String),
}

/// Reads the text of an `application/library-item` drag. Stored data
/// (`application/library-dataitem`) is not a rundown's: it is `None` here,
/// as is a malformed payload the original would have crashed on.
pub fn read_library_item(data: &str) -> Option<LibraryDropped> {
    let drag = LibraryDrag {
        mime: LIBRARY_ITEM_MIME,
        data: data.to_string(),
    };
    match decode(&drag)? {
        Dropped::Items(models) => Some(LibraryDropped::Items(models)),
        Dropped::Preset(xml) => Some(LibraryDropped::Preset(xml)),
        Dropped::Data(_) => None,
    }
}

/// `aimAtDropSpot`: makes the anchor current and says where the drop lands
/// relative to it. `anchor` is what the panel's `resolve_drop` gives: the row
/// under the cursor, or for [`DropPlace::Into`] the open group's first child,
/// or `None` past the last row.
///
/// - Before: on the anchor's own row (paste offset 0).
/// - Into: before the group's first child, the same thing.
/// - IntoEmpty: at the end of the empty group (`dropGroup`).
/// - After: on the next row (paste offset 1).
/// - End: no current row, so the end of the top level.
pub fn aim<C: RundownCommand>(
    r: &mut Rundown<C>,
    anchor: Option<ItemId>,
    place: DropPlace,
) -> Place {
    let anchor = anchor.filter(|&a| r.tree().contains(a));
    let anchor = match (anchor, place) {
        (Some(anchor), DropPlace::Before | DropPlace::Into | DropPlace::After) => anchor,
        (Some(group), DropPlace::IntoEmpty) if r.tree().is_group(group) => {
            r.set_current(Some(group));
            return Place::IntoGroup(group);
        }
        (Some(anchor), DropPlace::IntoEmpty) => anchor,
        (_, DropPlace::End) | (None, _) => {
            r.set_current(None);
            return Place::AfterCurrent;
        }
    };
    r.set_current(Some(anchor));
    if drop_rules::paste_offset(place) == 0 {
        Place::BeforeCurrent
    } else {
        Place::AfterCurrent
    }
}

/// `insertRundownItem` for each dropped Library row, in order, as one undo
/// step ("Drag & Drop"). `make` builds the row for a Library item
/// (`RundownItemFactory::createWidget` plus the Library's drop channel and
/// layer); a type it does not know is skipped, as the original returned on a
/// null widget. A gateway type comes in as an entrance and its first exit.
/// Returns the rows that landed.
pub fn drop_library_items<C: RundownCommand>(
    r: &mut Rundown<C>,
    models: &[LibraryModel],
    anchor: Option<ItemId>,
    place: DropPlace,
    mut make: impl FnMut(&LibraryModel) -> Option<Item<C>>,
) -> Vec<ItemId> {
    r.begin_undo("Drag & Drop");
    let mut at = aim(r, anchor, place);
    let mut landed = Vec::new();
    for model in models {
        let Some(item) = make(model) else {
            continue;
        };
        if item.kind().is_gateway() {
            if let Some((entrance, exit)) = r.insert_gateway_pair(item, at) {
                landed.extend([entrance, exit]);
            }
        } else {
            landed.push(r.insert_item(item, at));
        }
        // The next one goes after this one, in the order they were dragged.
        at = match at {
            Place::IntoGroup(group) => Place::IntoGroup(group),
            _ => Place::AfterCurrent,
        };
    }
    open_drop_group(r, at);
    r.end_undo();
    landed
}

/// `insertPresetItem` at the drop: the preset's rows land where the cursor
/// aimed, as one undo step, and the selection moves one row down.
pub fn drop_preset<C: RundownCommand>(
    r: &mut Rundown<C>,
    items: &[ItemData<C>],
    anchor: Option<ItemId>,
    place: DropPlace,
    options: PasteOptions,
) {
    r.begin_undo("Drag & Drop");
    let at = aim(r, anchor, place);
    r.paste(items, at, options);
    r.select_item_below();
    open_drop_group(r, at);
    r.end_undo();
}

/// What a drop tells the operator, for the status bar. Empty when nothing
/// needs saying.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DropOutcome {
    /// The status bar message, or empty.
    pub notice: &'static str,
    /// Whether anything landed.
    pub landed: bool,
}

/// A drop of rows dragged inside the same rundown. `rows` are the dragged
/// rows (the selection when the drag began); `linked_clone` is Ctrl held at
/// the start. A move pastes a copy at the drop and removes the originals; a
/// Ctrl drag places linked clones of the rows that are not groups and keeps
/// the originals. One undo step either way.
pub fn drop_within<C: RundownCommand>(
    r: &mut Rundown<C>,
    rows: &[ItemId],
    anchor: Option<ItemId>,
    place: DropPlace,
    linked_clone: bool,
) -> DropOutcome {
    let rows: Vec<ItemId> = rows
        .iter()
        .copied()
        .filter(|&id| r.tree().contains(id))
        .collect();
    if rows.is_empty() {
        return DropOutcome::default();
    }
    r.begin_undo("Drag & Drop");
    r.select(rows.first().copied(), &rows);
    let outcome = if linked_clone {
        let sources = r.clone_sources();
        let at = aim(r, anchor, place);
        let placed = r.drop_linked_clones(&sources, at);
        open_drop_group(r, at);
        DropOutcome {
            notice: "",
            landed: !placed.is_empty(),
        }
    } else {
        let clip = r.copy_selected_items();
        let at = aim(r, anchor, place);
        r.paste(&clip.items, at, move_options());
        if r.last_paste_count() == 0 {
            DropOutcome {
                notice: drop_rules::nothing_landed_notice(),
                landed: false,
            }
        } else {
            r.select_item_below();
            open_drop_group(r, at);
            r.remove_dragged_rows(&rows);
            DropOutcome {
                notice: "",
                landed: true,
            }
        }
    };
    r.end_undo();
    outcome
}

/// A drop of rows dragged from another rundown: the other split pane or
/// another tab. The rows are pasted into `target` at the drop; then, unless
/// `source` is locked, they are taken from it. A locked source keeps them and
/// the operator is told it was a copy. With Ctrl the rows are linked clones of
/// the source's, which keeps its rows. A locked `target` takes nothing, with
/// the reason.
pub fn drop_between<C: RundownCommand>(
    source: &mut Rundown<C>,
    target: &mut Rundown<C>,
    rows: &[ItemId],
    anchor: Option<ItemId>,
    place: DropPlace,
    linked_clone: bool,
) -> DropOutcome {
    if !drop_rules::accepts(target.is_locked(), false, true) {
        return DropOutcome {
            notice: drop_rules::refusal_reason(target.is_locked(), false, true),
            landed: false,
        };
    }
    let rows: Vec<ItemId> = rows
        .iter()
        .copied()
        .filter(|&id| source.tree().contains(id))
        .collect();
    if rows.is_empty() {
        return DropOutcome::default();
    }
    source.select(rows.first().copied(), &rows);

    target.begin_undo("Drag & Drop");
    let outcome = if linked_clone {
        let sources = source.clone_sources();
        let at = aim(target, anchor, place);
        let placed = target.drop_linked_clones(&sources, at);
        open_drop_group(target, at);
        DropOutcome {
            notice: "",
            landed: !placed.is_empty(),
        }
    } else {
        let clip = source.copy_selected_items();
        let at = aim(target, anchor, place);
        target.paste(&clip.items, at, move_options());
        if target.last_paste_count() == 0 {
            DropOutcome {
                notice: drop_rules::nothing_landed_notice(),
                landed: false,
            }
        } else {
            target.select_item_below();
            open_drop_group(target, at);
            if drop_rules::removes_from_source(source.is_locked()) {
                source.begin_undo("Drag & Drop");
                source.remove_dragged_rows(&rows);
                source.end_undo();
                DropOutcome {
                    notice: "",
                    landed: true,
                }
            } else {
                DropOutcome {
                    notice: drop_rules::copied_notice(true),
                    landed: true,
                }
            }
        }
    };
    target.end_undo();
    outcome
}

/// Rows dropped from another program: the C++ client or a second Rust
/// window (`dropMimeData`, `application/rundown-item` with no drag source in
/// this program). `items` are the rows the other program put in the drag
/// (`copySelectedItems`'s XML, read by the caller). They land as a copy where
/// the drop was aimed, as one undo step, and the selection moves to the row
/// below, as a paste does. The other program keeps its rows.
///
/// The original lands there too, by a different road: with no source widget
/// of its own it takes the drop for a move inside its own tree, pastes the
/// clipboard and then deletes the rows selected in the rundown dropped on,
/// and a Ctrl drop clones its own selection instead of the dragged rows
/// (C++ known issues). Here nothing of the target's is removed and a Ctrl
/// drop is a copy: rows cannot stay linked to rows in another program.
pub fn drop_from_other_program<C: RundownCommand>(
    target: &mut Rundown<C>,
    items: &[ItemData<C>],
    allow_remote_triggering: Option<bool>,
    anchor: Option<ItemId>,
    place: DropPlace,
) -> DropOutcome {
    if !drop_rules::accepts(target.is_locked(), false, true) {
        return DropOutcome {
            notice: drop_rules::refusal_reason(target.is_locked(), false, true),
            landed: false,
        };
    }
    target.begin_undo("Drag & Drop");
    let at = aim(target, anchor, place);
    target.paste(
        items,
        at,
        PasteOptions {
            allow_remote_triggering,
            ..PasteOptions::default()
        },
    );
    let outcome = if target.last_paste_count() == 0 {
        DropOutcome {
            notice: drop_rules::nothing_landed_notice(),
            landed: false,
        }
    } else {
        target.select_item_below();
        open_drop_group(target, at);
        DropOutcome {
            notice: "",
            landed: true,
        }
    };
    target.end_undo();
    outcome
}

/// A moved row keeps its clone link (see the module's differences).
fn move_options() -> PasteOptions {
    PasteOptions {
        preserve_clone_links: true,
        ..PasteOptions::default()
    }
}

/// What landed in an empty group is shown: the group opens (`dropEvent`).
fn open_drop_group<C: RundownCommand>(r: &mut Rundown<C>, at: Place) {
    if let Place::IntoGroup(group) = at {
        if r.tree().contains(group) && !r.tree().children(Some(group)).is_empty() {
            r.set_expanded(group, true);
        }
    }
}

#[cfg(test)]
#[path = "drag_drop_tests.rs"]
mod tests;

//! Undo and redo properties of one rundown (item 354).
//!
//! Random edits run on a `Rundown<Command>` next to a model of what the
//! original records. The model is the C++ rule set:
//!
//! - every `UndoScope` operation (`beginUndoSnapshot`/`endUndoSnapshot`) and
//!   every Inspector edit (`InspectorUndo::commit` -> `pushSnapshotStep`) is
//!   one step, pushed only when `serializeTree()` before and after differ;
//! - the steps live on a `QUndoStack`: a push drops what was undone, and the
//!   oldest steps go once the undo limit is passed (`checkUndoLimit`);
//!   `setUndoLimit` is ignored while the stack holds steps;
//! - linked clones, Unlink and Paste Properties are no steps of their own
//!   (there is no `UndoScope` around them in `RundownTreeBaseWidget.cpp`).
//!
//! After every operation the stack's count, index and Undo/Redo labels must
//! be the model's, and after every Undo or Redo the rundown must save, byte
//! for byte, the text the model's step holds. The model's `QUndoStack` part is
//! checked against Qt itself in `undo_stack_vs_qt.rs`.
//!
//! The case count follows `PROPTEST_CASES` (default 256 here); the nightly
//! oracle job runs more.

use caspar_commands::item_types;
use caspar_commands::Command;
use caspar_rundown::item::Item;
use caspar_rundown::{file, Clipboard, CommandRundown, ItemId, TriggerBanks};
use proptest::prelude::*;

// ------------------------------------------------------------------ model

/// `QUndoStack` with `serializeTree` text as its states.
#[derive(Debug, Default)]
struct Model {
    steps: Vec<(String, String, String)>,
    index: usize,
    limit: usize,
}

impl Model {
    fn new(limit: usize) -> Self {
        Model {
            limit,
            ..Model::default()
        }
    }

    /// `pushSnapshotStep` / `endUndoSnapshot`: a step only when the text
    /// changed.
    fn record(&mut self, label: &str, before: &str, after: &str) {
        if before == after {
            return;
        }
        self.steps.truncate(self.index);
        self.steps
            .push((label.to_string(), before.to_string(), after.to_string()));
        self.index = self.steps.len();
        if self.limit > 0 && self.steps.len() > self.limit {
            let excess = self.steps.len() - self.limit;
            self.steps.drain(..excess);
            self.index -= excess;
        }
    }

    fn undo(&mut self) -> Option<&str> {
        if self.index == 0 {
            return None;
        }
        self.index -= 1;
        Some(&self.steps[self.index].1)
    }

    fn redo(&mut self) -> Option<&str> {
        if self.index == self.steps.len() {
            return None;
        }
        self.index += 1;
        Some(&self.steps[self.index - 1].2)
    }

    fn undo_text(&self) -> Option<&str> {
        self.index.checked_sub(1).map(|i| self.steps[i].0.as_str())
    }

    fn redo_text(&self) -> Option<&str> {
        self.steps.get(self.index).map(|s| s.0.as_str())
    }
}

// ------------------------------------------------------------------ operations

/// The Inspector fields an edit can touch.
#[derive(Clone, Copy, Debug)]
enum Field {
    Label,
    Channel,
    Videolayer,
    Delay,
    Note,
}

#[derive(Clone, Debug)]
enum Op {
    /// Click rows: the first is current, all are selected. Indices are taken
    /// modulo the rows the rundown has.
    Select(Vec<usize>),
    /// Rundown > Add Item of the type at this index of `item_types::ALL`.
    Insert(usize),
    Remove,
    ToggleDisable,
    Group,
    Ungroup,
    MoveUp,
    MoveDown,
    MoveOut,
    MoveInto,
    Copy,
    Cut,
    Paste,
    Duplicate,
    PasteProperties(bool),
    LinkedClone,
    Unlink,
    Absorb,
    Extract,
    /// An Inspector edit of the current row, committed at once (focus left
    /// the field).
    Edit(Field, i32),
    /// An Inspector edit left open: the next rundown operation commits it
    /// first (`s_beforeUndoStep`).
    EditOpen(Field, i32),
    Undo,
    Redo,
}

fn field() -> impl Strategy<Value = Field> {
    prop_oneof![
        Just(Field::Label),
        Just(Field::Channel),
        Just(Field::Videolayer),
        Just(Field::Delay),
        Just(Field::Note),
    ]
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        4 => prop::collection::vec(0usize..64, 1..4).prop_map(Op::Select),
        3 => (0usize..item_types::ALL.len()).prop_map(Op::Insert),
        1 => Just(Op::Remove),
        1 => Just(Op::ToggleDisable),
        1 => Just(Op::Group),
        1 => Just(Op::Ungroup),
        1 => Just(Op::MoveUp),
        1 => Just(Op::MoveDown),
        1 => Just(Op::MoveOut),
        1 => Just(Op::MoveInto),
        1 => Just(Op::Copy),
        1 => Just(Op::Cut),
        1 => Just(Op::Paste),
        1 => Just(Op::Duplicate),
        1 => any::<bool>().prop_map(Op::PasteProperties),
        1 => Just(Op::LinkedClone),
        1 => Just(Op::Unlink),
        1 => Just(Op::Absorb),
        1 => Just(Op::Extract),
        2 => (field(), 0i32..4).prop_map(|(f, v)| Op::Edit(f, v)),
        1 => (field(), 0i32..4).prop_map(|(f, v)| Op::EditOpen(f, v)),
        3 => Just(Op::Undo),
        2 => Just(Op::Redo),
    ]
}

/// The step label each recorded operation has in the original
/// (`UndoScope undo(this, "...")` in `RundownTreeBaseWidget.cpp` and
/// `RundownTreeWidget.cpp`; Absorb/Extract are steps in the port only, see
/// `rundown/absorb-extract-transforms-undo-steps`).
fn label(op: &Op) -> Option<&'static str> {
    Some(match op {
        Op::Insert(_) => "Add Item",
        Op::Remove | Op::Cut => "Remove Items",
        Op::ToggleDisable => "Toggle Disable Items",
        Op::Group => "Group Items",
        Op::Ungroup => "Ungroup Items",
        Op::MoveUp => "Move Up",
        Op::MoveDown => "Move Down",
        Op::MoveOut => "Move Out of Group",
        Op::MoveInto => "Move Into Group",
        Op::Paste => "Paste Items",
        Op::Duplicate => "Duplicate Items",
        Op::Absorb => "Absorb Transforms",
        Op::Extract => "Extract Transforms",
        _ => return None,
    })
}

// ------------------------------------------------------------------ the run

struct Run {
    rundown: CommandRundown,
    model: Model,
    clipboard: Option<Clipboard<Command>>,
    /// An Inspector capture left open: its label and the text before it.
    open_capture: Option<(String, String)>,
    /// Labels of recorded steps, in order, for the reports.
    trail: Vec<String>,
}

/// `InspectorUndo::commit`'s step name: "Edit <label>", the name when the
/// label is empty, bare "Edit" with neither.
fn edit_label(item: &Item<Command>) -> String {
    let name = if item.label.is_empty() {
        &item.name
    } else {
        &item.label
    };
    if name.is_empty() {
        "Edit".to_string()
    } else {
        format!("Edit {name}")
    }
}

fn apply_field(item: &mut Item<Command>, field: Field, value: i32) {
    match field {
        Field::Label => item.label = format!("Row {value}"),
        Field::Channel => item.command.base_mut().set_channel(value + 1),
        Field::Videolayer => item.command.base_mut().set_videolayer(value * 10),
        Field::Delay => item.command.base_mut().set_delay(value * 40),
        Field::Note => item.command.base_mut().set_note(&format!("note {value}")),
    }
}

impl Run {
    fn new(initial: &[usize], limit: usize) -> Self {
        let mut rundown = CommandRundown::new(TriggerBanks::default());
        let mut counter = 0u64;
        rundown.set_uuid_source(move || {
            counter += 1;
            format!("{{00000000-0000-0000-0000-{counter:012}}}")
        });
        for &t in initial {
            let item = file::new_item(item_types::ALL[t % item_types::ALL.len()]).unwrap();
            let end = rundown.tree().child_count(None);
            rundown.tree_mut().insert(None, end, item);
        }
        assert!(rundown.set_undo_limit(limit));
        Run {
            rundown,
            model: Model::new(limit),
            clipboard: None,
            open_capture: None,
            trail: Vec::new(),
        }
    }

    fn xml(&self) -> String {
        self.rundown.snapshot_xml()
    }

    fn rows(&self) -> Vec<ItemId> {
        self.rundown.tree().all()
    }

    /// `s_beforeUndoStep` / the window's commit before Undo and Redo: an open
    /// Inspector edit becomes its own step first.
    fn commit_capture(&mut self) {
        if let Some((label, before)) = self.open_capture.take() {
            self.rundown.commit_edit_capture();
            let after = self.xml();
            if before != after {
                self.trail.push(label.clone());
            }
            self.model.record(&label, &before, &after);
        }
    }

    fn step(&mut self, op: &Op) -> Result<(), TestCaseError> {
        // Every operation that opens an undo step commits an open capture
        // first; so do Undo and Redo (the window's InspectorUndo override).
        if label(op).is_some()
            || matches!(op, Op::Undo | Op::Redo | Op::Edit(..) | Op::EditOpen(..))
        {
            self.commit_capture();
        }
        let before = self.xml();
        match op {
            Op::Select(picks) => {
                let rows = self.rows();
                if !rows.is_empty() {
                    let chosen: Vec<ItemId> = picks.iter().map(|p| rows[p % rows.len()]).collect();
                    self.rundown.select(Some(chosen[0]), &chosen);
                }
            }
            Op::Insert(t) => {
                let item = file::new_item(item_types::ALL[*t]).unwrap();
                self.rundown
                    .insert_item(item, caspar_rundown::Place::AfterCurrent);
            }
            Op::Remove => self.rundown.remove_selected_items(),
            Op::ToggleDisable => self.rundown.toggle_disable_selected_items(),
            Op::Group => {
                let group = file::new_item(item_types::GROUP).unwrap().command;
                self.rundown.group_items(group);
            }
            Op::Ungroup => self.rundown.ungroup_items(),
            Op::MoveUp => self.rundown.move_item_up(),
            Op::MoveDown => self.rundown.move_item_down(),
            Op::MoveOut => self.rundown.move_item_out_of_group(),
            Op::MoveInto => self.rundown.move_item_into_group(),
            Op::Copy => self.clipboard = Some(self.rundown.copy_selected_items()),
            Op::Cut => self.clipboard = Some(self.rundown.cut_selected_items()),
            Op::Paste => {
                if let Some(mut clipboard) = self.clipboard.take() {
                    self.rundown.paste_clipboard(&mut clipboard);
                    self.clipboard = Some(clipboard);
                } else {
                    // Nothing to paste: the original opens no step.
                    return self.check(op, &before);
                }
            }
            Op::Duplicate => self.rundown.duplicate_selected_items(),
            Op::PasteProperties(keep_data) => {
                if let Some(clipboard) = &self.clipboard {
                    self.rundown.paste_item_properties(clipboard, *keep_data);
                }
            }
            Op::LinkedClone => {
                self.rundown.create_linked_clone();
            }
            Op::Unlink => {
                self.rundown.unlink_clone();
            }
            Op::Absorb => {
                self.rundown.absorb_transforms();
            }
            Op::Extract => {
                self.rundown.extract_transforms();
            }
            Op::Edit(field, value) | Op::EditOpen(field, value) => {
                let Some(current) = self.rundown.current() else {
                    return self.check(op, &before);
                };
                if !self.rundown.tree().contains(current) {
                    return self.check(op, &before);
                }
                let description = edit_label(self.rundown.tree().item(current));
                self.rundown.begin_edit_capture(&description);
                apply_field(
                    &mut self.rundown.tree_mut().node_mut(current).item,
                    *field,
                    *value,
                );
                if matches!(op, Op::EditOpen(..)) {
                    self.open_capture = Some((description, before));
                    return self.check(op, &self.xml());
                }
                self.rundown.commit_edit_capture();
                let after = self.xml();
                if before != after {
                    self.trail.push(description.clone());
                }
                self.model.record(&description, &before, &after);
                return self.check(op, &after);
            }
            Op::Undo => {
                let expected = self.model.undo().map(str::to_string);
                let did = self.rundown.undo();
                prop_assert_eq!(did, expected.is_some(), "Undo did {} the model's", did);
                if let Some(text) = expected {
                    prop_assert_eq!(self.xml(), text, "Undo restores the step's before-text");
                }
                return self.check(op, &self.xml());
            }
            Op::Redo => {
                let expected = self.model.redo().map(str::to_string);
                let did = self.rundown.redo();
                prop_assert_eq!(did, expected.is_some(), "Redo did {} the model's", did);
                if let Some(text) = expected {
                    prop_assert_eq!(self.xml(), text, "Redo restores the step's after-text");
                }
                return self.check(op, &self.xml());
            }
        }
        let after = self.xml();
        if let Some(label) = label(op) {
            if before != after {
                self.trail.push(label.to_string());
            }
            self.model.record(label, &before, &after);
        }
        self.check(op, &after)
    }

    /// The stack is the model's.
    fn check(&self, op: &Op, _after: &str) -> Result<(), TestCaseError> {
        let stack = self.rundown.undo_stack();
        prop_assert_eq!(
            (
                stack.count(),
                stack.index(),
                stack.undo_text(),
                stack.redo_text()
            ),
            (
                self.model.steps.len(),
                self.model.index,
                self.model.undo_text(),
                self.model.redo_text()
            ),
            "after {:?} (steps so far: {:?})",
            op,
            self.trail
        );
        Ok(())
    }

    /// Undo everything there is, checking each state on the way.
    fn undo_all(&mut self) -> Result<(), TestCaseError> {
        self.commit_capture();
        while self.rundown.undo_stack().can_undo() {
            self.step(&Op::Undo)?;
        }
        Ok(())
    }

    fn redo_all(&mut self) -> Result<(), TestCaseError> {
        while self.rundown.undo_stack().can_redo() {
            self.step(&Op::Redo)?;
        }
        Ok(())
    }
}

fn save(rundown: &CommandRundown) -> Vec<u8> {
    rundown.save_xml(false, "")
}

/// Operations that are steps (or nothing at all), with no silent edit: undo
/// all of them returns the rundown exactly.
fn recorded_op() -> impl Strategy<Value = Op> {
    op().prop_filter("records a step or changes nothing", |op| {
        !matches!(
            op,
            Op::PasteProperties(_) | Op::LinkedClone | Op::Unlink | Op::Undo | Op::Redo
        )
    })
}

fn cases() -> u32 {
    std::env::var("PROPTEST_CASES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(256)
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: cases(),
        max_shrink_iters: 4096,
        // `recorded_op` throws ops away, several per case, so the default
        // 65,536 rejects ran out after about 10,000 cases; the nightly
        // (concurrency.yml) runs 20,000.
        max_local_rejects: cases().saturating_mul(64),
        ..ProptestConfig::default()
    })]

    /// Any edits, then Undo until there is nothing to undo: the rundown saves
    /// the bytes it saved before the first edit. Redo all: the bytes after
    /// the last. No limit, so every step is kept.
    #[test]
    fn undo_all_returns_the_original_bytes_and_redo_all_the_final(
        initial in prop::collection::vec(0usize..46, 0..8),
        ops in prop::collection::vec(recorded_op(), 0..40),
    ) {
        let mut run = Run::new(&initial, 0);
        let original = save(&run.rundown);
        for op in &ops {
            run.step(op)?;
        }
        run.commit_capture();
        let last = save(&run.rundown);

        run.undo_all()?;
        let undone = save(&run.rundown);
        prop_assert_eq!(
            String::from_utf8_lossy(&undone),
            String::from_utf8_lossy(&original),
            "undo all after {:?}", run.trail
        );
        run.redo_all()?;
        let redone = save(&run.rundown);
        prop_assert_eq!(
            String::from_utf8_lossy(&redone),
            String::from_utf8_lossy(&last),
            "redo all after {:?}", run.trail
        );
    }

    /// Anything at all, Undo and Redo in between, silent edits included: the
    /// stack follows the model after every operation and each Undo/Redo
    /// lands on the text the model's step holds.
    #[test]
    fn the_stack_follows_the_qundostack_model(
        initial in prop::collection::vec(0usize..46, 0..8),
        limit in prop_oneof![Just(0usize), 1usize..6, Just(50usize)],
        ops in prop::collection::vec(op(), 0..60),
    ) {
        let mut run = Run::new(&initial, limit);
        for op in &ops {
            run.step(op)?;
        }
        run.undo_all()?;
        run.redo_all()?;
    }

    /// With an undo limit of `limit`, undo all after `n` steps lands on the
    /// rundown as it was after step `n - limit`: the oldest steps are the
    /// ones that went.
    #[test]
    fn the_limit_drops_the_oldest_steps(
        limit in 1usize..6,
        inserts in prop::collection::vec(0usize..46, 1..15),
    ) {
        let mut run = Run::new(&[], limit);
        let mut states = vec![save(&run.rundown)];
        for &t in &inserts {
            run.step(&Op::Insert(t))?;
            states.push(save(&run.rundown));
        }
        let n = inserts.len();
        prop_assert_eq!(run.rundown.undo_stack().count(), n.min(limit));
        run.undo_all()?;
        let oldest_kept = n.saturating_sub(limit);
        prop_assert_eq!(&save(&run.rundown), &states[oldest_kept]);
        // And a new limit is not taken while steps remain (Qt warns and
        // ignores it), so the stack stays as it was.
        prop_assert!(!run.rundown.set_undo_limit(limit + 1));
        prop_assert_eq!(run.rundown.undo_stack().limit(), limit);
    }
}

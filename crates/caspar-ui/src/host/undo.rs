//! Edit > Undo and Redo across the window: one undo history per rundown,
//! shared by the Inspector, the rundown's own edits and preset applies.
//!
//! In the original every rundown (`RundownTreeBaseWidget`) owns a
//! `QUndoStack`, and the `QUndoGroup` in `RundownWidget` makes the active
//! tab's stack the one Edit > Undo and Redo act on. What goes on a stack:
//!
//! | Where | Step | Here |
//! |---|---|---|
//! | Rundown operations (`UndoScope`): move, group, ungroup, remove, duplicate, paste, add, toggle disable, drag and drop | `"Move Up"`, `"Group Items"`, `"Paste Items"`, `"Drag & Drop"`, ... | `caspar_rundown::Rundown`'s `begin_undo`/`end_undo`, reached through the rundown panel ([`crate::rundown_vm`]) |
//! | A preset from the Library (`insertPresetItem` -> `pasteXml`) | `"Paste Items"` | the rundown's paste |
//! | The Inspector (`InspectorUndo`) | `"Edit <item>"`, one per field | [`crate::host::inspector`] over the rundown's edit capture |
//! | Find and Replace | `Replace "<text>"` | caspar-ops on the rundown ([`crate::host::ops`]) |
//!
//! This module is the window's side of it:
//!
//! - [`undo`] and [`redo`] are Edit > Undo / Redo and Ctrl+Z / Ctrl+Y. The
//!   Inspector edit in progress is recorded first, as `InspectorUndo`'s
//!   `ShortcutOverride` filter does, so Undo takes back that edit rather than
//!   the step before it (`Rundown::undo` would otherwise drop it as stale,
//!   `s_beforeRestore`).
//! - [`about_to_show_edit_menu`] is `editMenu`'s `aboutToShow` ->
//!   `InspectorUndo::commit`: the Undo the menu offers is that edit.
//! - [`menu_state`] is what `QUndoGroup::createUndoAction(this, "Undo")` and
//!   `createRedoAction(this, "Redo")` keep the two entries at: enabled while
//!   the stack can undo / redo, and labelled `"Undo <step>"` /
//!   `"Redo <step>"` (`QUndoAction::setPrefixedText`).
//! - [`limit_from_config`] and [`set_limit`] are `UndoHistoryLimit`: read when
//!   a rundown is made, and `undoLimitChanged` from Settings. As in Qt, a new
//!   limit only reaches a rundown whose stack is still empty
//!   (`QUndoStack::setUndoLimit` warns and keeps the old one otherwise).
//!
//! [`undo`], [`redo`] and [`window_menu_state`] act on the undo group's
//! active stack, [`CoreRundownVm::undo_tab`]
//! (`caspar_rundown_tabs::Workspace::undo_tab`), which is not always the tab
//! in front: a rundown made for the other split pane takes it, and so does a
//! drop or tab move only where the original moved it.

use caspar_panel_inspector::undo::step_description;
use caspar_rundown::undo::UndoStack;
use caspar_rundown::{Rundown, RundownCommand};

use crate::config::Config;
use crate::menu::Command;
use crate::rundown_vm::CoreRundownVm;

type Cmd = caspar_commands::Command;

/// The prefix `MainWindow` hands `createUndoAction`.
pub const UNDO_PREFIX: &str = "Undo";
/// The prefix `MainWindow` hands `createRedoAction`.
pub const REDO_PREFIX: &str = "Redo";

/// `QUndoAction::setPrefixedText` with a prefix and no default text: the
/// prefix, a space and the step's text, or the prefix alone when the text is
/// empty (nothing to undo).
pub fn action_text(prefix: &str, text: Option<&str>) -> String {
    match text {
        Some(text) if !text.is_empty() => format!("{prefix} {text}"),
        _ => prefix.to_string(),
    }
}

/// Edit > Undo and Edit > Redo for a stack: (entry, enabled, label).
pub fn menu_state<S>(stack: &UndoStack<S>) -> [(Command, bool, String); 2] {
    [
        (
            Command::Undo,
            stack.can_undo(),
            action_text(UNDO_PREFIX, stack.undo_text()),
        ),
        (
            Command::Redo,
            stack.can_redo(),
            action_text(REDO_PREFIX, stack.redo_text()),
        ),
    ]
}

/// Edit > Undo and Redo with no rundown to act on (the group has no active
/// stack): both off, bare labels.
pub fn no_rundown_menu_state() -> [(Command, bool, String); 2] {
    [
        (Command::Undo, false, UNDO_PREFIX.to_string()),
        (Command::Redo, false, REDO_PREFIX.to_string()),
    ]
}

/// The limit a new rundown's stack starts with (`RundownTreeBaseWidget`'s
/// constructor reads `UndoHistoryLimit`).
pub fn limit_from_config(config: &Config) -> usize {
    UndoStack::<()>::limit_from_setting(config.get("UndoHistoryLimit"))
}

/// `undoLimitChanged(int)` -> `QUndoStack::setUndoLimit`. Zero or less is no
/// limit, as in Qt. Returns whether the rundown took it: Qt keeps the old
/// limit while the stack holds any step.
pub fn set_limit<C: RundownCommand>(rundown: &mut Rundown<C>, limit: i32) -> bool {
    rundown.set_undo_limit(limit.max(0) as usize)
}

/// Records the Inspector edit in progress on the rundown, if there is one,
/// named after the current row (`InspectorUndo::commit`). Returns whether a
/// capture was open.
pub fn commit_inspector_edit(vm: &mut CoreRundownVm) -> bool {
    let r = vm.rundown();
    if !r.has_edit_capture() {
        return false;
    }
    let label = r.current().filter(|&id| r.tree().contains(id)).map(|id| {
        let item = r.tree().item(id);
        (item.label.clone(), item.name.clone())
    });
    let description = step_description(label);
    vm.edit(|r| r.commit_edit_capture_as(&description));
    true
}

/// Records an Inspector edit left open on a tab that is no longer in
/// front: the tab switch ended the gesture, as the original's
/// `rundownItemSelected` from the new tab commits it. Each is named after
/// its own tab's current row. Returns how many were recorded.
pub fn commit_inspector_edits_behind(vm: &mut CoreRundownVm) -> usize {
    let front = vm.active_tab();
    let open: Vec<_> = vm
        .tab_ids()
        .into_iter()
        .filter(|&tab| Some(tab) != front)
        .filter(|&tab| vm.rundown_of(tab).is_some_and(|r| r.has_edit_capture()))
        .collect();
    for &tab in &open {
        let Some(r) = vm.rundown_of(tab) else {
            continue;
        };
        let label = r.current().filter(|&id| r.tree().contains(id)).map(|id| {
            let item = r.tree().item(id);
            (item.label.clone(), item.name.clone())
        });
        let description = step_description(label);
        vm.edit_tab(tab, |r| r.commit_edit_capture_as(&description));
    }
    open.len()
}

/// `editMenu`'s `aboutToShow` -> `InspectorUndo::commit`.
pub fn about_to_show_edit_menu(vm: &mut CoreRundownVm) {
    commit_inspector_edit(vm);
}

/// Edit > Undo on the undo group's active stack. Returns whether a step was
/// taken back.
pub fn undo(vm: &mut CoreRundownVm) -> bool {
    commit_inspector_edit(vm);
    on_undo_tab(vm, |r| r.undo())
}

/// Edit > Redo on the undo group's active stack. Returns whether a step was
/// applied again.
pub fn redo(vm: &mut CoreRundownVm) -> bool {
    commit_inspector_edit(vm);
    on_undo_tab(vm, |r| r.redo())
}

/// Runs `f` on the undo tab's rundown; false with no undo tab (the group
/// has no active stack, so the actions are off).
fn on_undo_tab(vm: &mut CoreRundownVm, f: impl FnOnce(&mut Rundown<Cmd>) -> bool) -> bool {
    let Some(tab) = vm.undo_tab() else {
        return false;
    };
    let done = vm.rundown_of_mut(tab).is_some_and(f);
    vm.settle();
    done
}

/// Edit > Undo and Redo in the window: the undo tab's stack, or both off
/// when the group has no active stack.
pub fn window_menu_state(vm: &CoreRundownVm) -> [(Command, bool, String); 2] {
    match vm.undo_tab().and_then(|tab| vm.rundown_of(tab)) {
        Some(r) => menu_state(r.undo_stack()),
        None => no_rundown_menu_state(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::commands;
    use crate::hosted::{HostedPanels, ShellHost, TimedLocks};
    use crate::services::{Services, WindowEvent};
    use crate::shell::Shell;
    use caspar_common::drop_rules::Place as ViewPlace;
    use caspar_panel_inspector::host::{InspectorHost, Value};
    use caspar_panel_rundown::keys::KeyCommand;
    use caspar_panel_rundown::model::{DragPayload, ItemId as ViewId};
    use caspar_panel_rundown::{RundownAction, RundownViewModel};
    use caspar_rundown::{Item, ItemData, ItemId, Place};
    use chrono::TimeZone;
    use eframe::egui;

    type Cmd = caspar_commands::Command;

    /// The panel's id of the tab in front.
    fn tab(hosted: &HostedPanels) -> caspar_panel_rundown::model::TabId {
        caspar_panel_rundown::model::TabId(hosted.rundown.model.active_tab().expect("a tab").0)
    }

    fn row(kind: &str, label: &str, device: &str) -> Item<Cmd> {
        crate::rundown_vm::new_item(kind, label, label, device).expect("a known type")
    }

    fn host<'a>(shell: &'a mut Shell, timed: &'a mut TimedLocks) -> ShellHost<'a> {
        ShellHost {
            shell,
            services: None,
            writes: Vec::new(),
            servers: Vec::new(),
            timed_locks: timed,
            now: chrono::Utc.timestamp_millis_opt(1_000).unwrap(),
            help: None,
            server_downloads: Vec::new(),
            server_configs: Vec::new(),
            sheets: None,
        }
    }

    /// The window as the menus and panels see it: a shell, the hosted panels
    /// on a rundown of three rows (the first current), nothing undoable yet.
    fn window() -> (Shell, HostedPanels, Vec<ItemId>) {
        let shell = Shell::new(Config::schema_defaults(), false);
        let mut hosted = HostedPanels::new(&shell.config, None, false);
        let ids = hosted.rundown.model.edit(|r| {
            let rows = [
                ("MOVIE", "Opening titles"),
                ("STILL", "Logo"),
                ("MOVIE", "Closing"),
            ];
            let ids: Vec<ItemId> = rows
                .iter()
                .map(|(kind, label)| {
                    r.insert_item(row(kind, label, "Studio A"), Place::AfterCurrent)
                })
                .collect();
            r.select(Some(ids[0]), &ids[..1]);
            ids
        });
        (shell, hosted, ids)
    }

    fn menu(shell: &mut Shell, hosted: &mut HostedPanels, command: Command) -> bool {
        shell.run(command);
        commands::run(command, shell, hosted, None)
    }

    fn stack(hosted: &HostedPanels) -> &UndoStack<caspar_rundown::Snapshot<Cmd>> {
        hosted.rundown.model.rundown().undo_stack()
    }

    fn labels(hosted: &HostedPanels) -> Vec<String> {
        let tree = hosted.rundown.model.rundown().tree();
        tree.all()
            .into_iter()
            .map(|id| tree.item(id).label.clone())
            .collect()
    }

    /// The video layer of the row labelled `label`.
    fn layer_of(hosted: &HostedPanels, label: &str) -> i32 {
        let tree = hosted.rundown.model.rundown().tree();
        let id = tree
            .all()
            .into_iter()
            .find(|&id| tree.item(id).label == label)
            .expect("row");
        caspar_rundown::RundownCommand::videolayer(tree.command(id))
    }

    fn select_label(hosted: &mut HostedPanels, label: &str) {
        hosted.rundown.model.edit(|r| {
            let tree = r.tree();
            let id = tree
                .all()
                .into_iter()
                .find(|&id| tree.item(id).label == label)
                .expect("row");
            r.select(Some(id), &[id]);
        });
    }

    fn key(hosted: &mut HostedPanels, command: KeyCommand) {
        let tab = tab(hosted);
        hosted.rundown.model.apply(RundownAction::Key {
            tab,
            command,
            held: None,
        });
    }

    /// One Inspector gesture on a field: a press on it, then the writes.
    fn inspector_edit(
        shell: &mut Shell,
        hosted: &mut HostedPanels,
        field: &str,
        write: impl FnOnce(&mut dyn InspectorHost),
    ) {
        let mut timed = TimedLocks::new();
        let mut h = host(shell, &mut timed);
        hosted.inspector.field_gesture(
            &mut hosted.rundown.model,
            &mut h,
            egui::Id::NULL.with(field),
            write,
        );
    }

    fn current(hosted: &HostedPanels) -> u64 {
        hosted.rundown.model.rundown().current().unwrap().raw()
    }

    #[test]
    fn action_text_is_qts_prefixed_text() {
        assert_eq!(action_text("Undo", None), "Undo");
        assert_eq!(action_text("Undo", Some("")), "Undo");
        assert_eq!(action_text("Undo", Some("Move Up")), "Undo Move Up");
        assert_eq!(action_text("Redo", Some("Edit Logo")), "Redo Edit Logo");
    }

    // difference: ui/edit-undo-redo-rundown-copy-paste
    #[test]
    fn the_menu_follows_the_stack() {
        let mut shell = Shell::new(Config::schema_defaults(), false);
        let mut hosted2 = HostedPanels::new(&shell.config, None, false);
        assert_eq!(
            menu_state(stack(&hosted2)),
            [
                (Command::Undo, false, "Undo".to_string()),
                (Command::Redo, false, "Redo".to_string()),
            ]
        );
        hosted2
            .rundown
            .model
            .edit(|r| r.insert_item(row("MOVIE", "A", ""), Place::AfterCurrent));
        assert_eq!(
            menu_state(stack(&hosted2)),
            [
                (Command::Undo, true, "Undo Add Item".to_string()),
                (Command::Redo, false, "Redo".to_string()),
            ]
        );
        assert!(menu(&mut shell, &mut hosted2, Command::Undo));
        assert_eq!(
            menu_state(stack(&hosted2)),
            [
                (Command::Undo, false, "Undo".to_string()),
                (Command::Redo, true, "Redo Add Item".to_string()),
            ]
        );
    }

    /// Rundown edits through the panel, an Inspector edit and a preset apply
    /// go on one history, and Edit > Undo / Redo walk it in order.
    #[test]
    fn inspector_rundown_and_preset_steps_share_one_history() {
        let (mut shell, mut hosted, ids) = window();
        let base = stack(&hosted).count();

        // Rundown edits from the panel's keys.
        key(&mut hosted, KeyCommand::MoveDown);
        assert_eq!(labels(&hosted), ["Logo", "Opening titles", "Closing"]);
        hosted
            .rundown
            .model
            .edit(|r| r.select(Some(ids[1]), &ids[..2]));
        key(&mut hosted, KeyCommand::Group);
        assert_eq!(stack(&hosted).undo_text(), Some("Group Items"));

        // An Inspector edit on the current row.
        hosted
            .rundown
            .model
            .edit(|r| r.select(Some(ids[2]), &ids[2..]));
        let closing = current(&hosted);
        inspector_edit(&mut shell, &mut hosted, "videolayer", |h| {
            h.set(closing, "videolayer", Value::Int(20));
        });
        // Not a step until the gesture ends.
        assert_eq!(stack(&hosted).undo_text(), Some("Group Items"));

        // A preset from the Library is pasted into the rundown
        // (`insertPresetItem` -> `pasteXml`): the edit is recorded first.
        let preset = vec![ItemData::leaf(row("STILL", "Bug", ""))];
        hosted
            .rundown
            .model
            .edit(|r| r.paste(&preset, Place::AfterCurrent, Default::default()));
        assert_eq!(stack(&hosted).count(), base + 4);
        assert_eq!(stack(&hosted).undo_text(), Some("Paste Items"));
        assert_eq!(layer_of(&hosted, "Closing"), 20);
        assert!(labels(&hosted).contains(&"Bug".to_string()));

        // Remove through the panel.
        select_label(&mut hosted, "Bug");
        key(&mut hosted, KeyCommand::Remove);
        assert_eq!(stack(&hosted).undo_text(), Some("Remove Items"));
        assert!(!labels(&hosted).contains(&"Bug".to_string()));

        // Undo walks back each step, newest first.
        let mut undone = Vec::new();
        while stack(&hosted).can_undo() && stack(&hosted).count() - stack(&hosted).index() < 5 {
            undone.push(stack(&hosted).undo_text().unwrap().to_string());
            assert!(menu(&mut shell, &mut hosted, Command::Undo));
        }
        assert_eq!(
            undone,
            [
                "Remove Items",
                "Paste Items",
                "Edit Closing",
                "Group Items",
                "Move Down"
            ]
        );
        assert_eq!(labels(&hosted), ["Opening titles", "Logo", "Closing"]);
        assert_eq!(layer_of(&hosted, "Closing"), 10);

        // And Redo brings them back in order.
        for _ in 0..5 {
            assert!(menu(&mut shell, &mut hosted, Command::Redo));
        }
        assert_eq!(layer_of(&hosted, "Closing"), 20);
        assert!(!labels(&hosted).contains(&"Bug".to_string()));
        assert_eq!(stack(&hosted).undo_text(), Some("Remove Items"));
        assert!(!stack(&hosted).can_redo());
    }

    /// Ctrl+Z / Edit > Undo while a field is being worked on takes back that
    /// edit, not the step before it, and does not lose it.
    #[test]
    fn undo_during_an_inspector_edit_takes_back_that_edit() {
        let (mut shell, mut hosted, _) = window();
        key(&mut hosted, KeyCommand::MoveDown);
        let opening = current(&hosted);
        inspector_edit(&mut shell, &mut hosted, "videolayer", |h| {
            h.set(opening, "videolayer", Value::Int(20));
        });
        assert!(hosted.rundown.model.rundown().has_edit_capture());

        assert!(menu(&mut shell, &mut hosted, Command::Undo));
        assert_eq!(layer_of(&hosted, "Opening titles"), 10);
        assert_eq!(labels(&hosted), ["Logo", "Opening titles", "Closing"]);
        assert_eq!(stack(&hosted).undo_text(), Some("Move Down"));
        assert_eq!(stack(&hosted).redo_text(), Some("Edit Opening titles"));

        assert!(menu(&mut shell, &mut hosted, Command::Redo));
        assert_eq!(layer_of(&hosted, "Opening titles"), 20);

        // The Inspector carries on after the rundown was rebuilt: the next
        // gesture on the same field is a step of its own.
        // The rebuilt rundown has new rows; pick the row again.
        select_label(&mut hosted, "Opening titles");
        let again = current(&hosted);
        inspector_edit(&mut shell, &mut hosted, "videolayer", |h| {
            h.set(again, "videolayer", Value::Int(30));
        });
        about_to_show_edit_menu(&mut hosted.rundown.model);
        assert_eq!(stack(&hosted).count() - stack(&hosted).index(), 0);
        assert_eq!(layer_of(&hosted, "Opening titles"), 30);
        assert_eq!(
            menu_state(stack(&hosted)),
            [
                (Command::Undo, true, "Undo Edit Opening titles".to_string()),
                (Command::Redo, false, "Redo".to_string()),
            ]
        );
        assert!(menu(&mut shell, &mut hosted, Command::Undo));
        assert_eq!(layer_of(&hosted, "Opening titles"), 20);
    }

    // difference: ui/edit-undo-redo-rundown-copy-paste
    /// Opening the Edit menu records the gesture in progress, so the Undo it
    /// offers is that edit.
    #[test]
    fn opening_the_edit_menu_records_the_edit_in_progress() {
        let (mut shell, mut hosted, _) = window();
        let opening = current(&hosted);
        let before = stack(&hosted).count();
        inspector_edit(&mut shell, &mut hosted, "videolayer", |h| {
            h.set(opening, "videolayer", Value::Int(20));
        });
        assert_eq!(stack(&hosted).count(), before);
        about_to_show_edit_menu(&mut hosted.rundown.model);
        assert_eq!(stack(&hosted).count(), before + 1);
        assert_eq!(menu_state(stack(&hosted))[0].2, "Undo Edit Opening titles");
        // Nothing open: opening it again adds nothing.
        about_to_show_edit_menu(&mut hosted.rundown.model);
        assert_eq!(stack(&hosted).count(), before + 1);
    }

    /// A drag inside the rundown is one "Drag & Drop" step: undo puts the
    /// rows back where they were, redo moves them again.
    #[test]
    fn a_drag_in_the_rundown_is_one_step() {
        let (mut shell, mut hosted, _) = window();
        let ids: Vec<u64> = hosted
            .rundown
            .model
            .rundown()
            .tree()
            .top_level()
            .iter()
            .map(|id| id.raw())
            .collect();
        let before = stack(&hosted).count();
        let tab = tab(&hosted);
        hosted.rundown.model.apply(RundownAction::Drop {
            tab,
            payload: DragPayload::RundownItems {
                source: tab,
                items: vec![ViewId(ids[0])],
                linked_clone: false,
            },
            anchor: Some(ViewId(ids[2])),
            place: ViewPlace::After,
        });
        assert_eq!(labels(&hosted), ["Logo", "Closing", "Opening titles"]);
        assert_eq!(stack(&hosted).count(), before + 1);
        assert_eq!(stack(&hosted).undo_text(), Some("Drag & Drop"));
        assert!(menu(&mut shell, &mut hosted, Command::Undo));
        assert_eq!(labels(&hosted), ["Opening titles", "Logo", "Closing"]);
        assert!(menu(&mut shell, &mut hosted, Command::Redo));
        assert_eq!(labels(&hosted), ["Logo", "Closing", "Opening titles"]);
    }

    #[test]
    fn the_limit_comes_from_settings() {
        let mut config = Config::schema_defaults();
        config.set("UndoHistoryLimit", "");
        assert_eq!(limit_from_config(&config), 50);
        config.set("UndoHistoryLimit", "12");
        assert_eq!(limit_from_config(&config), 12);
        let hosted = HostedPanels::new(&config, None, false);
        assert_eq!(stack(&hosted).limit(), 12);
    }

    /// With the limit at 10, the eleventh step drops the oldest one.
    #[test]
    fn the_limit_caps_the_history() {
        let mut config = Config::schema_defaults();
        config.set("UndoHistoryLimit", "10");
        let shell = Shell::new(config, false);
        let mut hosted = HostedPanels::new(&shell.config, None, false);
        for i in 0..11 {
            let label = format!("Row {i}");
            hosted
                .rundown
                .model
                .edit(|r| r.insert_item(row("MOVIE", &label, ""), Place::AfterCurrent));
        }
        assert_eq!(stack(&hosted).count(), 10);
        let mut shell = shell;
        while menu(&mut shell, &mut hosted, Command::Undo) && stack(&hosted).can_undo() {}
        assert_eq!(labels(&hosted), ["Row 0"], "the first Add Item is gone");
    }

    /// Settings > Undo history limit reaches the window as
    /// `undoLimitChanged`; a rundown with nothing to undo takes it, one with
    /// steps keeps its limit (`QUndoStack::setUndoLimit`).
    #[test]
    fn a_limit_changed_in_settings_reaches_the_rundown() {
        let mut services =
            Services::start(&caspar_core::client::DatabaseSource::Memory).expect("database");
        services
            .core
            .events
            .fire(caspar_core::events::Event::UndoLimitChanged { limit: 30 });
        let events = services.window_events();
        assert!(events.contains(&WindowEvent::UndoLimit(30)), "{events:?}");

        let mut empty = Rundown::<Cmd>::default();
        assert!(set_limit(&mut empty, 30));
        assert_eq!(empty.undo_stack().limit(), 30);
        assert!(set_limit(&mut empty, -1));
        assert_eq!(empty.undo_stack().limit(), 0, "negative is no limit");

        let (_, mut hosted, _) = window();
        assert!(stack(&hosted).can_undo());
        assert!(!hosted.rundown.model.edit(|r| set_limit(r, 30)));
        assert_eq!(stack(&hosted).limit(), 50);
    }
}

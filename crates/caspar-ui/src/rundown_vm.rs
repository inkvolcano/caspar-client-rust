//! The rundown panel's model over the real rundown logic (`caspar-rundown`).
//!
//! [`CoreRundownVm`] keeps one [`Rundown`] and turns it into the
//! [`RundownView`] the panel draws, and the panel's [`RundownAction`]s into
//! calls on the rundown. The editing the rundown crate already does (select,
//! expand, remove, duplicate, copy, cut, paste, group, move, used marks, lock,
//! undo) goes through it; what still waits for another port (file I/O, more
//! tabs, split view, playout over a device) is reported in the status bar.
//!
//! The rows carry the real commands (`caspar_commands::Command`), so a row's
//! colour, note, delay and reference image are the ones saved with it.

use caspar_commands::Command;
use caspar_common::drop_rules::Place as DropPlace;
use caspar_panel_rundown::keys::KeyCommand;
use caspar_panel_rundown::menus::{ContextCommand, RundownCommand as MenuCommand};
use caspar_panel_rundown::model::{
    DisplaySettings, DragPayload, Gateway, Group, ItemId as ViewId, Pane, RundownAction,
    RundownItem, RundownTab, RundownView, TabId,
};
use caspar_panel_rundown::RundownViewModel;
use caspar_rundown::file::{self, CommandRundown};
use caspar_rundown::{Clipboard, Item, ItemId, Place, Rundown, RundownCommand};

/// The tab id of the one rundown the shell has open.
pub const TAB: TabId = TabId(1);

/// The path a never saved rundown shows (`Rundown::DEFAULT_NAME`).
pub const NEW_RUNDOWN: &str = "New Rundown";

pub struct CoreRundownVm {
    rundown: CommandRundown,
    clipboard: Option<Clipboard<Command>>,
    path: String,
    compact_view: bool,
    hard_out: String,
    settings: DisplaySettings,
    view: RundownView,
    /// Status bar messages for the shell to show, oldest first.
    messages: Vec<String>,
    /// Commands the rundown hands to the shell (the repository's), oldest
    /// first.
    shell_commands: Vec<crate::menu::Command>,
    /// Opened from the repository, and whether changes are waiting.
    repository: (bool, bool),
    /// The Library's channel and layer for dropped rows
    /// (`LibraryWidget::dropChannel`, `dropVideolayer`).
    library_drop: (i32, i32),
    /// Rows clicked or selected from the panel, counted: a click on the row
    /// that is already current still counts (`itemClicked`).
    selects: u64,
}

impl Default for CoreRundownVm {
    fn default() -> Self {
        Self::new(Rundown::default())
    }
}

impl CoreRundownVm {
    pub fn new(rundown: CommandRundown) -> Self {
        let mut vm = CoreRundownVm {
            rundown,
            clipboard: None,
            path: NEW_RUNDOWN.to_string(),
            compact_view: false,
            hard_out: String::new(),
            settings: DisplaySettings::default(),
            view: RundownView {
                panes: Vec::new(),
                split: None,
                focused_pane: 0,
                settings: DisplaySettings::default(),
                recent: Vec::new(),
            },
            messages: Vec::new(),
            selects: 0,
            shell_commands: Vec::new(),
            repository: (false, false),
            library_drop: (1, 10),
        };
        vm.rebuild();
        vm
    }

    /// A rundown with a few rows of each kind, for the example and screenshots.
    pub fn demo() -> Self {
        let mut vm = CoreRundownVm::default();
        vm.edit(|r| {
            let rows = [
                ("MOVIE", "Opening titles", 1, 10, 0),
                ("TEMPLATE", "Lower third", 1, 20, 8000),
                ("STILL", "Logo", 1, 30, 30000),
                ("SEPARATOR", "— Break —", 1, 10, 0),
                ("AUDIO", "Jingle", 2, 10, 0),
            ];
            for (kind, label, channel, videolayer, duration) in rows {
                let Some(mut item) = file::new_item(kind) else {
                    continue;
                };
                item.label = label.to_string();
                item.name = label.to_string();
                item.device_name = "Studio A".to_string();
                item.command.set_media_name(label);
                let base = item.command.base_mut();
                base.set_channel(channel);
                base.set_videolayer(videolayer);
                base.set_duration(duration);
                match kind {
                    "MOVIE" => item.color = "rgba(70, 150, 210, 112)".into(),
                    "SEPARATOR" => item.color = "rgba(150, 25, 25, 160)".into(),
                    _ => {}
                }
                r.insert_item(item, Place::AfterCurrent);
            }
            // The template and the still as a group.
            let all = r.tree().top_level().to_vec();
            r.select(Some(all[1]), &all[1..3]);
            if let Some(group) = file::new_item("GROUP") {
                r.group_items(group.command);
            }
            r.select(Some(all[0]), &all[..1]);
        });
        vm
    }

    pub fn rundown(&self) -> &CommandRundown {
        &self.rundown
    }

    /// What a held release hotkey would fire, for its banner
    /// (`updateReleaseHint`): every selected row, each by its label, or by its
    /// name when the label is empty.
    pub fn release_items(&self) -> Vec<String> {
        let tree = self.rundown.tree();
        self.rundown
            .selected()
            .iter()
            .map(|&id| {
                let item = tree.item(id);
                if item.label.is_empty() {
                    item.name.clone()
                } else {
                    item.label.clone()
                }
            })
            .collect()
    }

    /// Changes the rundown directly; the view follows.
    pub fn edit<R>(&mut self, f: impl FnOnce(&mut CommandRundown) -> R) -> R {
        let r = f(&mut self.rundown);
        self.rebuild();
        r
    }

    /// The row's colour as the rundown XML writes it, if it has one.
    pub fn color(&self, id: ItemId) -> Option<&str> {
        let tree = self.rundown.tree();
        tree.contains(id)
            .then(|| tree.item(id).color.as_str())
            .filter(|c| !c.is_empty())
    }

    /// The open rundown's file, or [`NEW_RUNDOWN`].
    pub fn path(&self) -> &str {
        &self.path
    }

    pub fn set_compact_view(&mut self, on: bool) {
        self.compact_view = on;
        self.rebuild();
    }

    pub fn set_settings(&mut self, settings: DisplaySettings) {
        self.settings = settings;
        self.rebuild();
    }

    /// The Library panel's channel and layer selectors, which a dropped
    /// Library row takes.
    pub fn set_library_drop(&mut self, channel: i32, videolayer: i32) {
        self.library_drop = (channel, videolayer);
    }

    pub fn set_recent(&mut self, recent: Vec<String>) {
        self.view.recent = recent;
    }

    /// Commands the rundown's own menus and keys gave to the shell since the
    /// last call.
    pub fn take_shell_commands(&mut self) -> Vec<crate::menu::Command> {
        std::mem::take(&mut self.shell_commands)
    }

    /// The current item (the one the Preview and Inspector follow): its id,
    /// its type, name and server (`LibraryModel`), and its command's channel.
    pub fn current_item(&self) -> Option<(u64, (String, String, String), i32)> {
        use caspar_rundown::RundownCommand;
        let id = self.rundown.current()?;
        let item = self.rundown.tree().item(id);
        Some((
            id.raw(),
            (
                item.type_name.clone(),
                item.name.clone(),
                item.device_name.clone(),
            ),
            item.command.channel(),
        ))
    }

    /// The current row's command, for panels that read more than the row.
    pub fn current_command(&self) -> Option<&Command> {
        let id = self.rundown.current()?;
        Some(&self.rundown.tree().item(id).command)
    }

    /// How many times a row was selected from the panel, a click on the
    /// current row included: the Inspector sends the selection again on one
    /// (`RundownTreeWidget::itemClicked`).
    pub fn select_count(&self) -> u64 {
        self.selects
    }

    /// The status bar messages since the last call.
    pub fn take_messages(&mut self) -> Vec<String> {
        std::mem::take(&mut self.messages)
    }

    /// The rundown's effects since the last call, for the shell to carry out.
    pub fn take_effects(&mut self) -> Vec<caspar_rundown::Effect> {
        self.rundown.take_effects()
    }

    fn id_of(&self, view: ViewId) -> Option<ItemId> {
        self.rundown
            .tree()
            .all()
            .into_iter()
            .find(|id| id.raw() == view.0)
    }

    fn row(&self, id: ItemId) -> RundownItem {
        let tree = self.rundown.tree();
        let node = tree.node(id);
        let item = &node.item;
        let c = &item.command;
        let base = c.base();
        let mut row = RundownItem::new(id.raw(), &item.type_name, &item.label);
        row.name = item.name.clone();
        row.device = item.device_name.clone();
        row.channel = c.channel();
        row.videolayer = c.videolayer();
        row.delay = base.delay();
        row.duration = c.duration();
        row.disabled = self.rundown.effective_disabled(id);
        row.used = node.used;
        row.active = node.active;
        row.auto_play = c.auto_play();
        row.looping = c.group_loop();
        row.allow_gpi = c.allow_gpi();
        row.allow_remote_triggering = base.allow_remote_triggering();
        row.remote_trigger_id = base.remote_trigger_id().to_string();
        row.trigger_bank = c.trigger_bank();
        row.clone_group_id = c.clone_group_id().to_string();
        row.show_in_simple_mode = base.show_in_simple_mode();
        row.reference_image = base.reference_image().to_string();
        row.note = base.note().to_string();
        if !item.color.is_empty() {
            row.color = item.color.clone();
        }
        if !item.timecode.is_empty() {
            row.clip = Some(caspar_panel_rundown::model::ClipTiming {
                timecode: item.timecode.clone(),
                seek_frames: 0,
                length_frames: 0,
            });
        }
        if let Some(g) = c.gateway() {
            use chrono::Timelike;
            let now = chrono::Local::now().time();
            let now_ms = now.num_seconds_from_midnight() * 1000 + now.nanosecond() / 1_000_000;
            let (exits, selected_exit) = self
                .rundown
                .gateway_exit_buttons(id, now_ms)
                .unwrap_or_default();
            // `setupGatewayBadge`'s colour per gateway type.
            let badge_color = match item.type_name.as_str() {
                "AUTOPLAYGATEWAY" => "rgba(0, 150, 136, 220)",
                "COMMANDGATEWAY" => "rgba(180, 100, 40, 220)",
                _ => "rgba(100, 80, 180, 220)",
            };
            row.gateway = Some(Gateway {
                is_exit: g.is_exit,
                badge_color: badge_color.to_string(),
                exit_label: g.exit_label.clone(),
                gateway_id: g.gateway_id.clone(),
                exits,
                selected_exit,
            });
        }
        if item.is_group() {
            row.group = Some(Group {
                expanded: node.expanded,
                notes: String::new(),
                children: tree
                    .children(Some(id))
                    .iter()
                    .map(|&c| self.row(c))
                    .collect(),
            });
        }
        row
    }

    fn rebuild(&mut self) {
        let mut tab = RundownTab::new(TAB.0, &self.path);
        tab.locked = self.rundown.is_locked();
        (tab.repository, tab.repository_changes_pending) = self.repository;
        tab.compact_view = self.compact_view;
        tab.allow_remote_triggering = self.rundown.allow_remote_triggering();
        tab.hard_out = self.hard_out.clone();
        tab.items = self
            .rundown
            .tree()
            .top_level()
            .iter()
            .map(|&id| self.row(id))
            .collect();
        tab.current = self.rundown.current().map(|id| ViewId(id.raw()));
        tab.selected = self
            .rundown
            .selected()
            .iter()
            .map(|id| ViewId(id.raw()))
            .collect();
        let recent = std::mem::take(&mut self.view.recent);
        self.view = RundownView {
            panes: vec![Pane {
                tabs: vec![tab],
                current: 0,
            }],
            split: None,
            focused_pane: 0,
            settings: self.settings.clone(),
            recent,
        };
    }

    fn waits(&mut self, what: &str) {
        self.messages.push(format!(
            "{what}: waits for the part of the client that does it"
        ));
    }

    fn select(&mut self, item: ItemId, toggle: bool, extend: bool) {
        let mut selected = self.rundown.selected().to_vec();
        if toggle {
            if let Some(at) = selected.iter().position(|&s| s == item) {
                selected.remove(at);
            } else {
                selected.push(item);
            }
        } else if extend {
            let order = self.rundown.tree().visible();
            let from = self.rundown.current().unwrap_or(item);
            let a = order.iter().position(|&i| i == from);
            let b = order.iter().position(|&i| i == item);
            if let (Some(a), Some(b)) = (a, b) {
                let (lo, hi) = (a.min(b), a.max(b));
                selected = order[lo..=hi].to_vec();
            } else {
                selected = vec![item];
            }
        } else {
            selected = vec![item];
        }
        // An extended selection keeps its anchor as the current row.
        let current = if extend {
            self.rundown.current().or(Some(item))
        } else {
            Some(item)
        };
        self.rundown.select(current, &selected);
    }

    fn key(&mut self, command: KeyCommand) {
        let r = &mut self.rundown;
        match command {
            KeyCommand::Remove => r.remove_selected_items(),
            KeyCommand::Duplicate => r.duplicate_selected_items(),
            KeyCommand::ToggleDisable => r.toggle_disable_selected_items(),
            KeyCommand::Copy => self.clipboard = Some(r.copy_selected_items()),
            KeyCommand::Cut => self.clipboard = Some(r.cut_selected_items()),
            KeyCommand::Paste => {
                if let Some(clip) = self.clipboard.as_mut() {
                    r.paste_clipboard(clip);
                }
            }
            KeyCommand::PasteAsLinkedClones => {
                if let Some(clip) = self.clipboard.as_mut() {
                    r.paste_as_linked_clones(clip);
                }
            }
            KeyCommand::Group => {
                if r.can_group_items() {
                    if let Some(group) = file::new_item("GROUP") {
                        r.group_items(group.command);
                    }
                }
            }
            KeyCommand::Ungroup => r.ungroup_items(),
            KeyCommand::MoveUp => r.move_item_up(),
            KeyCommand::MoveDown => r.move_item_down(),
            KeyCommand::MoveOutOfGroup => r.move_item_out_of_group(),
            KeyCommand::MoveIntoGroup => r.move_item_into_group(),
            KeyCommand::Collapse | KeyCommand::Expand => {
                if let Some(current) = r.current() {
                    if r.tree().is_group(current) {
                        r.set_expanded(current, command == KeyCommand::Expand);
                    }
                }
            }
            KeyCommand::GoToTop => r.select_edge_item(false),
            KeyCommand::GoToBottom => r.select_edge_item(true),
            KeyCommand::ApplyRepositoryChanges => self
                .shell_commands
                .push(crate::menu::Command::InsertRepositoryChanges),
        }
    }

    fn context(&mut self, command: ContextCommand) {
        let r = &mut self.rundown;
        match command {
            ContextCommand::AddItem(type_name) => {
                // `EventManager::fireAddRudnownItemEvent`: a type it does not
                // list adds nothing; the row gets its label and no name.
                let label = caspar_core::event_manager::NEW_ITEM_LABELS
                    .iter()
                    .find(|(known, _)| *known == type_name)
                    .map(|(_, label)| *label);
                match label.zip(file::new_item(type_name)) {
                    Some((label, mut item)) => {
                        item.label = label.to_owned();
                        item.name.clear();
                        item.device_name.clear();
                        if item.command.gateway().is_some() {
                            r.insert_gateway_pair(item, Place::AfterCurrent);
                        } else {
                            r.insert_item(item, Place::AfterCurrent);
                        }
                    }
                    None => self.messages.push(format!("Unknown item type {type_name}")),
                }
            }
            ContextCommand::Group => self.key(KeyCommand::Group),
            ContextCommand::Ungroup => r.ungroup_items(),
            ContextCommand::MarkAsUsed => r.set_used(true),
            ContextCommand::MarkAsUnused => r.set_used(false),
            ContextCommand::MarkAllAsUsed => r.set_all_used(true),
            ContextCommand::MarkAllAsUnused => r.set_all_used(false),
            ContextCommand::CopyProperties => self.clipboard = Some(r.copy_selected_items()),
            ContextCommand::PasteProperties | ContextCommand::PastePropertiesNoData => {
                if let Some(clip) = &self.clipboard {
                    let keep_data = command == ContextCommand::PastePropertiesNoData;
                    r.paste_item_properties(clip, keep_data);
                }
            }
            ContextCommand::CreateLinkedClone => {
                r.create_linked_clone();
            }
            ContextCommand::UnlinkClone => {
                r.unlink_clone();
            }
            ContextCommand::Colorize(color) => {
                let color = if color.is_empty() {
                    caspar_panel_rundown::palette::DEFAULT_TRANSPARENT_COLOR
                } else {
                    color
                };
                // `setColor` on each selected widget, as one undo step.
                r.begin_undo("Colorize");
                for id in r.selected().to_vec() {
                    r.tree_mut().node_mut(id).item.color = color.to_string();
                }
                r.end_undo();
            }
            ContextCommand::Remove => r.remove_selected_items(),
            ContextCommand::AbsorbTransforms => {
                r.absorb_transforms();
            }
            ContextCommand::ExtractTransforms => {
                r.extract_transforms();
            }
            ContextCommand::AddGatewayExit
            | ContextCommand::SetAutoLoop(_)
            | ContextCommand::SetAutoLoopDelay(_)
            | ContextCommand::CustomAutoLoopDelay
            | ContextCommand::SaveAsPreset => self.waits(&format!("{command:?}")),
        }
    }

    fn menu(&mut self, command: MenuCommand) {
        let r = &mut self.rundown;
        match command {
            MenuCommand::MarkAsUsed => r.set_used(true),
            MenuCommand::MarkAsUnused => r.set_used(false),
            MenuCommand::MarkAllAsUsed => r.set_all_used(true),
            MenuCommand::MarkAllAsUnused => r.set_all_used(false),
            MenuCommand::CopyItemProperties => self.clipboard = Some(r.copy_selected_items()),
            MenuCommand::PasteItemProperties | MenuCommand::PasteItemPropertiesNoData => {
                if let Some(clip) = &self.clipboard {
                    let keep_data = command == MenuCommand::PasteItemPropertiesNoData;
                    r.paste_item_properties(clip, keep_data);
                }
            }
            MenuCommand::CompactView(on) => self.compact_view = on,
            MenuCommand::Lock(on) => r.set_locked(on),
            // `RundownTreeWidget::allowRemoteTriggering`: the shell's OSC
            // subscriptions follow the switch (remote.rs `sync`).
            MenuCommand::AllowRemoteTriggering(on) => r.set_allow_remote_triggering(on),
            MenuCommand::OpenFromRepository => self
                .shell_commands
                .push(crate::menu::Command::OpenRundownFromRepository),
            MenuCommand::InsertRepositoryChanges => self
                .shell_commands
                .push(crate::menu::Command::InsertRepositoryChanges),
            other => self.waits(&format!("{other:?}")),
        }
    }

    /// `dropMimeData`: the whole drop is one `"Drag & Drop"` undo step
    /// (`UndoScope`), so the paste and the removal of the dragged rows are
    /// taken back together.
    fn drop_payload(&mut self, payload: DragPayload, anchor: Option<ViewId>, place: DropPlace) {
        self.rundown.begin_undo("Drag & Drop");
        self.drop_payload_inner(payload, anchor, place);
        self.rundown.end_undo();
    }

    fn drop_payload_inner(
        &mut self,
        payload: DragPayload,
        anchor: Option<ViewId>,
        place: DropPlace,
    ) {
        use crate::host::drag_drop::{self, LibraryDropped};
        let anchor = anchor.and_then(|a| self.id_of(a));
        match payload {
            DragPayload::RundownItems {
                source,
                items,
                linked_clone,
            } if source == TAB => {
                let rows: Vec<ItemId> = items.iter().filter_map(|&i| self.id_of(i)).collect();
                let outcome =
                    drag_drop::drop_within(&mut self.rundown, &rows, anchor, place, linked_clone);
                if !outcome.notice.is_empty() {
                    self.messages.push(outcome.notice.to_string());
                }
            }
            DragPayload::RundownItems { .. } => self.waits("Dragging between rundowns"),
            DragPayload::LibraryItem(data) => match drag_drop::read_library_item(&data) {
                Some(LibraryDropped::Items(models)) => {
                    let (channel, videolayer) = self.library_drop;
                    drag_drop::drop_library_items(
                        &mut self.rundown,
                        &models,
                        anchor,
                        place,
                        |model| library_row(model, channel, videolayer),
                    );
                }
                Some(LibraryDropped::Preset(_)) => self.waits("Dropping presets"),
                None => {}
            },
            DragPayload::ImageFile(_) | DragPayload::LibraryData(_) => {}
        }
    }
}

/// A new row for a Library item (`RundownItemFactory::createWidget`): the
/// types the factory knows, with the Library's drop channel and layer
/// (`LibraryWidget::dropChannel`). A gateway keeps its default channel and
/// layer, as in the original, and gets its gateway fields.
pub fn library_row(
    model: &caspar_panel_library::LibraryModel,
    channel: i32,
    videolayer: i32,
) -> Option<Item<Command>> {
    if !caspar_commands::item_factory::knows(&model.r#type) {
        return None;
    }
    let mut item = file::new_item(&model.r#type)?;
    item.label = model.label.clone();
    item.name = model.name.clone();
    item.device_name = model.device_name.clone();
    item.timecode = model.timecode.clone();
    item.command.set_media_name(&model.name);
    if item.command.gateway().is_none() {
        let base = item.command.base_mut();
        base.set_channel(channel);
        base.set_videolayer(videolayer);
    }
    Some(item)
}

/// One tab: a repository rundown opens into it.
impl crate::host::repository::RundownTabs for CoreRundownVm {
    fn open_repository_tab(&mut self, url: &str) {
        self.rundown.remove_all_items();
        self.path = url.to_string();
        self.rebuild();
    }

    fn active_rundown(&mut self) -> &mut CommandRundown {
        &mut self.rundown
    }

    fn repository_state(&mut self, repository: bool, changes_pending: bool) {
        self.repository = (repository, changes_pending);
        self.rebuild();
    }
}

impl RundownViewModel for CoreRundownVm {
    fn view(&self) -> &RundownView {
        &self.view
    }

    fn now_seconds(&self) -> i32 {
        use chrono::Timelike;
        chrono::Local::now().time().num_seconds_from_midnight() as i32
    }

    fn apply(&mut self, action: RundownAction) {
        match action {
            RundownAction::Select {
                item,
                toggle,
                extend,
                ..
            } => {
                if let Some(id) = self.id_of(item) {
                    self.selects += 1;
                    self.select(id, toggle, extend);
                }
            }
            RundownAction::SetExpanded { item, expanded, .. } => {
                if let Some(id) = self.id_of(item) {
                    self.rundown.set_expanded(id, expanded);
                }
            }
            RundownAction::Key { command, .. } => self.key(command),
            RundownAction::GoToEdge { bottom, .. } => self.rundown.select_edge_item(bottom),
            RundownAction::Drop {
                payload,
                anchor,
                place,
                ..
            } => self.drop_payload(payload, anchor, place),
            RundownAction::SetReferenceImage { .. } => self.waits("Reference images"),
            RundownAction::ContextMenu { command, .. } => self.context(command),
            RundownAction::Rundown(command) => self.menu(command),
            RundownAction::SetHardOut { hard_out, .. } => self.hard_out = hard_out,
            RundownAction::Reveal { item, .. } => {
                if let Some(id) = self.id_of(item) {
                    self.rundown.select(Some(id), &[id]);
                }
            }
            RundownAction::SelectGatewayExit { item, label, .. } => {
                if let Some(id) = self.id_of(item) {
                    self.rundown.select_gateway_exit(id, &label);
                }
            }
            RundownAction::ReturnToEntrance { gateway_id, .. } => {
                self.rundown.focus_jump_to_entrance(&gateway_id);
            }
            RundownAction::AddTemplateData { .. } => self.waits("Stored data on a template row"),
            RundownAction::SelectTab { .. } | RundownAction::FocusPane(_) => {}
            RundownAction::CloseTab { .. }
            | RundownAction::MoveTab { .. }
            | RundownAction::MoveTabToOtherPane { .. } => self.waits("Rundown tabs"),
        }
        self.rebuild();
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use caspar_rundown::Item;

    /// A row of a type with its defaults, as Tools > Add makes it.
    pub(crate) fn row(kind: &str, label: &str, name: &str, device: &str) -> Item<Command> {
        let mut item = file::new_item(kind).expect("known type");
        item.label = label.to_string();
        item.name = name.to_string();
        item.device_name = device.to_string();
        item.command.set_media_name(name);
        item
    }

    fn vm_with(labels: &[&str]) -> CoreRundownVm {
        let mut vm = CoreRundownVm::default();
        vm.edit(|r| {
            for label in labels {
                r.insert_item(row("MOVIE", label, label, "Studio"), Place::AfterCurrent);
            }
        });
        vm
    }

    fn release_banner(vm: &CoreRundownVm) -> String {
        crate::shortcuts::release_hint("Play", &vm.release_items(), false, "F2", "Shift")
    }

    #[test]
    fn the_release_banner_names_every_selected_row() {
        let mut vm = vm_with(&["Intro", "Lower third", "Logo", "Jingle"]);
        let all = vm.rundown().tree().all();
        vm.edit(|r| r.select(None, &[]));
        assert!(vm.release_items().is_empty());
        assert_eq!(
            release_banner(&vm),
            "Play to PROGRAM - let go of F2 to send, Esc cancels, hold Shift for preview"
        );
        vm.edit(|r| r.select(Some(all[0]), &all[..1]));
        assert_eq!(vm.release_items(), ["Intro"]);
        assert_eq!(
            release_banner(&vm),
            "Play 'Intro' to PROGRAM - let go of F2 to send, Esc cancels, hold Shift for preview"
        );
        vm.edit(|r| r.select(Some(all[1]), &all[1..3]));
        assert_eq!(vm.release_items(), ["Lower third", "Logo"]);
        assert_eq!(
            release_banner(&vm),
            "Play 'Lower third' and 1 more to PROGRAM - let go of F2 to send, Esc cancels, hold Shift for preview"
        );
        vm.edit(|r| r.select(Some(all[0]), &all));
        assert_eq!(vm.release_items().len(), 4);
        assert_eq!(
            release_banner(&vm),
            "Play 'Intro' and 3 more to PROGRAM - let go of F2 to send, Esc cancels, hold Shift for preview"
        );
    }

    #[test]
    fn the_release_banner_falls_back_to_the_name() {
        let mut vm = CoreRundownVm::default();
        vm.edit(|r| {
            for (label, name) in [("", "AMB"), ("Titles", "TITLES_FILE"), ("", "")] {
                r.insert_item(row("MOVIE", label, name, "Studio"), Place::AfterCurrent);
            }
            let all = r.tree().all();
            r.select(Some(all[0]), &all);
        });
        let mut items = vm.release_items();
        items.sort();
        assert_eq!(items, ["", "AMB", "Titles"]);
    }

    fn labels(vm: &CoreRundownVm) -> Vec<String> {
        vm.view().panes[0].tabs[0]
            .walk()
            .into_iter()
            .map(|(i, _)| i.label.clone())
            .collect()
    }

    fn view_id(vm: &CoreRundownVm, label: &str) -> ViewId {
        vm.view().panes[0].tabs[0]
            .walk()
            .into_iter()
            .find(|(i, _)| i.label == label)
            .map(|(i, _)| i.id)
            .unwrap()
    }

    #[test]
    fn the_view_shows_the_rundown() {
        let vm = vm_with(&["A", "B", "C"]);
        assert_eq!(labels(&vm), ["A", "B", "C"]);
        let tab = &vm.view().panes[0].tabs[0];
        assert_eq!(tab.path, NEW_RUNDOWN);
        assert_eq!(tab.current, Some(view_id(&vm, "C")));
        assert_eq!(tab.items[0].device, "Studio");
    }

    #[test]
    fn selecting_and_removing_go_through_the_rundown() {
        let mut vm = vm_with(&["A", "B", "C"]);
        let b = view_id(&vm, "B");
        vm.apply(RundownAction::Select {
            tab: TAB,
            item: b,
            toggle: false,
            extend: false,
        });
        assert_eq!(vm.view().panes[0].tabs[0].selected, vec![b]);
        vm.apply(RundownAction::Key {
            tab: TAB,
            command: KeyCommand::Remove,
        });
        assert_eq!(labels(&vm), ["A", "C"]);
        assert_eq!(vm.rundown().undo_stack().count(), 4);
    }

    #[test]
    fn shift_extends_from_the_current_row() {
        let mut vm = vm_with(&["A", "B", "C", "D"]);
        let (a, c) = (view_id(&vm, "A"), view_id(&vm, "C"));
        vm.apply(RundownAction::Select {
            tab: TAB,
            item: a,
            toggle: false,
            extend: false,
        });
        vm.apply(RundownAction::Select {
            tab: TAB,
            item: c,
            toggle: false,
            extend: true,
        });
        let tab = &vm.view().panes[0].tabs[0];
        assert_eq!(tab.selected.len(), 3);
        assert_eq!(tab.current, Some(a));
    }

    #[test]
    fn grouping_and_expanding() {
        let mut vm = vm_with(&["A", "B"]);
        let (a, b) = (view_id(&vm, "A"), view_id(&vm, "B"));
        vm.apply(RundownAction::Select {
            tab: TAB,
            item: a,
            toggle: false,
            extend: false,
        });
        vm.apply(RundownAction::Select {
            tab: TAB,
            item: b,
            toggle: true,
            extend: false,
        });
        vm.apply(RundownAction::Key {
            tab: TAB,
            command: KeyCommand::Group,
        });
        let tab = &vm.view().panes[0].tabs[0];
        assert_eq!(tab.items.len(), 1);
        assert!(tab.items[0].is_group());
        assert_eq!(tab.items[0].children().len(), 2);
        let group = tab.items[0].id;
        let was = tab.items[0].is_expanded();
        vm.apply(RundownAction::SetExpanded {
            tab: TAB,
            item: group,
            expanded: !was,
        });
        assert_eq!(vm.view().panes[0].tabs[0].items[0].is_expanded(), !was);
    }

    #[test]
    fn copy_paste_and_colorize() {
        let mut vm = vm_with(&["A"]);
        vm.apply(RundownAction::Key {
            tab: TAB,
            command: KeyCommand::Copy,
        });
        vm.apply(RundownAction::Key {
            tab: TAB,
            command: KeyCommand::Paste,
        });
        assert_eq!(labels(&vm), ["A", "A"]);
        vm.apply(RundownAction::ContextMenu {
            tab: TAB,
            command: ContextCommand::Colorize("rgba(150, 25, 25, 160)"),
        });
        let tab = &vm.view().panes[0].tabs[0];
        let current = tab.current.unwrap();
        let row = tab.find(current).unwrap().0;
        assert_eq!(row.color, "rgba(150, 25, 25, 160)");
    }

    #[test]
    fn adding_from_the_tools_menu_and_locking() {
        let mut vm = CoreRundownVm::default();
        vm.apply(RundownAction::ContextMenu {
            tab: TAB,
            command: ContextCommand::AddItem("SEPARATOR"),
        });
        // The original's separator has an empty label.
        assert_eq!(labels(&vm), [""]);
        vm.apply(RundownAction::ContextMenu {
            tab: TAB,
            command: ContextCommand::AddItem("BLENDMODE"),
        });
        assert_eq!(labels(&vm), ["", "Blend Mode"]);
        vm.apply(RundownAction::Rundown(MenuCommand::Lock(true)));
        assert!(vm.view().panes[0].tabs[0].locked);
    }

    #[test]
    fn the_demo_has_a_group() {
        let vm = CoreRundownVm::demo();
        let tab = &vm.view().panes[0].tabs[0];
        assert_eq!(tab.items.len(), 4);
        assert!(tab.items.iter().any(|i| i.children().len() == 2));
        // Each row starts with its type's colour; the break is red.
        assert_eq!(tab.items[2].color, "rgba(150, 25, 25, 160)");
    }

    #[test]
    fn absorb_and_extract_transforms_from_the_context_menu() {
        let mut vm = CoreRundownVm::default();
        vm.edit(|r| {
            let mut fade = row("OPACITY", "Fade", "", "Studio");
            if let Command::Opacity(opacity) = &mut fade.command {
                opacity.set_opacity(0.5);
            }
            r.insert_item(fade, Place::AfterCurrent);
            r.insert_item(row("MOVIE", "Clip", "Clip", "Studio"), Place::AfterCurrent);
            let all = r.tree().top_level().to_vec();
            r.select(all.first().copied(), &all);
            r.group_items(file::new_item("GROUP").unwrap().command);
            let clip = r
                .tree()
                .all()
                .into_iter()
                .find(|&id| r.tree().item(id).label == "Clip");
            r.set_current(clip);
        });
        vm.take_effects();

        vm.apply(RundownAction::ContextMenu {
            tab: TAB,
            command: ContextCommand::AbsorbTransforms,
        });
        assert_eq!(labels(&vm), ["Group", "Clip"]);
        assert!(vm.take_messages().is_empty());
        let effects = vm.take_effects();
        assert!(effects.iter().any(|e| matches!(e,
            caspar_rundown::Effect::Statusbar { message, .. }
                if message == "Absorbed 1 transform(s) into item")));

        vm.apply(RundownAction::ContextMenu {
            tab: TAB,
            command: ContextCommand::ExtractTransforms,
        });
        assert_eq!(labels(&vm), ["Group", "OPACITY", "COMMIT", "Clip"]);
    }

    #[test]
    fn what_is_not_ported_yet_says_so() {
        let mut vm = CoreRundownVm::default();
        vm.apply(RundownAction::Rundown(MenuCommand::Save));
        let messages = vm.take_messages();
        assert_eq!(messages.len(), 1);
        assert!(messages[0].starts_with("Save"));
        assert!(vm.take_messages().is_empty());
    }
}

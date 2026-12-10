//! The rundown panel's model over the real rundown logic (`caspar-rundown`).
//!
//! [`CoreRundownVm`] keeps one [`Rundown`] and turns it into the
//! [`RundownView`] the panel draws, and the panel's [`RundownAction`]s into
//! calls on the rundown. The editing the rundown crate already does (select,
//! expand, remove, duplicate, copy, cut, paste, group, move, used marks, lock,
//! undo) goes through it; what still waits for another port (file I/O, more
//! tabs, split view, playout over a device) is reported in the status bar.
//!
//! The command type is `caspar_rundown::BasicCommand` until the real command
//! types (caspar-commands) are joined on; see DIFFERENCES.md.

use std::collections::HashMap;

use caspar_common::drop_rules::Place as DropPlace;
use caspar_panel_rundown::keys::KeyCommand;
use caspar_panel_rundown::menus::{ContextCommand, RundownCommand as MenuCommand};
use caspar_panel_rundown::model::{
    DisplaySettings, DragPayload, Gateway, Group, ItemId as ViewId, Pane, RundownAction,
    RundownItem, RundownTab, RundownView, TabId,
};
use caspar_panel_rundown::RundownViewModel;
use caspar_rundown::{BasicCommand, Clipboard, Item, ItemId, Place, Rundown};

/// The tab id of the one rundown the shell has open.
pub const TAB: TabId = TabId(1);

/// The path a never saved rundown shows (`Rundown::DEFAULT_NAME`).
pub const NEW_RUNDOWN: &str = "New Rundown";

/// The rundown panel's view model over a `caspar_rundown::Rundown` of basic commands.
pub struct CoreRundownVm {
    rundown: Rundown<BasicCommand>,
    /// The row colours. The real commands carry their colour; BasicCommand
    /// does not, so the colour is kept here by item.
    colors: HashMap<ItemId, String>,
    /// Rows the on-air engine dropped after an error, with the badge's
    /// hover text, until they are played again.
    stopped: HashMap<ItemId, String>,
    clipboard: Option<Clipboard<BasicCommand>>,
    path: String,
    compact_view: bool,
    hard_out: String,
    /// Movie rows whose clip is frozen on air (`RundownMovieWidget::frozen`).
    frozen: std::collections::HashSet<ItemId>,
    settings: DisplaySettings,
    view: RundownView,
    /// Status bar messages for the shell to show, oldest first.
    messages: Vec<crate::shell::StatusMessage>,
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
    /// A view model over `rundown`.
    pub fn new(rundown: Rundown<BasicCommand>) -> Self {
        let mut vm = CoreRundownVm {
            rundown,
            colors: HashMap::new(),
            stopped: HashMap::new(),
            clipboard: None,
            path: NEW_RUNDOWN.to_string(),
            compact_view: false,
            hard_out: String::new(),
            frozen: Default::default(),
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
        let cmd = |channel: i32, videolayer: i32, duration: i32| BasicCommand {
            channel,
            videolayer,
            duration,
            ..BasicCommand::default()
        };
        let colors = [
            ("Opening titles", "rgba(70, 150, 210, 112)"),
            ("— Break —", "rgba(150, 25, 25, 160)"),
        ];
        vm.edit(|r| {
            let rows: [(&str, &str, BasicCommand); 5] = [
                ("MOVIE", "Opening titles", cmd(1, 10, 0)),
                ("TEMPLATE", "Lower third", cmd(1, 20, 8000)),
                ("STILL", "Logo", cmd(1, 30, 30000)),
                ("SEPARATOR", "— Break —", cmd(1, 10, 0)),
                ("AUDIO", "Jingle", cmd(2, 10, 0)),
            ];
            for (kind, label, command) in rows {
                r.insert_item(
                    Item::new(kind, label, label, "Studio A", command),
                    Place::AfterCurrent,
                );
            }
            // The template and the still as a group.
            let all = r.tree().top_level().to_vec();
            r.select(Some(all[1]), &all[1..3]);
            r.group_items(BasicCommand::default());
            r.select(Some(all[0]), &all[..1]);
        });
        let ids: Vec<(ItemId, String)> = vm
            .rundown
            .tree()
            .all()
            .into_iter()
            .map(|id| (id, vm.rundown.tree().item(id).label.clone()))
            .collect();
        for (id, label) in ids {
            if let Some((_, color)) = colors.iter().find(|(l, _)| *l == label) {
                vm.colors.insert(id, color.to_string());
            }
        }
        vm.rebuild();
        vm
    }

    /// The rundown.
    pub fn rundown(&self) -> &Rundown<BasicCommand> {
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
    pub fn edit<R>(&mut self, f: impl FnOnce(&mut Rundown<BasicCommand>) -> R) -> R {
        let r = f(&mut self.rundown);
        self.rebuild();
        r
    }

    /// The rundown's path or URL; [`NEW_RUNDOWN`] while it has no file.
    pub fn path(&self) -> &str {
        &self.path
    }

    /// `ActiveRundownChangedEvent`: the tab now belongs to this path.
    pub fn set_path(&mut self, path: &str) {
        self.path = path.to_string();
        self.rebuild();
    }

    /// Marks a row the on-air engine dropped after an error (STOPPED badge).
    pub fn mark_stopped(&mut self, id: ItemId, text: String) {
        if self.rundown.tree().contains(id) {
            self.stopped.insert(id, text);
            self.rebuild();
        }
    }

    /// Clears the STOPPED badge of `id` and the rows under it: they are
    /// being played again.
    pub fn clear_stopped(&mut self, id: ItemId) {
        if self.stopped.is_empty() || !self.rundown.tree().contains(id) {
            return;
        }
        let before = self.stopped.len();
        for row in self.rundown.tree().subtree(id) {
            self.stopped.remove(&row);
        }
        if self.stopped.len() != before {
            self.rebuild();
        }
    }

    /// The row's colour as the rundown XML writes it, if it has one.
    pub fn color(&self, id: ItemId) -> Option<&str> {
        self.colors.get(&id).map(String::as_str)
    }

    /// The timing bar's hard out; empty when not set.
    pub fn hard_out(&self) -> &str {
        &self.hard_out
    }

    /// Sets the hard-out time shown in the rundown.
    pub fn set_hard_out(&mut self, hard_out: &str) {
        self.hard_out = hard_out.to_string();
        self.rebuild();
    }

    /// A new, empty rundown in place of this one (the tab closed and a new
    /// one made): no rows, no file, no lock, nothing from the repository.
    pub fn reset(&mut self) {
        let recent = std::mem::take(&mut self.view.recent);
        let (compact_view, settings) = (self.compact_view, self.settings.clone());
        *self = CoreRundownVm::default();
        self.compact_view = compact_view;
        self.settings = settings;
        self.view.recent = recent;
        self.rebuild();
    }

    /// Sets a row's colour.
    pub fn set_color(&mut self, id: ItemId, color: &str) {
        self.colors.insert(id, color.to_string());
        self.rebuild();
    }

    /// Turns compact view on or off.
    pub fn set_compact_view(&mut self, on: bool) {
        self.compact_view = on;
        self.rebuild();
    }

    /// Sets the display settings.
    pub fn set_settings(&mut self, settings: DisplaySettings) {
        self.settings = settings;
        self.rebuild();
    }

    /// The Library panel's channel and layer selectors, which a dropped
    /// Library row takes.
    pub fn set_library_drop(&mut self, channel: i32, videolayer: i32) {
        self.library_drop = (channel, videolayer);
    }

    /// Sets the Open Recent list.
    pub fn set_recent(&mut self, recent: Vec<String>) {
        self.view.recent = recent;
    }

    /// Commands the rundown's own menus and keys gave to the shell since the
    /// last call.
    pub fn take_shell_commands(&mut self) -> Vec<crate::menu::Command> {
        std::mem::take(&mut self.shell_commands)
    }

    /// Hands a command to the shell, as the rundown's own menus do.
    pub fn push_shell_command(&mut self, command: crate::menu::Command) {
        self.shell_commands.push(command);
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

    /// How many times a row was selected from the panel, a click on the
    /// current row included: the Inspector sends the selection again on one
    /// (`RundownTreeWidget::itemClicked`).
    pub fn select_count(&self) -> u64 {
        self.selects
    }

    /// `setFrozen(on)`: the row's FROZEN badge. Returns whether it changed.
    pub fn set_frozen(&mut self, item: ItemId, on: bool) -> bool {
        let changed = if on {
            self.frozen.insert(item)
        } else {
            self.frozen.remove(&item)
        };
        if changed {
            self.rebuild();
        }
        changed
    }

    /// Frozen rows that are no longer in the rundown, dropped from the set:
    /// a row deleted while frozen must not stay frozen
    /// (`FrozenOutputs` forgets a destroyed widget).
    pub fn take_gone_frozen(&mut self) -> Vec<ItemId> {
        if self.frozen.is_empty() {
            return Vec::new();
        }
        let tree = self.rundown.tree();
        let gone: Vec<ItemId> = self
            .frozen
            .iter()
            .copied()
            .filter(|id| tree.get(*id).is_none())
            .collect();
        for id in &gone {
            self.frozen.remove(id);
        }
        gone
    }

    /// The status bar messages since the last call.
    pub fn take_messages(&mut self) -> Vec<crate::shell::StatusMessage> {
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
        let mut row = RundownItem::new(id.raw(), &item.type_name, &item.label);
        row.name = item.name.clone();
        row.device = item.device_name.clone();
        row.channel = c.channel;
        row.videolayer = c.videolayer;
        row.duration = c.duration;
        row.disabled = self.rundown.effective_disabled(id);
        row.used = node.used;
        row.stopped_after_error = self.stopped.get(&id).cloned();
        row.active = node.active;
        row.auto_play = c.auto_play;
        row.looping = c.group_loop;
        row.allow_gpi = c.allow_gpi;
        row.trigger_bank = c.trigger_bank;
        row.clone_group_id = c.clone_group_id.clone();
        row.note = c.note.clone();
        row.frozen = self.frozen.contains(&id);
        row.reference_image = c.reference_image.clone();
        if let Some(color) = self.colors.get(&id) {
            row.color = color.clone();
        }
        if let Some(g) = c.gateway.as_ref() {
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
        self.messages.push(crate::shell::StatusMessage::new(format!(
            "{what}: waits for the part of the client that does it"
        )));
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
                    r.group_items(BasicCommand::default());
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
                let item = Item::new(type_name, type_name, "", "", BasicCommand::default());
                r.insert_item(item, Place::AfterCurrent);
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
                for id in r.selected().to_vec() {
                    self.colors.insert(id, color.to_string());
                }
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
            // The rundown's own File entries are the window's.
            MenuCommand::New => self.shell_commands.push(crate::menu::Command::NewRundown),
            MenuCommand::Open => self.shell_commands.push(crate::menu::Command::OpenRundown),
            MenuCommand::OpenRecent(path) => {
                if let Some(i) = self.view.recent.iter().position(|p| *p == path) {
                    self.shell_commands
                        .push(crate::menu::Command::OpenRecent(i));
                }
            }
            MenuCommand::ClearRecent => self
                .shell_commands
                .push(crate::menu::Command::ClearOpenRecent),
            MenuCommand::Save => self.shell_commands.push(crate::menu::Command::Save),
            MenuCommand::SaveAs => self.shell_commands.push(crate::menu::Command::SaveAs),
            MenuCommand::Reload => self
                .shell_commands
                .push(crate::menu::Command::ReloadRundown),
            MenuCommand::Close => self.shell_commands.push(crate::menu::Command::CloseRundown),
            other => self.waits(&format!("{other:?}")),
        }
    }

    /// `RundownTreeBaseWidget::dropEvent` with a picture file over a row: the
    /// row's reference image, as one `"Set Reference Image"` undo step. A
    /// locked rundown ignores the drop.
    fn set_reference_image(&mut self, item: ViewId, path: &str) {
        let Some(id) = self.id_of(item) else {
            return;
        };
        if self.rundown.is_locked() {
            return;
        }
        let file = qtcompat::file_info::file_name(path).to_string();
        let picture = caspar_common::reference_image::from_file(path);
        if picture.is_empty() {
            self.messages.push(
                crate::shell::StatusMessage::timed(
                    format!("Could not read {file} as a picture"),
                    4000,
                )
                .important(),
            );
            return;
        }
        self.rundown.begin_undo("Set Reference Image");
        self.rundown.tree_mut().command_mut(id).reference_image = picture;
        self.rundown.end_undo();
        self.rebuild();
        self.messages.push(crate::shell::StatusMessage::timed(
            format!("Reference image set from {file}"),
            3000,
        ));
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
                    self.messages
                        .push(crate::shell::StatusMessage::new(outcome.notice));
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
) -> Option<Item<BasicCommand>> {
    if !caspar_commands::item_factory::knows(&model.r#type) {
        return None;
    }
    let mut item = Item::new(
        &model.r#type,
        &model.label,
        &model.name,
        &model.device_name,
        BasicCommand::default(),
    );
    if item.kind().is_gateway() {
        item.command.gateway = Some(caspar_rundown::GatewayProps::default());
    } else {
        item.command.channel = channel;
        item.command.videolayer = videolayer;
    }
    Some(item)
}

/// One tab: a repository rundown opens into it.
impl crate::host::repository::RundownTabs for CoreRundownVm {
    fn open_repository_tab(&mut self, url: &str) {
        self.rundown.remove_all_items();
        self.colors.clear();
        self.path = url.to_string();
        self.rebuild();
    }

    fn active_rundown(&mut self) -> &mut Rundown<BasicCommand> {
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
            RundownAction::SetReferenceImage { item, path, .. } => {
                self.set_reference_image(item, &path)
            }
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
mod tests {
    use super::*;

    fn vm_with(labels: &[&str]) -> CoreRundownVm {
        let mut vm = CoreRundownVm::default();
        vm.edit(|r| {
            for label in labels {
                r.insert_item(
                    Item::new("MOVIE", label, label, "Studio", BasicCommand::default()),
                    Place::AfterCurrent,
                );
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
                r.insert_item(
                    Item::new("MOVIE", label, name, "Studio", BasicCommand::default()),
                    Place::AfterCurrent,
                );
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
    fn a_stopped_row_shows_until_it_is_played_again() {
        let mut vm = vm_with(&["A", "B"]);
        let ids = vm.rundown().tree().all();
        let (a, b) = (ids[0], ids[1]);
        vm.mark_stopped(a, "Stopped after an error".into());
        let stopped = |vm: &CoreRundownVm| -> Vec<Option<String>> {
            vm.view().panes[0].tabs[0]
                .items
                .iter()
                .map(|row| row.stopped_after_error.clone())
                .collect()
        };
        assert_eq!(stopped(&vm), [Some("Stopped after an error".into()), None]);
        vm.clear_stopped(b);
        assert_eq!(stopped(&vm)[0].as_deref(), Some("Stopped after an error"));
        vm.clear_stopped(a);
        assert_eq!(stopped(&vm), [None, None]);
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
        assert_eq!(labels(&vm), ["SEPARATOR"]);
        vm.apply(RundownAction::Rundown(MenuCommand::Lock(true)));
        assert!(vm.view().panes[0].tabs[0].locked);
    }

    #[test]
    fn the_demo_has_a_group() {
        let vm = CoreRundownVm::demo();
        let tab = &vm.view().panes[0].tabs[0];
        assert_eq!(tab.items.len(), 4);
        assert!(tab.items.iter().any(|i| i.children().len() == 2));
        assert_eq!(tab.items[0].color, "rgba(70, 150, 210, 112)");
    }

    #[test]
    fn absorb_and_extract_transforms_from_the_context_menu() {
        let mut vm = CoreRundownVm::default();
        vm.edit(|r| {
            let opacity = BasicCommand {
                transforms: vec![caspar_rundown::Transform::Opacity(0.5)],
                ..BasicCommand::default()
            };
            r.insert_item(
                Item::new("OPACITY", "Fade", "", "Studio", opacity),
                Place::AfterCurrent,
            );
            r.insert_item(
                Item::new("MOVIE", "Clip", "Clip", "Studio", BasicCommand::default()),
                Place::AfterCurrent,
            );
            let all = r.tree().top_level().to_vec();
            r.select(all.first().copied(), &all);
            r.group_items(BasicCommand::default());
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
    fn a_picture_dropped_on_a_row_becomes_its_reference_image() {
        let mut vm = CoreRundownVm::demo();
        let first = vm.rundown().tree().top_level()[0];
        let view = ViewId(first.raw());
        let dir = tempfile::tempdir().unwrap();
        let png = dir.path().join("ref.png");
        image::RgbImage::from_pixel(4, 3, image::Rgb([200, 10, 10]))
            .save(&png)
            .unwrap();
        vm.take_messages();
        vm.apply(RundownAction::SetReferenceImage {
            tab: TAB,
            item: view,
            path: png.to_string_lossy().into(),
        });
        let picture = vm
            .rundown()
            .tree()
            .item(first)
            .command
            .reference_image
            .clone();
        assert!(picture.starts_with("data:image/"), "{picture}");
        assert_eq!(
            vm.rundown().undo_stack().undo_text(),
            Some("Set Reference Image")
        );
        assert_eq!(
            vm.take_messages(),
            vec![crate::shell::StatusMessage::timed(
                "Reference image set from ref.png",
                3000
            )]
        );

        // Not a picture: an error line, nothing changed.
        let text = dir.path().join("notes.txt");
        std::fs::write(&text, "hello").unwrap();
        vm.apply(RundownAction::SetReferenceImage {
            tab: TAB,
            item: view,
            path: text.to_string_lossy().into(),
        });
        assert_eq!(
            vm.take_messages(),
            vec![
                crate::shell::StatusMessage::timed("Could not read notes.txt as a picture", 4000)
                    .important()
            ]
        );
        assert_eq!(
            vm.rundown().tree().item(first).command.reference_image,
            picture
        );

        // A locked rundown ignores the drop.
        vm.edit(|r| r.set_locked(true));
        vm.apply(RundownAction::SetReferenceImage {
            tab: TAB,
            item: view,
            path: text.to_string_lossy().into(),
        });
        assert!(vm.take_messages().is_empty());
    }

    #[test]
    fn what_is_not_ported_yet_says_so() {
        let mut vm = CoreRundownVm::default();
        vm.apply(RundownAction::Rundown(MenuCommand::SplitHorizontal));
        let messages = vm.take_messages();
        assert_eq!(messages.len(), 1);
        assert!(messages[0].text.starts_with("SplitHorizontal"));
        assert!(vm.take_messages().is_empty());
    }

    #[test]
    fn the_rundown_file_entries_are_the_windows() {
        let mut vm = CoreRundownVm::default();
        vm.set_recent(vec!["/a.xml".into(), "/b.xml".into()]);
        for command in [
            MenuCommand::Save,
            MenuCommand::SaveAs,
            MenuCommand::OpenRecent("/b.xml".into()),
            MenuCommand::Close,
        ] {
            vm.apply(RundownAction::Rundown(command));
        }
        use crate::menu::Command;
        assert_eq!(
            vm.take_shell_commands(),
            [
                Command::Save,
                Command::SaveAs,
                Command::OpenRecent(1),
                Command::CloseRundown
            ]
        );
        assert!(vm.take_messages().is_empty());
    }
}

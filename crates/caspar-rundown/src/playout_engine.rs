//! Playing the rundown: `RundownTreeWidget::executeCommand`, the autoplay
//! queues, top level chaining, group loops, autostep and trigger banks.
//!
//! Nothing here talks to a server. Running an item is the effect
//! [`Effect::Execute`]; the layer that knows the command types turns it into
//! device calls, and reports back through [`Rundown::auto_play_item`] when a
//! movie starts or ends and when a still's duration runs out.

use crate::effect::Effect;
use crate::item::{ItemKind, RundownCommand};
use crate::playout::{ActionSource, PlayoutType, PlayoutTypeExt};
use crate::rundown::Rundown;
use crate::tree::ItemId;

/// What the rundown asks about the world outside it while it plays: devices,
/// settings and the clock. `DeviceManager`, `DatabaseManager` and
/// `EventManager` lookups in the original.
pub trait Host {
    /// The preview channel configured for a device; 0 when the device is not
    /// known or has none.
    fn preview_channel(&self, device: &str) -> i32;
    /// `DeviceManager::isChannelLocked`.
    fn is_channel_locked(&self, device: &str, channel: i32) -> bool;
    /// Whether a media or template name is in the library of a known device.
    fn in_library(&self, device: &str, name: &str) -> bool;
    /// Whether the device is a CasparCG server (and not, say, a TriCaster).
    fn is_caspar_device(&self, device: &str) -> bool;
    /// The `ShowLastAction` setting.
    fn show_last_action(&self) -> bool;
    /// The `ActiveIndicatorPerChannel` setting: anything but "false".
    fn active_indicator_per_channel(&self) -> bool;
    /// `EventManager::getAutostepMode`.
    fn autostep_mode(&self) -> bool;
    /// Milliseconds since local midnight, for gateway time conditions.
    fn time_of_day_ms(&self) -> u32;
}

/// `AutoPlayQueueInfo`: the items still to play in one chain.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AutoPlayQueue {
    /// The item at the front is the one playing.
    pub queue: Vec<ItemId>,
    /// The group the chain runs in; `None` for a single top level item.
    pub group: Option<ItemId>,
    /// The playing movie has been asked to report again at its end.
    pub pending_end_of_clip: bool,
    /// The chain continues with the next top level row when it runs out.
    pub is_top_level_chain: bool,
    /// The chain was started with the preview redirect (PVW): every row it
    /// hands over to plays on the preview channel too. The original sets the
    /// channel override on the first row only, so the rest went to program
    /// (C++ known issue 73).
    pub preview: bool,
}

impl<C: RundownCommand> Rundown<C> {
    // ----- state the UI reads -----

    /// The autoplay queues, oldest first.
    pub fn auto_play_queues(&self) -> &[AutoPlayQueue] {
        &self.queues
    }

    /// `currentAutoPlayWidget`: the item autoplay last started.
    pub fn current_auto_play(&self) -> Option<ItemId> {
        self.current_auto_play
    }

    /// The row drawn with the blue autoplay tint. It is the current autoplay
    /// item until the chain ends; the original then removed the tint and kept
    /// the pointer, and so does this.
    pub fn auto_play_highlight(&self) -> Option<ItemId> {
        self.auto_play_highlight
    }

    /// The row drawn with the purple autostep tint.
    pub fn autostep_highlight(&self) -> Option<ItemId> {
        self.autostep_highlight
    }

    /// `currentPlayingItems`: the last item fired, by channel.
    pub fn current_playing(&self) -> &std::collections::BTreeMap<i32, ItemId> {
        &self.current_playing
    }

    /// `autostepModeChanged`: turning autostep off removes its tint.
    pub fn autostep_mode_changed(&mut self, active: bool) {
        if !active {
            self.autostep_highlight = None;
        }
    }

    fn set_current_auto_play(&mut self, item: Option<ItemId>) {
        self.current_auto_play = item;
        self.auto_play_highlight = item;
    }

    // ----- forgetting rows -----

    /// `removeItemFromAutoPlayQueue`: the item leaves the first queue that
    /// holds it, and a queue left empty is dropped.
    pub fn remove_item_from_auto_play_queue(&mut self, id: ItemId) {
        if let Some(index) = self.queues.iter().position(|info| info.queue.contains(&id)) {
            if self.current_auto_play == Some(id) {
                self.set_current_auto_play(None);
            }
            let info = &mut self.queues[index];
            if let Some(at) = info.queue.iter().position(|&queued| queued == id) {
                info.queue.remove(at);
            }
            if info.queue.is_empty() {
                self.queues.remove(index);
            }
        }
    }

    /// `clearCurrentPlayingItem`: the item is no longer the last fired on any
    /// channel.
    pub fn clear_current_playing_item(&mut self, id: ItemId) {
        self.current_playing.retain(|_, &mut playing| playing != id);
    }

    /// A row is about to be destroyed or rebuilt: both events the original
    /// fired for it, and the references the original left dangling (a queue's
    /// group, the autoplay pointer, the autostep tint).
    pub(crate) fn forget(&mut self, id: ItemId) {
        self.remove_item_from_auto_play_queue(id);
        self.clear_current_playing_item(id);
        self.queues.retain(|info| info.group != Some(id));
        if self.current_auto_play == Some(id) {
            self.current_auto_play = None;
        }
        if self.auto_play_highlight == Some(id) {
            self.auto_play_highlight = None;
        }
        if self.autostep_highlight == Some(id) {
            self.autostep_highlight = None;
        }
    }

    // ----- what autoplay queues -----

    fn kind(&self, id: ItemId) -> ItemKind {
        self.tree.item(id).kind()
    }

    /// A movie with AutoPlay, or a still or template with AutoPlay and a
    /// duration (so there is a moment at which it ends).
    pub(crate) fn queueable(&self, id: ItemId) -> bool {
        let command = self.tree.command(id);
        match self.kind(id) {
            ItemKind::Movie => command.auto_play(),
            ItemKind::Still | ItemKind::Template => command.auto_play() && command.duration() > 0,
            _ => false,
        }
    }

    /// The same without templates: what the queue built on Play of a group,
    /// and its rebuild on loop, take. A template in an autoplay group is
    /// played with the group and does not hold the chain. (Queues rebuilt
    /// after a gateway do take templates; both are as the original has them.)
    pub(crate) fn queueable_movie_or_still(&self, id: ItemId) -> bool {
        matches!(self.kind(id), ItemKind::Movie | ItemKind::Still) && self.queueable(id)
    }

    /// Whether a top level row continues a chain: a group with AutoPlay, or
    /// a queueable item.
    fn continues_chain(&self, id: ItemId) -> bool {
        if self.tree.is_group(id) {
            self.tree.command(id).auto_play()
        } else {
            self.queueable(id)
        }
    }

    /// The child of a collapsed inner group whose end advances the queue: the
    /// first movie with AutoPlay, else the first still (or template, when
    /// `with_templates`) that has AutoPlay and a duration.
    fn trigger_child(&self, group: ItemId, with_templates: bool) -> Option<ItemId> {
        let mut trigger = None;
        for &child in self.tree.children(Some(group)) {
            match self.kind(child) {
                ItemKind::Movie => {
                    if self.tree.command(child).auto_play() {
                        return Some(child);
                    }
                }
                ItemKind::Still if trigger.is_none() && self.queueable(child) => {
                    trigger = Some(child)
                }
                ItemKind::Template
                    if with_templates && trigger.is_none() && self.queueable(child) =>
                {
                    trigger = Some(child)
                }
                _ => {}
            }
        }
        trigger
    }

    /// The rows of a group as autoplay sees them: an expanded inner group is
    /// replaced by its rows, a collapsed one stays as one batch (`true`).
    fn candidates(&self, group: ItemId) -> Vec<(ItemId, bool)> {
        let mut out = Vec::new();
        for &child in self.tree.children(Some(group)) {
            if self.tree.is_group(child) {
                if self.tree.node(child).expanded {
                    out.extend(
                        self.tree
                            .children(Some(child))
                            .iter()
                            .map(|&row| (row, false)),
                    );
                } else {
                    out.push((child, true));
                }
            } else {
                out.push((child, false));
            }
        }
        out
    }

    // ----- effects every execution makes -----

    fn apply_preview_override(&mut self, host: &dyn Host, id: ItemId, preview_active: bool) {
        if !preview_active {
            self.tree.command_mut(id).clear_channel_override();
            return;
        }
        let device = self.tree.item(id).device_name.clone();
        let preview = host.preview_channel(&device);
        if preview > 0 {
            self.effects.push(Effect::status(format!(
                "PVW: override ch\u{2192}{preview} (dev={device})"
            )));
            self.tree.command_mut(id).set_channel_override(preview);
        } else {
            self.effects.push(Effect::status(format!(
                "PVW: no preview channel on '{device}'"
            )));
        }
    }

    /// A row an auto-play chain hands over to: on the preview channel when
    /// the chain was started with the preview redirect, else on its own
    /// channel (`AutoPlayQueue::preview`). No status line: the chain's first
    /// row wrote one.
    fn carry_preview(&mut self, host: &dyn Host, id: ItemId, preview: bool) {
        if !preview {
            self.tree.command_mut(id).clear_channel_override();
            return;
        }
        let device = self.tree.item(id).device_name.clone();
        let channel = host.preview_channel(&device);
        if channel > 0 {
            self.tree.command_mut(id).set_channel_override(channel);
        }
    }

    /// The channel an item would play on, for the lock check.
    fn lock_channel(&self, host: &dyn Host, id: ItemId, preview_active: bool) -> i32 {
        let channel = self.tree.command(id).channel();
        if preview_active {
            let preview = host.preview_channel(&self.tree.item(id).device_name);
            if preview > 0 {
                return preview;
            }
        }
        channel
    }

    fn in_library(&self, host: &dyn Host, id: ItemId) -> bool {
        let item = self.tree.item(id);
        host.in_library(&item.device_name, &item.name)
    }

    /// `fireAutoPlayActivity`: the status panel row for an item autoplay
    /// started. Not shown for media that is not in the library.
    fn fire_auto_play_activity(&mut self, host: &dyn Host, id: ItemId) {
        if self.kind(id).is_library_media() && !self.in_library(host, id) {
            return;
        }
        let item = self.tree.item(id);
        self.effects.push(Effect::ChannelActivity {
            channel: item.command.channel(),
            videolayer: item.command.videolayer(),
            label: item.display_label().to_string(),
            item_type: item.type_name.clone(),
            active: true,
        });
    }

    /// `fireActivityEvent`.
    fn fire_activity(
        &mut self,
        host: &dyn Host,
        id: ItemId,
        playout: PlayoutType,
        preview_active: bool,
    ) {
        if self.tree.is_group(id) {
            return;
        }
        let item = self.tree.item(id);
        let kind = item.kind();
        let channel = item.command.channel();
        let videolayer = item.command.videolayer();
        let label = item.display_label().to_string();
        let item_type = item.type_name.clone();
        let device = item.device_name.clone();

        let active = matches!(
            playout,
            PlayoutType::Play
                | PlayoutType::PlayNow
                | PlayoutType::Load
                | PlayoutType::Update
                | PlayoutType::Preview
        );
        // For media being put up: nothing is reported if the file is not in
        // the library.
        if active && kind.is_library_media() && !self.in_library(host, id) {
            return;
        }

        self.effects.push(Effect::ChannelActivity {
            channel,
            videolayer,
            label: label.clone(),
            item_type: item_type.clone(),
            active,
        });

        let preview = host.preview_channel(&device);

        // Taking something down also takes down its row on the preview
        // channel, in case it was last played there.
        if !active && preview > 0 && preview != channel {
            self.effects.push(Effect::ChannelActivity {
                channel: preview,
                videolayer,
                label,
                item_type,
                active: false,
            });
        }

        let is_play = matches!(playout, PlayoutType::Play | PlayoutType::PlayNow);
        if is_play && kind == ItemKind::Template {
            self.effects.push(Effect::TemplatePlayed { item: id });
        }

        // Preview bookkeeping: remember the preview layers this client lit,
        // and when an item is taken to program clear only its own.
        if preview > 0 {
            let key = format!("{device}|{preview}|{videolayer}");
            if playout == PlayoutType::Preview || preview_active {
                self.previewed_layers.insert(key);
            } else if is_play && self.previewed_layers.remove(&key) {
                self.effects.push(Effect::ClearVideolayer {
                    device: device.clone(),
                    channel: preview,
                    videolayer,
                });
            }
        }

        // A clear wipes more than the executed item.
        match playout {
            PlayoutType::ClearChannel => self.effects.push(Effect::ChannelCleared {
                device,
                channel,
                videolayer: -1,
            }),
            PlayoutType::Clear | PlayoutType::ClearVideoLayer => {
                self.effects.push(Effect::ChannelCleared {
                    device,
                    channel,
                    videolayer,
                })
            }
            _ => {}
        }
    }

    /// `fireLastActionEvent`: the log panel line, and the statusbar line when
    /// that is switched on. Groups are only logged for the three clears.
    fn fire_last_action(&mut self, host: &dyn Host, id: ItemId, playout: PlayoutType) {
        let item = self.tree.item(id);
        let is_clear = matches!(
            playout,
            PlayoutType::Clear | PlayoutType::ClearVideoLayer | PlayoutType::ClearChannel
        );
        if item.is_group() && !is_clear {
            return;
        }
        let action = playout.action_name().to_string();
        let label = if item.label.is_empty() {
            item.name.clone()
        } else {
            item.label.clone()
        };
        let device = item.device_name.clone();
        let channel = item.command.channel();
        let videolayer = item.command.videolayer();

        let message = host
            .show_last_action()
            .then(|| format!("{action}: {label} on {device} CH{channel}-L{videolayer}"));
        self.effects.push(Effect::PlayoutAction {
            action,
            label,
            device,
            channel,
            videolayer,
        });
        if let Some(message) = message {
            self.effects.push(Effect::Statusbar {
                message,
                timeout_ms: 0,
                error: false,
            });
        }
    }

    /// One item run as part of something larger: override, execute, report.
    fn run(
        &mut self,
        host: &dyn Host,
        id: ItemId,
        execute: PlayoutType,
        asked: PlayoutType,
        preview_active: bool,
    ) {
        self.apply_preview_override(host, id, preview_active);
        self.effects.push(Effect::Execute {
            item: id,
            playout: execute,
        });
        self.fire_activity(host, id, asked, preview_active);
        self.fire_last_action(host, id, asked);
    }

    /// Whether a row of a group is skipped because its channel is locked,
    /// saying so in the statusbar.
    fn skip_locked(&mut self, host: &dyn Host, id: ItemId, preview_active: bool) -> bool {
        let device = self.tree.item(id).device_name.clone();
        let channel = self.lock_channel(host, id, preview_active);
        if host.is_channel_locked(&device, channel) {
            self.effects.push(Effect::Statusbar {
                message: format!("Channel {channel} is locked on {device} (skipped)"),
                timeout_ms: 3000,
                error: true,
            });
            return true;
        }
        false
    }

    // ----- executeCommand -----

    /// `RundownTreeWidget::executeCommand`: a playout command on `item`, or on
    /// the current row when `item` is `None`.
    ///
    /// `preview_active` is `allowPreview && shouldPreviewRedirect()`: the PVW
    /// toggle is on or the preview modifier key is held, and this execution
    /// may be redirected. Always returns true, as the original does.
    pub fn execute_command(
        &mut self,
        host: &dyn Host,
        playout: PlayoutType,
        source: ActionSource,
        item: Option<ItemId>,
        preview_active: bool,
    ) -> bool {
        // A fresh press follows no gateway yet. Cleared here rather than
        // only popped on the way out, so a panic caught above while a
        // gateway was followed does not leave it marked as a loop.
        self.following_gateways.clear();
        self.execute_command_following(host, playout, source, item, preview_active)
    }

    /// [`Rundown::execute_command`] reached through a command gateway: the
    /// gateways followed so far are kept.
    pub(crate) fn execute_command_following(
        &mut self,
        host: &dyn Host,
        playout: PlayoutType,
        source: ActionSource,
        item: Option<ItemId>,
        preview_active: bool,
    ) -> bool {
        let Some(mut current) = item.or(self.current).filter(|&id| self.tree.contains(id)) else {
            return true;
        };

        // Dropdown group: the group is a chooser, not a container to fire as
        // a whole. Every action aimed at it goes to the child selected in it.
        if self.tree.is_group(current) && self.tree.command(current).treat_as_dropdown() {
            let children = self.tree.children(Some(current));
            if !children.is_empty() {
                let last = children.len() as i32 - 1;
                let chosen = self.tree.command(current).dropdown_index().clamp(0, last);
                current = children[chosen as usize];
            }
        }

        if source == ActionSource::GpiPulse && !self.tree.command(current).allow_gpi() {
            return true; // GPI pulses cannot trigger this item.
        }

        // Disabled items, and items inside a disabled group, do nothing.
        if self.effective_disabled(current) {
            return true;
        }

        let is_group = self.tree.is_group(current);
        let parent = self.tree.parent(current);
        let kind = self.kind(current);

        // Nothing is sent to a locked channel. In preview mode it is the
        // preview channel that is checked.
        if !is_group {
            let device = self.tree.item(current).device_name.clone();
            let channel = self.lock_channel(host, current, preview_active);
            if host.is_channel_locked(&device, channel) {
                self.effects.push(Effect::Statusbar {
                    message: format!("Channel {channel} is locked on {device}"),
                    timeout_ms: 3000,
                    error: true,
                });
                return true;
            }
        }

        match kind {
            // An autoplay or focus gateway that is executed jumps the
            // selection to its partner and plays nothing.
            ItemKind::AutoPlayGateway | ItemKind::FocusGateway => {
                self.focus_jump_from(host, current);
                return true;
            }
            ItemKind::CommandGateway => {
                return self.execute_command_gateway(host, current, playout, source)
            }
            _ => {}
        }

        let parent_auto_play = parent
            .is_some_and(|group| self.tree.is_group(group) && self.tree.command(group).auto_play());

        if playout == PlayoutType::Next && parent_auto_play {
            // Next on a row of an autoplay group steps the group's chain.
            self.auto_play_next_item(self.current_auto_play);
            return true;
        }

        // The channel as configured, before any preview override: this is the
        // channel the "last fired" mark is kept by.
        let channel = self.tree.command(current).channel();
        if host.active_indicator_per_channel() {
            if let Some(&previous) = self.current_playing.get(&channel) {
                if let Some(node) = self.tree.get_mut(previous) {
                    node.active = false;
                }
            }
        } else {
            // Legacy mode: one mark for the whole rundown.
            for previous in std::mem::take(&mut self.current_playing).into_values() {
                if let Some(node) = self.tree.get_mut(previous) {
                    node.active = false;
                }
            }
        }
        self.tree.node_mut(current).active = true;

        // A stop or a clear is not something going up: it darkens the Simple
        // Mode key instead of lighting it.
        if playout.takes_off_air() {
            self.effects.push(Effect::ItemStopped {
                item: current,
                channel,
                whole_channel: playout == PlayoutType::ClearChannel,
            });
        } else {
            self.effects.push(Effect::ItemFired {
                item: current,
                channel,
            });
        }
        self.effects.push(Effect::Executed {
            item: current,
            playout,
            channel,
        });

        // A top level movie with AutoPlay is played directly (Next) instead of
        // with LOADBG AUTO (Play), which does not start on an empty layer.
        let mut execute = playout;
        if playout == PlayoutType::Play
            && parent.is_none()
            && kind == ItemKind::Movie
            && self.tree.command(current).auto_play()
        {
            execute = PlayoutType::Next;
        }
        self.run(host, current, execute, playout, preview_active);
        self.current_playing.insert(channel, current);

        // Global autostep: the selection moves on after a play.
        if host.autostep_mode() && matches!(playout, PlayoutType::Play | PlayoutType::PlayNow) {
            self.autostep_highlight = None;
            if is_group {
                // An expanded group is stepped into; a collapsed one stays
                // selected.
                let first = self.tree.child(Some(current), 0);
                if let (true, Some(first)) = (self.tree.node(current).expanded, first) {
                    let previous = self.current;
                    self.set_current(Some(first));
                    self.effects.push(Effect::CurrentItemChanged {
                        current: Some(first),
                        previous,
                    });
                }
            } else {
                self.select_item_below();
            }
            self.autostep_highlight = self.current;
        }

        if is_group {
            let group_auto_play = self.tree.command(current).auto_play();
            if playout == PlayoutType::Next && group_auto_play {
                if self.current_auto_play.is_some() {
                    self.auto_play_next_item(self.current_auto_play);
                }
            } else if playout == PlayoutType::PauseResume && group_auto_play {
                if let Some(playing) = self.current_auto_play.filter(|&id| self.tree.contains(id)) {
                    self.apply_preview_override(host, playing, preview_active);
                    self.effects.push(Effect::Execute {
                        item: playing,
                        playout,
                    });
                }
            } else if matches!(playout, PlayoutType::Play | PlayoutType::Load) && group_auto_play {
                self.start_group_auto_play(host, current, playout, preview_active);
            } else {
                // Every row directly in the group gets the command.
                for child in self.tree.children(Some(current)).to_vec() {
                    if self.skip_locked(host, child, preview_active) {
                        continue;
                    }
                    self.remove_item_from_auto_play_queue(child);
                    self.run(host, child, playout, playout, preview_active);
                }
            }
        } else if let Some(group) = parent.filter(|&group| self.tree.is_group(group)) {
            // A row of an autoplay group was played: it and the rows after it
            // become the group's chain.
            if playout == PlayoutType::Play && parent_auto_play {
                let from = self.tree.row(current).unwrap_or(0);
                let queue: Vec<ItemId> = self.tree.children(Some(group))[from..]
                    .iter()
                    .copied()
                    .filter(|&row| self.queueable_movie_or_still(row))
                    .collect();
                if !queue.is_empty() {
                    self.queues.push(AutoPlayQueue {
                        queue,
                        group: Some(group),
                        pending_end_of_clip: false,
                        is_top_level_chain: false,
                        preview: preview_active,
                    });
                }
            }
        } else if playout == PlayoutType::Play && self.queueable(current) {
            // A top level item with AutoPlay: a chain of one, so that its end
            // can start the next top level row.
            self.queues.push(AutoPlayQueue {
                queue: vec![current],
                group: None,
                pending_end_of_clip: false,
                is_top_level_chain: true,
                preview: preview_active,
            });
            self.set_current_auto_play(Some(current));
        }

        true
    }

    /// Play or Load on a group with AutoPlay: the first queueable row is
    /// started and the rest wait in a queue; rows that cannot be queued are
    /// played at once with the group.
    fn start_group_auto_play(
        &mut self,
        host: &dyn Host,
        group: ItemId,
        playout: PlayoutType,
        preview_active: bool,
    ) {
        // The group's AutoPlay is put on its movies and stills first, one and
        // two levels down, so that they report their ends.
        for child in self.tree.children(Some(group)).to_vec() {
            self.sync_auto_play(child, true, false);
            if self.tree.is_group(child) {
                for inner in self.tree.children(Some(child)).to_vec() {
                    self.sync_auto_play(inner, true, false);
                }
            }
        }

        let mut queue = Vec::new();
        let mut is_first = true;
        for (row, collapsed_inner_group) in self.candidates(group) {
            if collapsed_inner_group {
                if is_first {
                    // A collapsed inner group goes up as one batch.
                    for inner in self.tree.children(Some(row)).to_vec() {
                        self.run(host, inner, playout, playout, preview_active);
                    }
                    if playout == PlayoutType::Load {
                        break;
                    }
                    if let Some(trigger) = self.trigger_child(row, false) {
                        queue.push(trigger);
                        self.set_current_auto_play(Some(trigger));
                    }
                } else {
                    // Kept as a placeholder and played when it is reached.
                    queue.push(row);
                }
                is_first = false;
                continue;
            }

            if self.skip_locked(host, row, preview_active) {
                continue;
            }

            let is_gateway = self.kind(row) == ItemKind::AutoPlayGateway;
            if self.queueable_movie_or_still(row) {
                if is_first {
                    let execute =
                        if playout == PlayoutType::Play && self.kind(row) == ItemKind::Movie {
                            PlayoutType::Next
                        } else {
                            playout
                        };
                    self.run(host, row, execute, playout, preview_active);
                    if playout == PlayoutType::Load {
                        break;
                    }
                    self.set_current_auto_play(Some(row));
                }
                queue.push(row);
                is_first = false;
            } else if is_gateway && !is_first {
                queue.push(row);
            } else if !is_gateway {
                self.run(host, row, playout, playout, preview_active);
            }
        }

        if !queue.is_empty() {
            self.queues.push(AutoPlayQueue {
                queue,
                group: Some(group),
                pending_end_of_clip: false,
                is_top_level_chain: self.tree.parent(group).is_none(),
                preview: preview_active,
            });
        }
    }

    fn sync_auto_play(&mut self, id: ItemId, auto_play: bool, templates_too: bool) {
        let takes = match self.kind(id) {
            ItemKind::Movie | ItemKind::Still => true,
            ItemKind::Template => templates_too,
            _ => false,
        };
        if takes {
            self.tree.command_mut(id).set_auto_play(auto_play);
        }
    }

    /// `autoPlayChanged`: AutoPlay was switched in the Inspector with a group
    /// current. The group's movies, stills and templates follow it, one and
    /// two levels down.
    pub fn auto_play_changed(&mut self, auto_play: bool) {
        let Some(current) = self.current else { return };
        for child in self.tree.children(Some(current)).to_vec() {
            self.sync_auto_play(child, auto_play, true);
            if self.tree.is_group(child) {
                for inner in self.tree.children(Some(child)).to_vec() {
                    self.sync_auto_play(inner, auto_play, true);
                }
            }
        }
    }

    // ----- the queue advancing -----

    /// `autoPlayNextRundownItem`: Next on an autoplay group. The item at the
    /// front of the queue that holds `source` is executed with Next.
    pub fn auto_play_next_item(&mut self, source: Option<ItemId>) {
        let Some(source) = source else { return };
        let Some(info) = self.queues.iter().find(|info| info.queue.contains(&source)) else {
            return;
        };
        let front = info.queue[0];
        self.effects.push(Effect::Execute {
            item: front,
            playout: PlayoutType::Next,
        });
        self.set_current_auto_play(Some(front));
    }

    /// For a movie about to hand over: the item that would play next, and
    /// whether it is across a top level boundary.
    fn peek_next(&self, index: usize, source: ItemId) -> Option<(ItemId, bool)> {
        let info = &self.queues[index];
        if let Some(&next) = info.queue.get(1) {
            return Some((next, false));
        }

        // The movie is last in its queue. If the group loops, the next item
        // is the first the rebuilt queue would start with.
        if let Some(group) = info.group.filter(|&group| self.tree.is_group(group)) {
            if self.tree.command(group).group_loop() {
                let mut peek = None;
                for &child in self.tree.children(Some(group)) {
                    if peek.is_some() {
                        break;
                    }
                    if self.tree.is_group(child) {
                        if self.tree.node(child).expanded {
                            peek = self
                                .tree
                                .children(Some(child))
                                .iter()
                                .copied()
                                .find(|&inner| self.queueable(inner));
                        } else {
                            // A collapsed inner group is a batch.
                            peek = Some(child);
                        }
                    } else if self.queueable(child) {
                        peek = Some(child);
                    }
                }
                if let Some(next) = peek {
                    return Some((next, false));
                }
            }
        }

        // For a top level chain: the next top level row, if it continues.
        if info.is_top_level_chain {
            let top = info
                .group
                .or_else(|| Some(source).filter(|&id| self.tree.parent(id).is_none()))?;
            let row = self.tree.top_level().iter().position(|&id| id == top)?;
            let next = *self.tree.top_level().get(row + 1)?;
            if self.continues_chain(next) {
                return Some((next, true));
            }
        }
        None
    }

    /// `autoPlayRundownItem`: an item of a chain reports that the next may
    /// start. A movie reports twice: when it has started, so that the next
    /// movie can be loaded behind it (LOADBG AUTO), and, if asked with
    /// [`Effect::RequestEndOfClip`], when it is about to end. A still or a
    /// template reports when its duration has run out.
    ///
    /// Only the item at the front of its queue is listened to.
    pub fn auto_play_item(&mut self, host: &dyn Host, source: ItemId) {
        if !self.tree.contains(source) {
            return;
        }
        let Some(index) = self
            .queues
            .iter()
            .position(|info| info.queue.contains(&source))
        else {
            return;
        };
        if self.queues[index].queue[0] != source {
            return; // A stale report from further back in the queue.
        }

        let mut previous_is_still = self.kind(source) == ItemKind::Still;
        let previous_is_movie = self.kind(source) == ItemKind::Movie;

        // A movie reports as soon as it runs. If what follows is a still, a
        // batch, or anything across a top level boundary, it cannot be loaded
        // behind the movie: playing it now would cut the movie off. The movie
        // is asked to report again at its end and the queue waits.
        if previous_is_movie && !self.queues[index].pending_end_of_clip {
            if let Some((next, cross_chain)) = self.peek_next(index, source) {
                if self.kind(next) == ItemKind::Still || self.tree.is_group(next) || cross_chain {
                    self.effects.push(Effect::RequestEndOfClip { item: source });
                    self.queues[index].pending_end_of_clip = true;
                    return;
                }
            }
        }
        self.queues[index].pending_end_of_clip = false;
        self.queues[index].queue.remove(0);

        if !self.pass_gateways(host, index) {
            return; // The chain left for another rundown.
        }

        // Collapsed inner groups at the front are played as batches.
        while let Some(&front) = self.queues[index].queue.first() {
            if !self.tree.is_group(front) {
                break;
            }
            let preview = self.queues[index].preview;
            for inner in self.tree.children(Some(front)).to_vec() {
                self.carry_preview(host, inner, preview);
                self.effects.push(Effect::Execute {
                    item: inner,
                    playout: PlayoutType::Play,
                });
                self.fire_auto_play_activity(host, inner);
            }
            self.queues[index].queue.remove(0);
            // After a batch the next item is played directly.
            previous_is_still = true;
        }

        if let Some(&next) = self.queues[index].queue.first() {
            // After a still (or a batch) a movie is played directly: a still
            // never ends on the server, so LOADBG AUTO would never fire.
            let playout = if previous_is_still && self.kind(next) == ItemKind::Movie {
                PlayoutType::Next
            } else {
                PlayoutType::Play
            };
            let preview = self.queues[index].preview;
            self.carry_preview(host, next, preview);
            self.effects.push(Effect::Execute {
                item: next,
                playout,
            });
            self.set_current_auto_play(Some(next));
            self.fire_auto_play_activity(host, next);
            return;
        }

        // The queue is empty: loop the group, chain on, or stop.
        if self.restart_loop(host, index) {
            return;
        }
        self.auto_play_highlight = None;
        if self.queues[index].is_top_level_chain {
            self.chain_to_next_top_level_item(host, index, source);
        } else {
            self.queues.remove(index);
        }
    }

    /// Gateways at the front of a queue. An exit is a marker and is skipped.
    /// An entrance replaces the queue with what follows its exit. Returns
    /// false when the exit is in another rundown and the queue is gone.
    fn pass_gateways(&mut self, host: &dyn Host, index: usize) -> bool {
        let mut passed = Vec::new();
        while let Some(&front) = self.queues[index].queue.first() {
            if self.kind(front) != ItemKind::AutoPlayGateway {
                break;
            }
            let Some(props) = self.tree.command(front).gateway().cloned() else {
                self.queues[index].queue.remove(0);
                continue;
            };
            if props.is_exit {
                self.queues[index].queue.remove(0);
                continue;
            }
            // Entrances that lead to each other round in a circle, with the
            // rows between jumped over each time, would loop here for ever
            // and freeze the window. An entrance met again in one hand-over
            // is skipped, as an entrance whose exit is just above it is.
            if passed.contains(&front) {
                self.queues[index].queue.remove(0);
                continue;
            }
            passed.push(front);

            let selected = props
                .effective_exit_label(host.time_of_day_ms())
                .to_string();
            let container = self.queues[index].group;
            let rows = self.tree.children(container).to_vec();

            let entrance = rows.iter().position(|&row| row == front);
            let mut first_exit = None;
            let mut exit = None;
            for (at, &row) in rows.iter().enumerate() {
                if let Some(other) = self.tree.command(row).gateway() {
                    if other.is_exit && other.gateway_id == props.gateway_id {
                        first_exit.get_or_insert(at);
                        if other.exit_label == selected {
                            exit = Some(at);
                        }
                    }
                }
            }
            // The first exit stands in when the selected label is not there.
            let Some(exit) = exit.or(first_exit) else {
                self.set_current_auto_play(None);
                self.queues.remove(index);
                self.effects.push(Effect::CrossTabGateway {
                    gateway_id: props.gateway_id,
                    exit_label: selected,
                });
                return false;
            };

            // An exit above its entrance with nothing playable between them
            // would go round for ever: the entrance is skipped.
            if let Some(entrance) = entrance.filter(|&entrance| exit < entrance) {
                if !rows[exit + 1..entrance]
                    .iter()
                    .any(|&row| self.queueable(row))
                {
                    self.queues[index].queue.remove(0);
                    continue;
                }
            }

            let mut rebuilt = Vec::new();
            for &row in &rows[exit + 1..] {
                let takes =
                    |id: ItemId| self.queueable(id) || self.kind(id) == ItemKind::AutoPlayGateway;
                if self.tree.is_group(row) {
                    if self.tree.node(row).expanded {
                        rebuilt.extend(
                            self.tree
                                .children(Some(row))
                                .iter()
                                .copied()
                                .filter(|&inner| takes(inner)),
                        );
                    } else {
                        rebuilt.push(row);
                    }
                } else if takes(row) {
                    rebuilt.push(row);
                }
            }
            self.queues[index].queue = rebuilt;
        }
        true
    }

    /// A queue has run out in a group with Loop: the queue is built again and
    /// its first item played. Returns whether the chain goes on.
    fn restart_loop(&mut self, host: &dyn Host, index: usize) -> bool {
        let Some(group) = self.queues[index]
            .group
            .filter(|&group| self.tree.is_group(group))
        else {
            return false;
        };
        if !self.tree.command(group).group_loop() {
            return false;
        }

        let mut queue = Vec::new();
        let mut is_first = true;
        for (row, collapsed_inner_group) in self.candidates(group) {
            if collapsed_inner_group {
                if is_first {
                    for inner in self.tree.children(Some(row)).to_vec() {
                        let preview = self.queues[index].preview;
                        self.carry_preview(host, inner, preview);
                        self.effects.push(Effect::Execute {
                            item: inner,
                            playout: PlayoutType::Play,
                        });
                        self.fire_auto_play_activity(host, inner);
                    }
                    if let Some(trigger) = self.trigger_child(row, true) {
                        queue.push(trigger);
                        self.set_current_auto_play(Some(trigger));
                    }
                } else {
                    queue.push(row);
                }
                is_first = false;
                continue;
            }

            if self.queueable_movie_or_still(row) {
                queue.push(row);
                if is_first {
                    let playout = if self.kind(row) == ItemKind::Movie {
                        PlayoutType::Next
                    } else {
                        PlayoutType::Play
                    };
                    let preview = self.queues[index].preview;
                    self.carry_preview(host, row, preview);
                    self.effects.push(Effect::Execute { item: row, playout });
                    self.set_current_auto_play(Some(row));
                    self.fire_auto_play_activity(host, row);
                    is_first = false;
                }
            } else if self.kind(row) == ItemKind::AutoPlayGateway && !is_first {
                queue.push(row);
            }
        }

        if queue.is_empty() {
            return false;
        }
        self.queues[index].queue = queue;
        true
    }

    /// `chainToNextTopLevelItem`: a top level chain has run out. The queue is
    /// dropped, and the next top level row is played if it has AutoPlay.
    /// Gateways on the way are followed: an exit marker is stepped over, an
    /// entrance jumps to after its exit.
    fn chain_to_next_top_level_item(&mut self, host: &dyn Host, index: usize, last: ItemId) {
        let top = self.queues[index].group.or_else(|| {
            Some(last).filter(|&id| self.tree.contains(id) && self.tree.parent(id).is_none())
        });
        self.queues.remove(index);

        let Some(top) = top else { return };
        let rows = self.tree.top_level().to_vec();
        let Some(row) = rows.iter().position(|&id| id == top) else {
            return;
        };

        let mut next = row + 1;
        while next < rows.len() {
            let candidate = rows[next];
            if self.kind(candidate) != ItemKind::AutoPlayGateway {
                break;
            }
            let Some(props) = self.tree.command(candidate).gateway().cloned() else {
                return;
            };
            if props.is_exit {
                next += 1;
                continue;
            }

            let selected = props
                .effective_exit_label(host.time_of_day_ms())
                .to_string();
            let mut first_exit = None;
            let mut exit = None;
            for (at, &other_row) in rows.iter().enumerate().skip(next + 1) {
                if let Some(other) = self.tree.command(other_row).gateway() {
                    if other.is_exit && other.gateway_id == props.gateway_id {
                        first_exit.get_or_insert(at);
                        if other.exit_label == selected {
                            exit = Some(at);
                            break;
                        }
                    }
                }
            }
            let Some(exit) = exit.or(first_exit) else {
                self.effects.push(Effect::CrossTabGateway {
                    gateway_id: props.gateway_id,
                    exit_label: selected,
                });
                return;
            };
            next = exit + 1;
        }

        let Some(&next_top) = rows.get(next) else {
            return;
        };
        if self.continues_chain(next_top) {
            // executeCommand builds the next queue and makes the calls.
            self.execute_command(
                host,
                PlayoutType::Play,
                ActionSource::KeyPress,
                Some(next_top),
                false,
            );
        }
    }

    // ----- trigger banks -----

    /// `assignBank`: the bank's hotkey with Assign held, on the current row.
    /// The same bank again takes it off. A row in another rundown that held
    /// the bank is returned, for its command's bank number to be cleared
    /// there with [`Rundown::clear_bank_number`].
    pub fn assign_bank(&mut self, bank: i32) -> Option<crate::banks::BankHolder> {
        let current = self.current?;
        let me = (self.id, current);

        if self.banks.bank_of(me) == Some(bank) {
            self.tree.command_mut(current).set_trigger_bank(0);
            if self.banks.unassign(bank) {
                self.effects.push(Effect::BankAssignmentChanged {
                    bank,
                    assigned: false,
                });
            }
            return None;
        }

        let mut elsewhere = None;
        if let Some(previous) = self.banks.holder(bank) {
            if previous.0 == self.id {
                self.clear_bank_number(previous.1);
            } else {
                elsewhere = Some(previous);
            }
        }
        for changed in self.banks.assign(bank, me) {
            self.effects.push(Effect::BankAssignmentChanged {
                bank: changed,
                assigned: changed == bank,
            });
        }
        self.tree.command_mut(current).set_trigger_bank(bank);
        elsewhere
    }

    /// Takes the bank number off a row's command, when another row has taken
    /// its bank.
    pub fn clear_bank_number(&mut self, id: ItemId) {
        if let Some(node) = self.tree.get_mut(id) {
            node.item.command.set_trigger_bank(0);
        }
    }

    /// `bankTriggered`: a bank's hotkey. The item itself answers the bank's
    /// own trigger; the rundown only moves the "last fired" mark of the
    /// item's channel to it. Returns the row when the bank is held here.
    pub fn bank_triggered(&mut self, host: &dyn Host, bank: i32) -> Option<ItemId> {
        let (rundown, item) = self.banks.holder(bank)?;
        if rundown != self.id || !self.tree.contains(item) {
            return None;
        }
        let channel = self.tree.command(item).channel();
        if host.active_indicator_per_channel() {
            if let Some(&previous) = self.current_playing.get(&channel) {
                if let Some(node) = self.tree.get_mut(previous) {
                    node.active = false;
                }
            }
        } else {
            for previous in std::mem::take(&mut self.current_playing).into_values() {
                if let Some(node) = self.tree.get_mut(previous) {
                    node.active = false;
                }
            }
        }
        self.current_playing.insert(channel, item);
        Some(item)
    }
}

#[cfg(test)]
#[path = "playout_tests.rs"]
mod tests;

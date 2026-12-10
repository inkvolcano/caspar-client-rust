//! Remote control of the rundown over OSC: the `/control/...` addresses
//! `RundownTreeWidget::configureOscSubscriptions` listens on while Allow
//! Remote Triggering is on.

use crate::effect::Effect;
use crate::item::{types, RundownCommand};
use crate::playout::{ActionSource, PlayoutType};
use crate::playout_engine::Host;
use crate::rundown::Rundown;
use crate::tree::ItemId;

/// One of the rundown's OSC controls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RundownControl {
    /// Move the selection up.
    Up,
    /// Move the selection down.
    Down,
    /// Move the selection to the top.
    Top,
    /// Move the selection to the bottom.
    Bottom,
    /// Play Now on the current row, or on the rows of the current group, that
    /// play on the channel given as the argument.
    PlayNowIfChannel,
    /// Run a playout action on the selected item.
    Command(PlayoutType),
}

/// Every address [`RundownControl::from_address`] knows: what
/// `RundownTreeWidget::configureOscSubscriptions` subscribes while the
/// rundown's Allow Remote Triggering is on.
pub const RUNDOWN_CONTROL_ADDRESSES: [&str; 17] = [
    "/control/up",
    "/control/down",
    "/control/top",
    "/control/bottom",
    "/control/playnowifchannel",
    "/control/stop",
    "/control/play",
    "/control/playnow",
    "/control/load",
    "/control/pause",
    "/control/next",
    "/control/update",
    "/control/invoke",
    "/control/preview",
    "/control/clear",
    "/control/clearvideolayer",
    "/control/clearchannel",
];

impl RundownControl {
    /// The control an OSC address names (`Osc::RUNDOWN_CONTROL_*_FILTER`).
    pub fn from_address(address: &str) -> Option<RundownControl> {
        Some(match address {
            "/control/up" => RundownControl::Up,
            "/control/down" => RundownControl::Down,
            "/control/top" => RundownControl::Top,
            "/control/bottom" => RundownControl::Bottom,
            "/control/playnowifchannel" => RundownControl::PlayNowIfChannel,
            "/control/stop" => RundownControl::Command(PlayoutType::Stop),
            "/control/play" => RundownControl::Command(PlayoutType::Play),
            "/control/playnow" => RundownControl::Command(PlayoutType::PlayNow),
            "/control/load" => RundownControl::Command(PlayoutType::Load),
            "/control/pause" => RundownControl::Command(PlayoutType::PauseResume),
            "/control/next" => RundownControl::Command(PlayoutType::Next),
            "/control/update" => RundownControl::Command(PlayoutType::Update),
            "/control/invoke" => RundownControl::Command(PlayoutType::Invoke),
            "/control/preview" => RundownControl::Command(PlayoutType::Preview),
            "/control/clear" => RundownControl::Command(PlayoutType::Clear),
            "/control/clearvideolayer" => RundownControl::Command(PlayoutType::ClearVideoLayer),
            "/control/clearchannel" => RundownControl::Command(PlayoutType::ClearChannel),
            _ => return None,
        })
    }
}

impl<C: RundownCommand> Rundown<C> {
    /// `getAllowRemoteTriggering`.
    pub fn allow_remote_triggering(&self) -> bool {
        self.allow_remote_triggering
    }

    /// `allowRemoteTriggering`: the rundown's own switch, saved with it.
    pub fn set_allow_remote_triggering(&mut self, enabled: bool) {
        self.allow_remote_triggering = enabled;
    }

    /// An OSC control message for the active rundown. `argument` is the
    /// message's first argument as an integer, `None` when it has none.
    /// Every control but [`RundownControl::PlayNowIfChannel`] acts on an
    /// argument above zero (a button going down) and ignores the rest.
    ///
    /// `preview_active` is as for [`Rundown::execute_command`]. Returns
    /// whether the control did anything.
    pub fn remote_control(
        &mut self,
        host: &dyn Host,
        control: RundownControl,
        argument: Option<i32>,
        preview_active: bool,
    ) -> bool {
        if !self.allow_remote_triggering {
            return false;
        }
        let Some(argument) = argument else {
            return false;
        };

        if control == RundownControl::PlayNowIfChannel {
            return self.play_now_if_channel(host, argument, preview_active);
        }
        if argument <= 0 {
            return false;
        }
        match control {
            RundownControl::Up => self.select_item_above(),
            RundownControl::Down => self.select_item_below(),
            RundownControl::Top => self.select_edge_item(false),
            RundownControl::Bottom => self.select_edge_item(true),
            RundownControl::Command(playout) => {
                let Some(current) = self.current else {
                    return false;
                };
                self.execute_command(
                    host,
                    playout,
                    ActionSource::KeyPress,
                    Some(current),
                    preview_active,
                );
            }
            RundownControl::PlayNowIfChannel => {}
        }
        true
    }

    fn play_now_if_channel(&mut self, host: &dyn Host, channel: i32, preview_active: bool) -> bool {
        let Some(current) = self.current else {
            return false;
        };
        let rows = if self.tree.is_group(current) {
            self.tree.children(Some(current)).to_vec()
        } else {
            vec![current]
        };
        let mut played = false;
        for row in rows {
            if !self.tree.contains(row) {
                continue;
            }
            let item = self.tree.item(row);
            // Only CasparCG devices.
            if !host.is_caspar_device(&item.device_name) || item.command.channel() != channel {
                continue;
            }
            self.execute_command(
                host,
                PlayoutType::PlayNow,
                ActionSource::KeyPress,
                Some(row),
                preview_active,
            );
            played = true;
        }
        played
    }
}

/// The verbs of `Osc::ITEM_CONTROL_*_FILTER` (`/control/#UID#/<verb>`), in
/// the order a widget subscribes them.
const ITEM_VERBS: [(&str, PlayoutType); 12] = [
    ("stop", PlayoutType::Stop),
    ("play", PlayoutType::Play),
    ("playnow", PlayoutType::PlayNow),
    ("load", PlayoutType::Load),
    ("pause", PlayoutType::PauseResume),
    ("next", PlayoutType::Next),
    ("update", PlayoutType::Update),
    ("invoke", PlayoutType::Invoke),
    ("preview", PlayoutType::Preview),
    ("clear", PlayoutType::Clear),
    ("clearvideolayer", PlayoutType::ClearVideoLayer),
    ("clearchannel", PlayoutType::ClearChannel),
];

/// The last path segment of an item control address for a playout type.
pub fn item_verb(playout: PlayoutType) -> Option<&'static str> {
    ITEM_VERBS
        .iter()
        .find(|(_, p)| *p == playout)
        .map(|(verb, _)| *verb)
}

/// `Osc::ITEM_CONTROL_<verb>_FILTER` with `#UID#` replaced, as
/// `configureOscSubscriptions` makes it. An empty id is kept as it is
/// (`/control//play`): the original subscribes that too.
pub fn item_control_address(uid: &str, playout: PlayoutType) -> Option<String> {
    item_verb(playout).map(|verb| format!("/control/{uid}/{verb}"))
}

/// The id and the playout type of an item control address; `None` for any
/// other address, the rundown's own controls (`/control/play`) included.
pub fn parse_item_control_address(address: &str) -> Option<(&str, PlayoutType)> {
    let rest = address.strip_prefix("/control/")?;
    let (uid, verb) = rest.rsplit_once('/')?;
    let playout = ITEM_VERBS.iter().find(|(v, _)| *v == verb)?.1;
    Some((uid, playout))
}

/// The id a trigger bank answers to: `bank<N>`
/// (`configureBankOscSubscriptions`), so bank 3 is `/control/bank3/play`.
pub fn bank_uid(bank: i32) -> String {
    format!("bank{bank}")
}

/// The bank a control id names, for ids [`bank_uid`] makes.
pub fn bank_of_uid(uid: &str) -> Option<i32> {
    let digits = uid.strip_prefix("bank")?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// The playout types a trigger bank answers to, the same for every item type
/// (`configureBankOscSubscriptions`).
pub const BANK_CONTROLS: [PlayoutType; 9] = [
    PlayoutType::Stop,
    PlayoutType::Play,
    PlayoutType::PlayNow,
    PlayoutType::Load,
    PlayoutType::PauseResume,
    PlayoutType::Next,
    PlayoutType::Clear,
    PlayoutType::ClearVideoLayer,
    PlayoutType::ClearChannel,
];

/// The playout types an item of this type answers to on its own
/// `/control/<id>/...` addresses: the subscriptions its widget's
/// `configureOscSubscriptions` makes. Gateways, separators and Stop Auto
/// Loops have none; an unknown type has none.
pub fn item_controls(type_name: &str) -> &'static [PlayoutType] {
    use PlayoutType::{
        Clear as C, ClearChannel as CC, ClearVideoLayer as CV, Invoke as I, Load as L, Next as N,
        PauseResume as Pa, Play as P, PlayNow as PN, Preview as Pv, Stop as S, Update as U,
    };
    // Checked widget by widget against src/Widgets/Rundown/Rundown*Widget.cpp.
    const PROPERTIES: &[PlayoutType] = &[S, P, PN, U, C, CV, CC];
    const NEXT_PROPERTIES: &[PlayoutType] = &[S, P, PN, N, U, C, CV, CC];
    const INPUT: &[PlayoutType] = &[S, P, PN, L, Pa, C, CV, CC];
    const STILL: &[PlayoutType] = &[S, P, PN, L, Pa, N, C, CV, CC];
    match type_name {
        // Property and command items: stop, play, play now, update, clears.
        "BLENDMODE" | "BRIGHTNESS" | "CHROMAKEY" | "CLIP" | "COMMIT" | "CONTRAST" | "CROP"
        | "GPIOUTPUT" | "GRID" | "HTTPGET" | "HTTPPOST" | "KEYER" | "LEVELS" | "OSCOUTPUT"
        | "PRINT" | "RESET" | "ROTATION" | "SATURATION" | "SHELLCOMMAND" | "VOLUME" => PROPERTIES,
        "ANCHOR" | "CLEAROUTPUT" | "FILL" | "OPACITY" | "PERSPECTIVE" => NEXT_PROPERTIES,
        "DECKLINKINPUT" | "IMAGESCROLLER" | "NDIINPUT" | "ROUTECHANNEL" | "ROUTEVIDEOLAYER" => {
            INPUT
        }
        "FADETOBLACK" | "SOLIDCOLOR" | types::STILL => STILL,
        "FILERECORDER" => &[S, P, PN, C, CV, CC],
        "PLAYOUTCOMMAND" => &[P, PN],
        types::AUDIO => &[S, P, PN, L, Pa, N, U, C, CV, CC],
        "HTML" => &[S, P, PN, L, Pa, U, Pv, C, CV, CC],
        types::MOVIE => &[S, P, PN, L, Pa, N, U, Pv, C, CV, CC],
        types::TEMPLATE => &[S, P, PN, L, N, U, I, Pv, C, CV, CC],
        "CUSTOMCOMMAND" => &[S, P, PN, L, Pa, N, U, I, Pv, C, CV, CC],
        types::GROUP => &[S, P, L, Pa, N, U, I, C, CV, CC],
        _ => &[],
    }
}

/// `RundownWidgetHelper::logPlayoutAction`'s action names.
fn action_name(playout: PlayoutType) -> &'static str {
    match playout {
        PlayoutType::Stop => "Stop",
        PlayoutType::Play | PlayoutType::PlayNow => "Play",
        PlayoutType::Load => "Load",
        PlayoutType::PauseResume => "Pause",
        PlayoutType::Next => "Next",
        PlayoutType::Update => "Update",
        PlayoutType::Invoke => "Invoke",
        PlayoutType::Preview => "Preview",
        PlayoutType::Clear => "Clear",
        PlayoutType::ClearVideoLayer => "Clear VL",
        PlayoutType::ClearChannel => "Clear CH",
    }
}

impl<C: RundownCommand> Rundown<C> {
    /// The OSC addresses this rundown's rows listen on: each row's own
    /// `/control/<id>/<verb>` while its Allow Remote Triggering is on, and
    /// `/control/bank<N>/<verb>` for a row that holds a trigger bank (which
    /// needs no switch). Duplicates are kept out.
    pub fn item_control_addresses(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for id in self.tree.all() {
            let item = self.tree.item(id);
            if item.command.allow_remote_triggering() {
                for &playout in item_controls(&item.type_name) {
                    if let Some(address) =
                        item_control_address(item.command.remote_trigger_id(), playout)
                    {
                        out.push(address);
                    }
                }
            }
            let bank = item.command.trigger_bank();
            if bank > 0 {
                for playout in BANK_CONTROLS {
                    if let Some(address) = item_control_address(&bank_uid(bank), playout) {
                        out.push(address);
                    }
                }
            }
        }
        out.sort();
        out.dedup();
        out
    }

    /// The rows whose own OSC subscription matches `/control/<uid>/<verb>`:
    /// Allow Remote Triggering on, this remote trigger id, and an item type
    /// that subscribes the verb. In row order.
    pub fn rows_for_item_control(&self, uid: &str, playout: PlayoutType) -> Vec<ItemId> {
        self.tree
            .all()
            .into_iter()
            .filter(|&id| {
                let item = self.tree.item(id);
                item.command.allow_remote_triggering()
                    && item.command.remote_trigger_id() == uid
                    && item_controls(&item.type_name).contains(&playout)
            })
            .collect()
    }

    /// The rows that answer a trigger bank's OSC addresses: those whose
    /// command holds the bank. In row order.
    pub fn rows_for_bank(&self, bank: i32) -> Vec<ItemId> {
        if bank <= 0 {
            return Vec::new();
        }
        self.tree
            .all()
            .into_iter()
            .filter(|&id| self.tree.command(id).trigger_bank() == bank)
            .collect()
    }

    /// One row's own OSC control (`<Widget>::<verb>ControlSubscriptionReceived`).
    /// `argument` is the message's first argument as `QVariant::toInt` reads
    /// it, `None` when there is none. Acts on an argument above zero while the
    /// row allows remote triggering: the preview channel override is cleared,
    /// a row on a locked channel is skipped, and otherwise the row executes
    /// and the log panel gets "`<Action> (OSC)`".
    ///
    /// A plain row executes by itself ([`Effect::Execute`]), as the widget's
    /// own `executeCommand` did: the rundown's disabled and lock rules are not
    /// asked. A group goes through the rundown when it is at the top level
    /// (`RundownGroupWidget::executeOscCommand` fires `ExecuteRundownItemEvent`)
    /// and does nothing when it is inside another group; with Play it also
    /// reports its duration and, when `mark_used_items` is on, marks itself
    /// used. `preview_active` is as for [`Rundown::execute_command`].
    ///
    /// Returns whether the row acted.
    pub fn item_remote_trigger(
        &mut self,
        host: &dyn Host,
        item: ItemId,
        playout: PlayoutType,
        argument: Option<i32>,
        preview_active: bool,
        mark_used_items: bool,
    ) -> bool {
        if !self.tree.contains(item) || !self.tree.command(item).allow_remote_triggering() {
            return false;
        }
        if argument.is_none_or(|a| a <= 0) {
            return false;
        }
        self.tree.command_mut(item).clear_channel_override();
        if self.item_channel_locked(host, item) {
            return false;
        }
        if self.tree.is_group(item) {
            if self.tree.parent(item).is_none() {
                self.execute_command(
                    host,
                    playout,
                    ActionSource::KeyPress,
                    Some(item),
                    preview_active,
                );
                if !self.tree.contains(item) {
                    return true;
                }
                if matches!(playout, PlayoutType::Play | PlayoutType::PlayNow) {
                    let duration = self.tree.command(item).duration();
                    self.effects.push(Effect::DurationChanged { duration });
                    if mark_used_items {
                        self.tree.node_mut(item).used = true;
                    }
                }
            }
        } else {
            self.effects.push(Effect::Execute { item, playout });
        }
        self.log_osc_action(item, playout);
        true
    }

    /// A trigger bank's OSC control for one row that holds the bank (the
    /// handler `configureBankOscSubscriptions` makes). The caller has already
    /// called [`Rundown::bank_triggered`] on every open rundown
    /// (`TriggerBankRegistry::fireBankTriggered`), this one included. Acts on
    /// an argument above zero, with no Allow Remote Triggering needed: a row
    /// on a locked channel is skipped (checked before the preview override is
    /// cleared, as the original does), otherwise the row is shown active, the
    /// override is cleared, the row executes ([`Effect::Execute`], groups
    /// too) and the log panel gets "`<Action> (OSC)`".
    ///
    /// Returns whether the row acted.
    pub fn bank_remote_trigger(
        &mut self,
        host: &dyn Host,
        item: ItemId,
        playout: PlayoutType,
        argument: Option<i32>,
    ) -> bool {
        if !self.tree.contains(item) || argument.is_none_or(|a| a <= 0) {
            return false;
        }
        if self.item_channel_locked(host, item) {
            return false;
        }
        self.tree.node_mut(item).active = true;
        self.tree.command_mut(item).clear_channel_override();
        self.effects.push(Effect::Execute { item, playout });
        self.log_osc_action(item, playout);
        true
    }

    /// `RundownWidgetHelper::isItemChannelLocked`: the row's server and its
    /// command's channel (the preview override, when one is set).
    fn item_channel_locked(&self, host: &dyn Host, item: ItemId) -> bool {
        let row = self.tree.item(item);
        host.is_channel_locked(&row.device_name, row.command.channel())
    }

    /// `RundownWidgetHelper::logPlayoutAction`.
    fn log_osc_action(&mut self, item: ItemId, playout: PlayoutType) {
        let row = self.tree.item(item);
        let label = if row.label.is_empty() {
            row.name.clone()
        } else {
            row.label.clone()
        };
        self.effects.push(Effect::PlayoutAction {
            action: format!("{} (OSC)", action_name(playout)),
            label,
            device: row.device_name.clone(),
            channel: row.command.channel(),
            videolayer: row.command.videolayer(),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses() {
        assert_eq!(
            RundownControl::from_address("/control/up"),
            Some(RundownControl::Up)
        );
        assert_eq!(
            RundownControl::from_address("/control/clearvideolayer"),
            Some(RundownControl::Command(PlayoutType::ClearVideoLayer))
        );
        assert_eq!(
            RundownControl::from_address("/control/pause"),
            Some(RundownControl::Command(PlayoutType::PauseResume))
        );
        assert_eq!(RundownControl::from_address("/control/abc/play"), None);
        for address in RUNDOWN_CONTROL_ADDRESSES {
            assert!(RundownControl::from_address(address).is_some(), "{address}");
        }
    }
}

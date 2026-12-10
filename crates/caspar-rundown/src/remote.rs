//! Remote control of the rundown over OSC: the `/control/...` addresses
//! `RundownTreeWidget::configureOscSubscriptions` listens on while Allow
//! Remote Triggering is on.

use crate::item::RundownCommand;
use crate::playout::{ActionSource, PlayoutType};
use crate::playout_engine::Host;
use crate::rundown::Rundown;

/// One of the rundown's OSC controls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RundownControl {
    Up,
    Down,
    Top,
    Bottom,
    /// Play Now on the current row, or on the rows of the current group, that
    /// play on the channel given as the argument.
    PlayNowIfChannel,
    Command(PlayoutType),
}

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
    }
}

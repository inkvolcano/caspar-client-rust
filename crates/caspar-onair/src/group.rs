//! The part of `RundownGroupWidget` that is about playout: a group's own
//! Auto-Loop. What Play does to the items inside the group is the rundown's
//! (`caspar-rundown`, `playout_engine`).

use caspar_playout::media::Context;
use caspar_playout::{Effect, PlayoutType};

/// The fields of `GroupCommand` the widget's `executeCommand` reads.
#[derive(Debug, Clone, PartialEq)]
pub struct GroupItem {
    /// `getChannel()`.
    pub channel: i32,
    /// `getVideolayer()`.
    pub videolayer: i32,
    /// `getDuration()`.
    pub duration: i32,
    /// `getDisabled()`: a disabled group does not loop.
    pub disabled: bool,
    /// `getAutoLoop()`.
    pub auto_loop: bool,
    /// `getAutoLoopDelay()`, the wait before the group plays again.
    pub auto_loop_delay: i32,
    /// The group's label, which the countdown shows.
    pub label: String,
}

impl Default for GroupItem {
    fn default() -> Self {
        GroupItem {
            channel: 1,
            videolayer: 10,
            duration: 0,
            disabled: false,
            auto_loop: false,
            auto_loop_delay: 5,
            label: String::new(),
        }
    }
}

/// The effect a group's loop running out is passed on as: `fireGroupPlay`,
/// an `ExecuteRundownItemEvent(Play, group)`. It reuses the autoplay effect
/// slot of `caspar-playout`; the engine tells the two apart by the item.
pub(crate) const GROUP_PLAY: Effect = Effect::FireAutoPlay;

impl GroupItem {
    /// `RundownGroupWidget::executeCommand`, with its
    /// `DurationChangedEvent`s for the Duration (iNews) panel: Play starts
    /// the count when the group has a duration, its Stop resets it only
    /// then, and every clear resets it.
    pub fn execute(&mut self, action: PlayoutType, ctx: &Context) -> Vec<Effect> {
        if self.disabled {
            return Vec::new();
        }
        match action {
            PlayoutType::Play | PlayoutType::PlayNow => {
                let mut out = Vec::new();
                if self.duration > 0 {
                    out.push(Effect::DurationChanged {
                        duration: self.duration,
                    });
                }
                if ctx.mark_used_items {
                    out.push(Effect::MarkUsed);
                }
                if self.auto_loop {
                    out.push(Effect::AutoLoopRestart {
                        channel: self.channel,
                        videolayer: self.videolayer,
                        label: self.label.clone(),
                        item_type: "GROUP",
                        delay_seconds: self.auto_loop_delay,
                    });
                }
                out
            }
            PlayoutType::Stop => {
                let mut out = vec![Effect::AutoLoopStop];
                if self.duration > 0 {
                    out.push(Effect::DurationChanged { duration: 0 });
                }
                out
            }
            PlayoutType::Clear | PlayoutType::ClearVideoLayer | PlayoutType::ClearChannel => {
                // "Reset counter."
                vec![
                    Effect::AutoLoopStop,
                    Effect::DurationChanged { duration: 0 },
                ]
            }
            _ => Vec::new(),
        }
    }

    /// `autoLoopChanged`: switched on, the countdown restarts at once,
    /// whether or not the group is disabled (the `firePlay` gate then
    /// stops it, as [`auto_loop_fired`](Self::auto_loop_fired) does);
    /// switched off, it stops.
    pub fn auto_loop_changed(&mut self, auto_loop: bool) -> Vec<Effect> {
        self.auto_loop = auto_loop;
        if auto_loop {
            vec![Effect::AutoLoopRestart {
                channel: self.channel,
                videolayer: self.videolayer,
                label: self.label.clone(),
                item_type: "GROUP",
                delay_seconds: self.auto_loop_delay,
            }]
        } else {
            vec![Effect::AutoLoopStop]
        }
    }

    /// The auto-loop's `firePlay`: never again once the loop was switched
    /// off or the group disabled; otherwise the group is played as if the
    /// operator had pressed Play on it.
    pub fn auto_loop_fired(&mut self) -> Vec<Effect> {
        if self.disabled || !self.auto_loop {
            vec![Effect::AutoLoopStop]
        } else {
            vec![GROUP_PLAY]
        }
    }

    /// `clearDelayedCommands() {}`.
    pub fn clear_delayed_commands(&mut self) -> Vec<Effect> {
        Vec::new()
    }

    /// `setRundownDisabled(true)` stops the loop.
    pub fn disabled_changed(&mut self, disabled: bool) -> Vec<Effect> {
        self.disabled = disabled;
        if disabled {
            vec![Effect::AutoLoopStop]
        } else {
            Vec::new()
        }
    }
}

//! `Widgets/Utils/AutoLoopController`: the per-item Auto-Loop countdown.
//!
//! An item with Auto-Loop fires, counts down its delay in seconds, and fires
//! again, until the loop is stopped. The original ticked on a 1 Hz `QTimer`;
//! here the caller calls [`AutoLoop::tick`] once a second while
//! [`AutoLoop::is_ticking`].

/// `AutoLoopCountdownEvent`: one row of the Activity panel's LOOP display.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AutoLoopCountdown {
    /// Channel on the server.
    pub channel: i32,
    /// Video layer on the channel.
    pub videolayer: i32,
    /// Label shown in the rundown.
    pub label: String,
    /// Rundown item type name.
    pub item_type: String,
    /// Seconds until the item fires again.
    pub remaining: i32,
    /// Delay in seconds.
    pub delay_seconds: i32,
    /// False removes the row.
    pub active: bool,
}

/// What a tick asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AutoLoopTick {
    /// Show the countdown.
    Countdown(AutoLoopCountdown),
    /// The delay has run out: play the item again. The play arms the next
    /// cycle by calling [`AutoLoop::restart_countdown`].
    FirePlay,
}

/// The Auto-Loop countdowns of a rundown's items.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AutoLoop {
    delay_seconds: i32,
    remaining: i32,
    active: bool,
    ticking: bool,
    channel: i32,
    videolayer: i32,
    label: String,
    item_type: String,
}

impl Default for AutoLoop {
    fn default() -> Self {
        AutoLoop {
            delay_seconds: 5,
            remaining: 0,
            active: false,
            ticking: false,
            channel: 1,
            videolayer: 10,
            label: String::new(),
            item_type: String::new(),
        }
    }
}

impl AutoLoop {
    /// Creates an `AutoLoop` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// `setContext`: what the Activity panel row says.
    pub fn set_context(&mut self, channel: i32, videolayer: i32, label: &str, item_type: &str) {
        self.channel = channel;
        self.videolayer = videolayer;
        self.label = label.to_string();
        self.item_type = item_type.to_string();
    }

    /// `setDelaySeconds`: at least one second.
    pub fn set_delay_seconds(&mut self, delay_seconds: i32) {
        self.delay_seconds = delay_seconds.max(1);
    }

    /// The delay in seconds.
    pub fn delay_seconds(&self) -> i32 {
        self.delay_seconds
    }

    /// Whether it is active.
    pub fn is_active(&self) -> bool {
        self.active
    }

    /// Whether the 1 Hz tick is running.
    pub fn is_ticking(&self) -> bool {
        self.ticking
    }

    /// The seconds left.
    pub fn remaining_seconds(&self) -> i32 {
        self.remaining
    }

    fn countdown(&self, remaining: i32, active: bool) -> AutoLoopCountdown {
        AutoLoopCountdown {
            channel: self.channel,
            videolayer: self.videolayer,
            label: self.label.clone(),
            item_type: self.item_type.clone(),
            remaining,
            delay_seconds: self.delay_seconds,
            active,
        }
    }

    /// `restartCountdown`: arms a full delay and starts ticking. Does not
    /// fire: the caller has just played the item.
    pub fn restart_countdown(&mut self) -> AutoLoopCountdown {
        self.active = true;
        self.remaining = self.delay_seconds;
        self.ticking = true;
        self.countdown(self.remaining, true)
    }

    /// `stop`: ends the loop. Returns the event that removes the Activity
    /// panel row, or `None` when the loop was not running.
    pub fn stop(&mut self) -> Option<AutoLoopCountdown> {
        if !self.active && !self.ticking {
            return None;
        }
        self.active = false;
        self.ticking = false;
        Some(self.countdown(0, false))
    }

    /// `onTick`: one second has passed.
    pub fn tick(&mut self) -> Option<AutoLoopTick> {
        if !self.active || !self.ticking {
            return None;
        }
        self.remaining -= 1;
        if self.remaining > 0 {
            Some(AutoLoopTick::Countdown(
                self.countdown(self.remaining, true),
            ))
        } else {
            self.ticking = false;
            Some(AutoLoopTick::FirePlay)
        }
    }

    /// The final gate when the delay runs out: never fire again if the loop
    /// was switched off or the item disabled in the meantime. Returns whether
    /// to play; when not, the loop is stopped and the event to send is given.
    pub fn gate_fire(
        &mut self,
        disabled: bool,
        auto_loop: bool,
    ) -> (bool, Option<AutoLoopCountdown>) {
        if disabled || !auto_loop {
            (false, self.stop())
        } else {
            (true, None)
        }
    }

    /// A Clear Output is a panic action: it stops an item's loop when it
    /// wiped the item's channel on its device, or its exact layer
    /// (`videolayer` -1 is the whole channel).
    pub fn item_cleared(
        item_device: &str,
        item_channel: i32,
        item_videolayer: i32,
        device: &str,
        channel: i32,
        videolayer: i32,
    ) -> bool {
        device == item_device
            && channel == item_channel
            && (videolayer == -1 || videolayer == item_videolayer)
    }

    /// The same for a group, which spans devices through what is in it: it is
    /// matched on channel and layer only.
    pub fn group_cleared(
        group_channel: i32,
        group_videolayer: i32,
        channel: i32,
        videolayer: i32,
    ) -> bool {
        channel == group_channel && (videolayer == -1 || videolayer == group_videolayer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn armed(delay: i32) -> AutoLoop {
        let mut lp = AutoLoop::new();
        lp.set_context(2, 20, "Sting", "MOVIE");
        lp.set_delay_seconds(delay);
        lp.restart_countdown();
        lp
    }

    #[test]
    fn the_delay_is_at_least_a_second() {
        let mut lp = AutoLoop::new();
        assert_eq!(lp.delay_seconds(), 5);
        lp.set_delay_seconds(0);
        assert_eq!(lp.delay_seconds(), 1);
        lp.set_delay_seconds(-4);
        assert_eq!(lp.delay_seconds(), 1);
    }

    #[test]
    fn arming_shows_the_full_delay_and_does_not_fire() {
        let mut lp = AutoLoop::new();
        lp.set_context(2, 20, "Sting", "MOVIE");
        lp.set_delay_seconds(3);
        let event = lp.restart_countdown();
        assert_eq!(
            event,
            AutoLoopCountdown {
                channel: 2,
                videolayer: 20,
                label: "Sting".into(),
                item_type: "MOVIE".into(),
                remaining: 3,
                delay_seconds: 3,
                active: true
            }
        );
        assert!(lp.is_active() && lp.is_ticking());
    }

    #[test]
    fn it_counts_down_and_fires_at_zero() {
        let mut lp = armed(3);
        assert!(matches!(lp.tick(), Some(AutoLoopTick::Countdown(e)) if e.remaining == 2));
        assert!(matches!(lp.tick(), Some(AutoLoopTick::Countdown(e)) if e.remaining == 1));
        assert_eq!(lp.tick(), Some(AutoLoopTick::FirePlay));
        // The tick stops until the play arms the next cycle.
        assert!(!lp.is_ticking());
        assert!(lp.is_active());
        assert_eq!(lp.tick(), None);
        lp.restart_countdown();
        assert_eq!(lp.remaining_seconds(), 3);
    }

    #[test]
    fn stop_removes_the_row_once() {
        let mut lp = armed(5);
        let event = lp.stop().expect("the loop was running");
        assert!(!event.active);
        assert_eq!(event.remaining, 0);
        assert_eq!(event.delay_seconds, 5);
        assert_eq!(lp.stop(), None);
        assert_eq!(lp.tick(), None);
    }

    #[test]
    fn a_loop_that_never_ran_has_nothing_to_stop() {
        assert_eq!(AutoLoop::new().stop(), None);
    }

    #[test]
    fn the_gate_refuses_a_disabled_item_or_a_loop_switched_off() {
        let mut lp = armed(1);
        assert_eq!(lp.tick(), Some(AutoLoopTick::FirePlay));
        let (play, event) = lp.gate_fire(true, true);
        assert!(!play);
        assert!(event.is_some_and(|e| !e.active));
        assert!(!lp.is_active());

        let mut lp = armed(1);
        lp.tick();
        assert!(!lp.gate_fire(false, false).0);

        let mut lp = armed(1);
        lp.tick();
        assert_eq!(lp.gate_fire(false, true), (true, None));
    }

    #[test]
    fn a_clear_stops_an_item_on_its_channel_or_its_layer() {
        assert!(AutoLoop::item_cleared("srv", 1, 10, "srv", 1, -1));
        assert!(AutoLoop::item_cleared("srv", 1, 10, "srv", 1, 10));
        assert!(!AutoLoop::item_cleared("srv", 1, 10, "srv", 1, 20));
        assert!(!AutoLoop::item_cleared("srv", 1, 10, "srv", 2, -1));
        assert!(!AutoLoop::item_cleared("srv", 1, 10, "other", 1, -1));
    }

    #[test]
    fn a_group_is_matched_without_the_device() {
        assert!(AutoLoop::group_cleared(1, 10, 1, -1));
        assert!(AutoLoop::group_cleared(1, 10, 1, 10));
        assert!(!AutoLoop::group_cleared(1, 10, 1, 11));
        assert!(!AutoLoop::group_cleared(1, 10, 2, -1));
    }
}

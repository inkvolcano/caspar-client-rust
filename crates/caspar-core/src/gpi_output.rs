//! What a GPI Output rundown item does when the rundown runs it:
//! `RundownGpiOutputWidget::executeCommand`, `executePlay`, `executeStop` and
//! its `ItemScheduler`, without the widget.
//!
//! The item pulses one GPO port. Play (unless the item waits for Next) and
//! Update pulse after the item's Delay, and only while the box is connected;
//! Play Now pulses at once, connected or not; Next pulses at once when the
//! item has "Trigger on Next"; Stop and the three Clears cancel a pulse that
//! is still waiting. The pulse itself is
//! `GpiManager::getInstance().getGpiDevice()->trigger(gpoPort)`, which the
//! caller sends with [`crate::gpi_runtime::GpiHandle::trigger`].

use std::collections::BTreeMap;

use crate::gpi_runtime::GpiHandle;
use crate::interfaces::PlayoutType;

/// The command fields the item reads (`GpiOutputCommand` and
/// `AbstractCommand`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpiOutputFields {
    /// `getGpoPort()`, counting from 0.
    pub gpo_port: i32,
    /// `getTriggerOnNext()`.
    pub trigger_on_next: bool,
    /// `getDelay()`.
    pub delay: i32,
    /// `getDisabled()`.
    pub disabled: bool,
}

/// `GpiOutput::DEFAULT_PORT` and `DEFAULT_TRIGGER_ON_NEXT`.
pub const DEFAULT_PORT: i32 = 0;
/// Default trigger on next.
pub const DEFAULT_TRIGGER_ON_NEXT: bool = false;

/// The item's single pending pulse. `schedulePlayAndStop(delay, 0, ...)`
/// never starts the stop timer (the duration is 0) and the item never asks
/// for an update, so only the play timer is left.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GpiOutputItem {
    play_at: Option<u64>,
}

/// What [`GpiOutputItem::execute`] asks of the caller right away.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GpiOutputAction {
    /// Nothing now (a pulse may have been scheduled).
    None,
    /// `executePlay`: pulse this port now, then mark the item used if
    /// "Mark used items" is on.
    Pulse {
        /// GPO port.
        gpo: i32,
    },
}

/// `ItemScheduler::schedulePlayAndStop` as the item calls it: no frame rate
/// is passed, so a Delay in frames is 0 ms (the original logs "When delay
/// type is frames, fps must be specified").
pub fn delay_milliseconds(delay: i32, delay_type_setting: &str) -> i32 {
    if delay_type_setting == "Frames" {
        tracing::error!("When delay type is frames, fps must be specified");
        0
    } else {
        delay
    }
}

impl GpiOutputItem {
    /// Creates a `GpiOutputItem` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// `executeCommand(type)`. `connected` is `isConnected()` of the box,
    /// `delay_type_setting` the `DelayType` setting and `now_ms` the caller's
    /// monotonic clock. The original always returns true; so does every
    /// branch here, so nothing is returned for it.
    pub fn execute(
        &mut self,
        fields: &GpiOutputFields,
        playout: PlayoutType,
        connected: bool,
        delay_type_setting: &str,
        now_ms: u64,
    ) -> GpiOutputAction {
        if fields.disabled {
            return GpiOutputAction::None;
        }

        match playout {
            PlayoutType::Stop => self.cancel(),
            PlayoutType::Play | PlayoutType::Update
                if playout == PlayoutType::Update || !fields.trigger_on_next =>
            {
                if fields.delay < 0 {
                    return GpiOutputAction::None;
                }
                if connected {
                    let delay = delay_milliseconds(fields.delay, delay_type_setting);
                    self.play_at = Some(now_ms + delay.max(0) as u64);
                }
            }
            PlayoutType::PlayNow => return self.pulse(fields),
            PlayoutType::Next if fields.trigger_on_next => return self.pulse(fields),
            PlayoutType::Clear | PlayoutType::ClearVideoLayer | PlayoutType::ClearChannel => {
                self.cancel()
            }
            _ => {}
        }
        GpiOutputAction::None
    }

    fn pulse(&self, fields: &GpiOutputFields) -> GpiOutputAction {
        GpiOutputAction::Pulse {
            gpo: fields.gpo_port,
        }
    }

    /// `executeStop`: `itemScheduler.cancel()`.
    pub fn cancel(&mut self) {
        self.play_at = None;
    }

    /// When the waiting pulse is due, for the caller to sleep until.
    pub fn next_deadline(&self) -> Option<u64> {
        self.play_at
    }

    /// The play timer: `Pulse` once, when the delay has passed. The port is
    /// read now, as `executePlay` reads `getGpoPort()` when the timer fires.
    pub fn poll(&mut self, fields: &GpiOutputFields, now_ms: u64) -> GpiOutputAction {
        match self.play_at {
            Some(at) if at <= now_ms => {
                self.play_at = None;
                self.pulse(fields)
            }
            _ => GpiOutputAction::None,
        }
    }
}

/// Every GPI Output item's pending pulse, keyed by whatever names an item in
/// the caller (a rundown and a row), and wired to the box.
#[derive(Debug, Clone)]
pub struct GpiOutputs<K> {
    items: BTreeMap<K, GpiOutputItem>,
}

impl<K> Default for GpiOutputs<K> {
    fn default() -> Self {
        Self {
            items: BTreeMap::new(),
        }
    }
}

impl<K: Ord + Copy> GpiOutputs<K> {
    /// Creates a `GpiOutputs` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// `executeCommand(type)` on item `key`. Returns true when the item
    /// pulsed now (`executePlay`), for the caller to mark it used when "Mark
    /// used items" is on.
    pub fn execute(
        &mut self,
        key: K,
        fields: &GpiOutputFields,
        playout: PlayoutType,
        gpi: &GpiHandle,
        delay_type_setting: &str,
        now_ms: u64,
    ) -> bool {
        let item = self.items.entry(key).or_default();
        let action = item.execute(
            fields,
            playout,
            gpi.is_connected(),
            delay_type_setting,
            now_ms,
        );
        if item.next_deadline().is_none() {
            self.items.remove(&key);
        }
        Self::fire(action, gpi)
    }

    /// Fire the pulses whose delay has passed. `fields_of` gives an item's
    /// fields as they are now, or `None` when the item is gone (its widget,
    /// and with it the timer, would have been deleted). Returns the items
    /// that pulsed.
    pub fn poll(
        &mut self,
        now_ms: u64,
        gpi: &GpiHandle,
        mut fields_of: impl FnMut(K) -> Option<GpiOutputFields>,
    ) -> Vec<K> {
        let mut pulsed = Vec::new();
        self.items.retain(|&key, item| {
            let Some(fields) = fields_of(key) else {
                return false;
            };
            if Self::fire(item.poll(&fields, now_ms), gpi) {
                pulsed.push(key);
            }
            item.next_deadline().is_some()
        });
        pulsed
    }

    /// The earliest pending pulse, for the caller to wake up for.
    pub fn next_deadline(&self) -> Option<u64> {
        self.items
            .values()
            .filter_map(GpiOutputItem::next_deadline)
            .min()
    }

    /// The item was deleted or its rundown closed.
    pub fn remove(&mut self, key: K) {
        self.items.remove(&key);
    }

    fn fire(action: GpiOutputAction, gpi: &GpiHandle) -> bool {
        match action {
            GpiOutputAction::Pulse { gpo } => {
                gpi.trigger(gpo);
                true
            }
            GpiOutputAction::None => false,
        }
    }
}

/// `gpiOutputPortChanged`: the item's port label, "🔌 1" for port 0.
pub fn port_label(gpo_port: i32) -> String {
    format!("\u{1f50c} {}", gpo_port + 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use PlayoutType::*;

    fn fields() -> GpiOutputFields {
        GpiOutputFields {
            gpo_port: 3,
            trigger_on_next: false,
            delay: 200,
            disabled: false,
        }
    }

    const MS: &str = "Milliseconds";

    #[test]
    fn play_pulses_after_the_delay_when_connected() {
        let mut item = GpiOutputItem::new();
        assert_eq!(
            item.execute(&fields(), Play, true, MS, 1000),
            GpiOutputAction::None
        );
        assert_eq!(item.next_deadline(), Some(1200));
        assert_eq!(item.poll(&fields(), 1199), GpiOutputAction::None);
        assert_eq!(
            item.poll(&fields(), 1200),
            GpiOutputAction::Pulse { gpo: 3 }
        );
        assert_eq!(item.poll(&fields(), 5000), GpiOutputAction::None);
    }

    #[test]
    fn play_does_nothing_when_disconnected_or_with_a_negative_delay() {
        let mut item = GpiOutputItem::new();
        item.execute(&fields(), Play, false, MS, 0);
        assert_eq!(item.next_deadline(), None);
        let negative = GpiOutputFields {
            delay: -1,
            ..fields()
        };
        item.execute(&negative, Play, true, MS, 0);
        assert_eq!(item.next_deadline(), None);
    }

    #[test]
    fn play_now_pulses_at_once_even_when_disconnected() {
        let mut item = GpiOutputItem::new();
        assert_eq!(
            item.execute(&fields(), PlayNow, false, MS, 0),
            GpiOutputAction::Pulse { gpo: 3 }
        );
    }

    #[test]
    fn trigger_on_next_waits_for_next_but_update_still_schedules() {
        let on_next = GpiOutputFields {
            trigger_on_next: true,
            ..fields()
        };
        let mut item = GpiOutputItem::new();
        assert_eq!(
            item.execute(&on_next, Play, true, MS, 0),
            GpiOutputAction::None
        );
        assert_eq!(item.next_deadline(), None);
        assert_eq!(
            item.execute(&on_next, Next, true, MS, 0),
            GpiOutputAction::Pulse { gpo: 3 }
        );
        item.execute(&on_next, Update, true, MS, 0);
        assert_eq!(item.next_deadline(), Some(200));
        // Next without "Trigger on Next" does nothing.
        let mut plain = GpiOutputItem::new();
        assert_eq!(
            plain.execute(&fields(), Next, true, MS, 0),
            GpiOutputAction::None
        );
    }

    #[test]
    fn stop_and_clears_cancel_a_waiting_pulse() {
        for playout in [Stop, Clear, ClearVideoLayer, ClearChannel] {
            let mut item = GpiOutputItem::new();
            item.execute(&fields(), Play, true, MS, 0);
            item.execute(&fields(), playout, true, MS, 0);
            assert_eq!(item.next_deadline(), None, "{playout:?}");
        }
    }

    #[test]
    fn a_disabled_item_does_nothing() {
        let disabled = GpiOutputFields {
            disabled: true,
            ..fields()
        };
        let mut item = GpiOutputItem::new();
        item.execute(&fields(), Play, true, MS, 0);
        assert_eq!(
            item.execute(&disabled, PlayNow, true, MS, 0),
            GpiOutputAction::None
        );
        // Stop is ignored too: the pulse that was waiting still fires.
        item.execute(&disabled, Stop, true, MS, 0);
        assert_eq!(item.next_deadline(), Some(200));
    }

    // difference: core/gpi-output-item-s-delay-goes
    #[test]
    fn a_delay_in_frames_has_no_frame_rate_and_is_immediate() {
        let mut item = GpiOutputItem::new();
        item.execute(&fields(), Play, true, "Frames", 50);
        assert_eq!(item.next_deadline(), Some(50));
    }

    #[test]
    fn other_actions_are_ignored() {
        for playout in [Load, PauseResume, Invoke, Preview] {
            let mut item = GpiOutputItem::new();
            assert_eq!(
                item.execute(&fields(), playout, true, MS, 0),
                GpiOutputAction::None
            );
            assert_eq!(item.next_deadline(), None);
        }
    }

    #[test]
    fn the_port_label_counts_from_one() {
        assert_eq!(port_label(0), "\u{1f50c} 1");
    }
}

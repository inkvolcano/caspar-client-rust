//! `src/Widgets/TimeTriggers`: rundown items that fire at a time of day
//! (build 303, rules in `TimeTriggerRules`).
//!
//! Once a second every open rundown is walked: an item with a "Fire at" time
//! gets a badge with the time and how long is left, and - only while Rundown >
//! Arm Time Triggers is on - fires as if Play were pressed on it when its
//! second comes. Armed is never saved: every start begins disarmed. Disabled
//! items show their time but never fire.
//!
//! The shell drives it: [`TimeTriggers::first_delay`] after start, then
//! [`TimeTriggers::tick`] every second on a precise timer.

use std::collections::HashMap;

use chrono::{DateTime, Local, TimeZone, Timelike};

use crate::host::{status, ItemId, OpsEvent, PlayoutType, Rundown};
use caspar_common::time_trigger_rules as rules;

/// The badge on a row with a "Fire at" time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Badge {
    /// The text.
    pub text: String,
    /// The tooltip.
    pub tooltip: String,
    /// Armed and not disabled: drawn in the warm colour, otherwise grey.
    pub lit: bool,
}

impl Badge {
    /// The original's style sheets, for a view that wants them.
    pub fn style_sheet(&self) -> &'static str {
        if self.lit {
            "background-color: rgba(200, 140, 30, 220); color: white; font-size: 9px; font-weight: bold; border-radius: 3px; padding: 0px 4px;"
        } else {
            "background-color: rgba(60, 60, 60, 200); color: rgb(190, 190, 190); font-size: 9px; border-radius: 3px; padding: 0px 4px;"
        }
    }
}

/// Fires items at their "Fire at" time once armed.
///
/// The clock is the zone's (`Local` in the client): looks are compared as
/// real instants, so a daylight-saving change is one second like any other.
#[derive(Debug)]
pub struct TimeTriggers<Tz: TimeZone = Local> {
    armed: bool,
    last_look: Option<DateTime<Tz>>,
    /// By rundown (its index in the list the shell passes) and row.
    badges: HashMap<(usize, ItemId), Badge>,
}

impl<Tz: TimeZone> Default for TimeTriggers<Tz> {
    fn default() -> Self {
        Self {
            armed: false,
            last_look: None,
            badges: HashMap::new(),
        }
    }
}

impl<Tz: TimeZone> TimeTriggers<Tz> {
    /// Disarmed, with no badges.
    pub fn new() -> Self {
        Self::default()
    }

    /// How long to wait before the first tick, so ticks land on the second.
    pub fn first_delay(now: impl Timelike) -> std::time::Duration {
        let ms = now.nanosecond() / 1_000_000;
        std::time::Duration::from_millis(1000 - ms.min(999) as u64)
    }

    /// The first tick: from here on the clock is looked at every second.
    pub fn start(
        &mut self,
        now: DateTime<Tz>,
        rundowns: &mut [&mut dyn Rundown],
        events: &mut Vec<OpsEvent>,
    ) {
        self.last_look = Some(now.clone());
        self.tick(now, rundowns, events);
    }

    /// Whether triggers are armed.
    pub fn is_armed(&self) -> bool {
        self.armed
    }

    /// Arms or disarms the triggers.
    pub fn set_armed(
        &mut self,
        on: bool,
        now: DateTime<Tz>,
        rundowns: &mut [&mut dyn Rundown],
        events: &mut Vec<OpsEvent>,
    ) {
        if self.armed == on {
            return;
        }
        self.armed = on;
        self.last_look = Some(now.clone());
        events.push(OpsEvent::Status {
            text: if on {
                "Time triggers ARMED: items with a Fire at time play when it comes".into()
            } else {
                "Time triggers disarmed: nothing fires by the clock".into()
            },
            timeout_ms: 6000,
            highlight: on,
        });
        self.tick(now, rundowns, events);
    }

    /// The badge on a row, if it has a time.
    pub fn badge(&self, rundown: usize, item: ItemId) -> Option<&Badge> {
        self.badges.get(&(rundown, item))
    }

    /// Every badge of one rundown (its index in the list the shell passes),
    /// by row.
    pub fn badges_of(&self, rundown: usize) -> impl Iterator<Item = (ItemId, &Badge)> + '_ {
        self.badges
            .iter()
            .filter(move |((r, _), _)| *r == rundown)
            .map(|((_, item), badge)| (*item, badge))
    }

    /// Looks at the clock and fires every item whose time has passed since the last look.
    pub fn tick(
        &mut self,
        now: DateTime<Tz>,
        rundowns: &mut [&mut dyn Rundown],
        events: &mut Vec<OpsEvent>,
    ) {
        let previous = self.last_look.replace(now.clone());

        for (index, rundown) in rundowns.iter_mut().enumerate() {
            if !rundown.may_fire_at_a_time() {
                self.badges.retain(|(r, _), _| *r != index);
                continue;
            }
            for item in rundown.breadth_first() {
                let Some(data) = rundown.item(item) else {
                    continue;
                };
                let Some(at) = rules::parse(&data.fire_at) else {
                    // A row that once had a badge puts it away.
                    self.badges.remove(&(index, item));
                    continue;
                };
                let disabled = data.disabled;
                let time = at.format("%H:%M:%S").to_string();
                let mut text = format!("\u{23f0} {time}  {}", rules::countdown(Some(at), &now));
                if disabled {
                    text += "  (disabled)";
                } else if !self.armed {
                    text += "  (not armed)";
                }
                let tooltip = if self.armed {
                    format!("Fires at {time} every day while time triggers are armed (Rundown > Arm Time Triggers).")
                } else {
                    format!(
                        "Fires at {time} every day once time triggers are armed (Rundown > Arm Time Triggers). They are off now."
                    )
                };
                let label = data.label_or_name().to_string();
                self.badges.insert(
                    (index, item),
                    Badge {
                        text,
                        tooltip,
                        lit: self.armed && !disabled,
                    },
                );

                if self.armed && !disabled && rules::due(Some(at), previous.as_ref(), &now) {
                    log::info!("Time trigger: {label} at {time}");
                    // As if Play were pressed - never redirected to preview by a
                    // key that happens to be held at that moment.
                    rundown.execute(item, PlayoutType::Play, false);
                    events.push(status(
                        format!("Time trigger: '{label}' fired at {time}"),
                        6000,
                    ));
                }
            }
            // Rows that are gone take their badges with them.
            let present: std::collections::HashSet<ItemId> =
                rundown.depth_first().into_iter().collect();
            self.badges
                .retain(|(r, i), _| *r != index || present.contains(i));
        }
        let count = rundowns.len();
        self.badges.retain(|(r, _), _| *r < count);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::ItemData;
    use crate::mock::MockRundown;
    use chrono::{NaiveDate, Utc};

    fn at(h: u32, m: u32, s: u32) -> DateTime<Utc> {
        Utc.from_utc_datetime(
            &NaiveDate::from_ymd_opt(2026, 12, 10)
                .unwrap()
                .and_hms_opt(h, m, s)
                .unwrap(),
        )
    }

    fn rundown() -> (MockRundown, ItemId, ItemId) {
        let mut r = MockRundown::new("/shows/a.xml");
        let a = r.add(
            None,
            ItemData {
                label: "Opener".into(),
                fire_at: "19:00:00".into(),
                ..Default::default()
            },
        );
        let b = r.add(
            None,
            ItemData {
                name: "BUMPER".into(),
                fire_at: "19:00".into(),
                disabled: true,
                ..Default::default()
            },
        );
        r.add(
            None,
            ItemData {
                label: "No time".into(),
                ..Default::default()
            },
        );
        (r, a, b)
    }

    // difference: ops/time-trigger-badges-watch-folder-gone
    #[test]
    fn badges_show_time_and_countdown_and_why_not() {
        let (mut r, a, b) = rundown();
        let mut t = TimeTriggers::new();
        let mut ev = Vec::new();
        t.start(at(18, 56, 48), &mut [&mut r], &mut ev);
        assert_eq!(
            t.badge(0, a).unwrap().text,
            "\u{23f0} 19:00:00  in 3:12  (not armed)"
        );
        assert_eq!(
            t.badge(0, b).unwrap().text,
            "\u{23f0} 19:00:00  in 3:12  (disabled)"
        );
        assert!(!t.badge(0, a).unwrap().lit);
        assert_eq!(t.badges.len(), 2);
        assert!(ev.is_empty());
        assert!(r.executed.is_empty());
    }

    #[test]
    fn fires_once_when_armed_and_never_when_disabled() {
        let (mut r, a, _) = rundown();
        let mut t = TimeTriggers::new();
        let mut ev = Vec::new();
        t.start(at(18, 59, 58), &mut [&mut r], &mut ev);
        t.set_armed(true, at(18, 59, 58), &mut [&mut r], &mut ev);
        assert_eq!(
            ev[0],
            OpsEvent::Status {
                text: "Time triggers ARMED: items with a Fire at time play when it comes".into(),
                timeout_ms: 6000,
                highlight: true
            }
        );
        assert!(t.badge(0, a).unwrap().lit);
        assert_eq!(t.badge(0, a).unwrap().text, "\u{23f0} 19:00:00  in 0:02");
        t.tick(at(18, 59, 59), &mut [&mut r], &mut ev);
        assert!(r.executed.is_empty());
        // A late timer: the second it missed still fires, once.
        t.tick(at(19, 0, 1), &mut [&mut r], &mut ev);
        assert_eq!(r.executed, vec![(a, PlayoutType::Play, false)]);
        assert_eq!(
            ev.last().unwrap(),
            &status("Time trigger: 'Opener' fired at 19:00:00", 6000)
        );
        t.tick(at(19, 0, 2), &mut [&mut r], &mut ev);
        assert_eq!(r.executed.len(), 1);
    }

    #[test]
    fn a_removed_time_takes_its_badge_away() {
        let (mut r, a, _) = rundown();
        let mut t = TimeTriggers::new();
        let mut ev = Vec::new();
        t.start(at(12, 0, 0), &mut [&mut r], &mut ev);
        r.item_mut(a).unwrap().fire_at.clear();
        t.tick(at(12, 0, 1), &mut [&mut r], &mut ev);
        assert!(t.badge(0, a).is_none());
    }

    #[test]
    fn first_tick_lands_on_the_second() {
        let now = at(1, 2, 3) + chrono::Duration::milliseconds(250);
        assert_eq!(TimeTriggers::<Utc>::first_delay(now).as_millis(), 750);
    }
}

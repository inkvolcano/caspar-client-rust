//! Every single-shot timer of every item, as one queue of deadlines.
//!
//! The original gives each item widget an `ItemScheduler` (three `QTimer`s)
//! and an `AutoLoopController` (one). What matters on air is the order they
//! fire in, and that is Qt's: by due time, and among timers due at the same
//! moment, in the order they were started. A timer started with an interval
//! of 0 does not fire inside the call that started it, but on the next pass
//! of the event loop - so when a group plays five items with no delay, all
//! five are scheduled first and then play in rundown order. And a pass of
//! the event loop serves the timers that had expired when it began: one
//! started by a slot during the pass waits for the next pass.
//!
//! The queue here keeps exactly that order against a clock the caller
//! supplies (milliseconds, any origin), so it runs the same under a test as
//! under tokio. `oracle/caspar-onair` records the order from real `QTimer`s
//! and `tests/timer_order.rs` compares.

use std::collections::BTreeMap;

use caspar_playout::Scheduler;

/// Which timer of an item.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TimerKind {
    /// `ItemScheduler::playTimer`.
    Play(SchedulerId),
    /// `ItemScheduler::stopTimer`.
    Stop(SchedulerId),
    /// `ItemScheduler::updateTimer`.
    Update(SchedulerId),
    /// The 1 Hz timer of `AutoLoopController`.
    AutoLoopTick,
    /// `RundownMovieWidget::frozenTimer`: look whether the clip froze.
    FrozenCheck,
}

/// [`caspar_playout::Scheduler`] as a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SchedulerId {
    /// The item's own timers.
    Main,
    /// The template's preview-channel timers.
    Preview,
    /// The Clear Output item's clear-channel timer.
    ClearChannel,
    /// The Clear Output item's clear-videolayer timer.
    ClearVideolayer,
}

impl From<Scheduler> for SchedulerId {
    fn from(scheduler: Scheduler) -> Self {
        match scheduler {
            Scheduler::Main => SchedulerId::Main,
            Scheduler::Preview => SchedulerId::Preview,
            Scheduler::ClearChannel => SchedulerId::ClearChannel,
            Scheduler::ClearVideolayer => SchedulerId::ClearVideolayer,
        }
    }
}

/// A timer that has come due.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fired<K> {
    /// The item the timer belongs to.
    pub item: K,
    /// Which of the item's timers it is.
    pub kind: TimerKind,
    /// When it was due, which for a repeating timer is what the next round
    /// is counted from.
    pub due_ms: u64,
}

/// Every running timer of every item, the `QTimer`s of the item widgets,
/// in the order they come due. Time is the caller's count of milliseconds.
#[derive(Clone, Debug)]
pub struct TimerQueue<K> {
    /// Ordered by due time, then by the order the timers were started.
    queue: BTreeMap<(u64, u64), (K, TimerKind)>,
    next_sequence: u64,
}

impl<K> Default for TimerQueue<K> {
    fn default() -> Self {
        TimerQueue {
            queue: BTreeMap::new(),
            next_sequence: 0,
        }
    }
}

impl<K: Copy + PartialEq> TimerQueue<K> {
    /// A queue with no timers.
    pub fn new() -> Self {
        Self::default()
    }

    /// `QTimer::start`: due `after_ms` from `now_ms`. A timer already running
    /// is restarted, and takes its place behind the others due at the same
    /// moment. A negative interval counts as 0.
    pub fn start(&mut self, item: K, kind: TimerKind, now_ms: u64, after_ms: i64) {
        self.start_at(item, kind, now_ms.saturating_add(after_ms.max(0) as u64));
    }

    /// The same with the due time given, for the next round of a repeating
    /// timer.
    pub fn start_at(&mut self, item: K, kind: TimerKind, due_ms: u64) {
        self.stop(item, kind);
        self.queue
            .insert((due_ms, self.next_sequence), (item, kind));
        self.next_sequence += 1;
    }

    /// `QTimer::stop`.
    pub fn stop(&mut self, item: K, kind: TimerKind) {
        self.queue.retain(|_, entry| *entry != (item, kind));
    }

    /// Every timer of an item, when the item is gone.
    pub fn stop_all(&mut self, item: K) {
        self.queue.retain(|_, entry| entry.0 != item);
    }

    /// `QTimer::isActive`.
    pub fn is_running(&self, item: K, kind: TimerKind) -> bool {
        self.queue.values().any(|entry| *entry == (item, kind))
    }

    /// Whether no timer runs at all.
    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }

    /// When the next timer is due, for the caller to sleep until.
    pub fn next_deadline(&self) -> Option<u64> {
        self.queue.keys().next().map(|&(due, _)| due)
    }

    /// A mark for [`TimerQueue::take_due`]: every timer started from now on
    /// is "after" it.
    pub fn pass(&self) -> Pass {
        Pass(self.next_sequence)
    }

    /// The next timer due by `now_ms` that was already running when `pass`
    /// was taken, removed from the queue.
    ///
    /// Qt decides at the start of a pass of the event loop which timers
    /// have expired and serves only those: a timer that a slot starts
    /// during the pass, even with an interval of 0, is served in the next
    /// pass. So is one that a slot restarts.
    pub fn take_due(&mut self, now_ms: u64, pass: Pass) -> Option<Fired<K>> {
        let key = self
            .queue
            .keys()
            .take_while(|&&(due, _)| due <= now_ms)
            .find(|&&(_, sequence)| sequence < pass.0)
            .copied()?;
        let (item, kind) = self.queue.remove(&key)?;
        Some(Fired {
            item,
            kind,
            due_ms: key.0,
        })
    }
}

/// See [`TimerQueue::pass`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pass(u64);

#[cfg(test)]
mod tests {
    use super::*;

    const PLAY: TimerKind = TimerKind::Play(SchedulerId::Main);
    const STOP: TimerKind = TimerKind::Stop(SchedulerId::Main);

    fn drain(queue: &mut TimerQueue<u8>, now: u64) -> Vec<(u8, TimerKind)> {
        let mut out = Vec::new();
        let pass = queue.pass();
        while let Some(fired) = queue.take_due(now, pass) {
            out.push((fired.item, fired.kind));
        }
        out
    }

    // difference: onair/timers-due-same-moment-fire-order
    #[test]
    fn timers_due_together_fire_in_the_order_they_were_started() {
        let mut queue = TimerQueue::new();
        queue.start(3, PLAY, 100, 0);
        queue.start(1, PLAY, 100, 0);
        queue.start(2, PLAY, 100, 0);
        assert_eq!(drain(&mut queue, 100), [(3, PLAY), (1, PLAY), (2, PLAY)]);
    }

    #[test]
    fn an_earlier_deadline_goes_first_whenever_it_was_started() {
        let mut queue = TimerQueue::new();
        queue.start(1, PLAY, 0, 500);
        queue.start(2, PLAY, 0, 200);
        assert_eq!(queue.next_deadline(), Some(200));
        assert_eq!(drain(&mut queue, 199), []);
        assert_eq!(drain(&mut queue, 1000), [(2, PLAY), (1, PLAY)]);
        assert!(queue.is_empty());
    }

    // difference: onair/timers-due-same-moment-fire-order
    #[test]
    fn restarting_moves_a_timer_behind_its_equals() {
        let mut queue = TimerQueue::new();
        queue.start(1, PLAY, 0, 100);
        queue.start(2, PLAY, 0, 100);
        queue.start(1, PLAY, 0, 100);
        assert_eq!(drain(&mut queue, 100), [(2, PLAY), (1, PLAY)]);
    }

    #[test]
    fn stop_takes_one_timer_and_stop_all_takes_the_item() {
        let mut queue = TimerQueue::new();
        queue.start(1, PLAY, 0, 100);
        queue.start(1, STOP, 0, 300);
        queue.start(2, PLAY, 0, 100);
        queue.stop(1, PLAY);
        assert!(!queue.is_running(1, PLAY));
        assert!(queue.is_running(1, STOP));
        queue.stop_all(1);
        assert_eq!(drain(&mut queue, 1000), [(2, PLAY)]);
    }

    #[test]
    fn a_negative_interval_is_zero() {
        let mut queue = TimerQueue::new();
        queue.start(1, PLAY, 50, -20);
        assert_eq!(queue.next_deadline(), Some(50));
    }

    // difference: onair/timer-started-another-timer-s-slot
    #[test]
    fn a_timer_started_during_a_pass_waits_for_the_next() {
        let mut queue = TimerQueue::new();
        queue.start(1, PLAY, 0, 0);
        let pass = queue.pass();
        let fired = queue.take_due(0, pass).unwrap();
        assert_eq!((fired.item, fired.due_ms), (1, 0));
        // The slot of 1 starts 2, and starts itself again, with no delay.
        queue.start(2, PLAY, 0, 0);
        queue.start(1, PLAY, 0, 0);
        assert_eq!(queue.take_due(0, pass), None);
        assert_eq!(queue.next_deadline(), Some(0));
        assert_eq!(drain(&mut queue, 0), [(2, PLAY), (1, PLAY)]);
    }
}

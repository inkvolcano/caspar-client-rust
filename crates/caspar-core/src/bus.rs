//! The typed bus that replaces Qt signals.
//!
//! Every subscriber has its own unbounded queue. An event is cloned into each
//! queue in the order the subscriptions were made, as Qt calls slots in the
//! order they were connected, and nothing is ever dropped: an event that tells
//! a rundown item to play cannot be lost because a meter was slow to read.

use std::fmt;
use std::task::{Context, Poll};

// std and tokio, or loom's under `--cfg caspar_loom` (tests/loom.rs).
use crate::sync::shim::{lock, mpsc, Arc, Mutex};

type Filter<T> = Box<dyn Fn(&T) -> bool + Send + Sync>;

struct Slot<T> {
    sender: mpsc::UnboundedSender<T>,
    filter: Option<Filter<T>>,
}

/// A bus of `T`. Cloning it gives another handle on the same bus.
pub struct Bus<T> {
    slots: Arc<Mutex<Vec<Slot<T>>>>,
}

impl<T> Clone for Bus<T> {
    fn clone(&self) -> Self {
        Self {
            slots: Arc::clone(&self.slots),
        }
    }
}

impl<T> Default for Bus<T> {
    fn default() -> Self {
        Self {
            slots: Arc::new(Mutex::new(Vec::new())),
        }
    }
}

impl<T> fmt::Debug for Bus<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Bus")
            .field("subscribers", &lock(&self.slots).len())
            .finish()
    }
}

impl<T: Clone> Bus<T> {
    /// Creates a `Bus` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// Everything published from now on.
    pub fn subscribe(&self) -> Subscription<T> {
        self.add(None)
    }

    /// Only what `filter` accepts. For a subscriber that wants a few kinds of
    /// event and should not be woken for the rest (playback progress arrives
    /// many times a second).
    pub fn subscribe_where(
        &self,
        filter: impl Fn(&T) -> bool + Send + Sync + 'static,
    ) -> Subscription<T> {
        self.add(Some(Box::new(filter)))
    }

    fn add(&self, filter: Option<Filter<T>>) -> Subscription<T> {
        let (sender, receiver) = mpsc::unbounded_channel();
        lock(&self.slots).push(Slot { sender, filter });
        Subscription { receiver }
    }

    /// Give `value` to every subscriber. Returns how many took it.
    pub fn publish(&self, value: T) -> usize {
        let mut slots = lock(&self.slots);
        let mut delivered = 0;
        slots.retain(|slot| {
            if slot.sender.is_closed() {
                return false;
            }
            if slot.filter.as_ref().is_some_and(|accepts| !accepts(&value)) {
                return true;
            }
            match slot.sender.send(value.clone()) {
                Ok(()) => {
                    delivered += 1;
                    true
                }
                Err(_) => false,
            }
        });
        drop(slots);
        if delivered > 0 {
            // A queued Qt signal wakes the event loop; this wakes the window.
            crate::wake::wake();
        }
        delivered
    }

    /// Subscriptions still held somewhere.
    pub fn subscriber_count(&self) -> usize {
        let mut slots = lock(&self.slots);
        slots.retain(|slot| !slot.sender.is_closed());
        slots.len()
    }
}

/// One subscriber's queue. Dropping it unsubscribes.
pub struct Subscription<T> {
    receiver: mpsc::UnboundedReceiver<T>,
}

impl<T> fmt::Debug for Subscription<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Subscription")
            .field("queued", &self.receiver.len())
            .finish()
    }
}

impl<T> Subscription<T> {
    /// The next event. `None` once every handle on the bus is gone and the
    /// queue is empty.
    pub async fn recv(&mut self) -> Option<T> {
        self.receiver.recv().await
    }

    /// The next event if one is queued. What a UI calls once a frame.
    pub fn try_recv(&mut self) -> Option<T> {
        self.receiver.try_recv().ok()
    }

    /// Everything queued right now.
    pub fn drain(&mut self) -> Vec<T> {
        let mut events = Vec::new();
        while let Some(event) = self.try_recv() {
            events.push(event);
        }
        events
    }

    /// The next event, from a thread that is not running async code.
    pub fn blocking_recv(&mut self) -> Option<T> {
        self.receiver.blocking_recv()
    }

    /// For a caller polling several subscriptions at once.
    pub fn poll_recv(&mut self, cx: &mut Context<'_>) -> Poll<Option<T>> {
        self.receiver.poll_recv(cx)
    }

    /// How many events are queued.
    pub fn len(&self) -> usize {
        self.receiver.len()
    }

    /// Whether it is empty.
    pub fn is_empty(&self) -> bool {
        self.receiver.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // difference: core/signals-queued-not-called
    #[test]
    fn every_subscriber_gets_every_event_in_order() {
        let bus = Bus::new();
        let mut first = bus.subscribe();
        let mut second = bus.subscribe();

        assert_eq!(bus.publish(1), 2);
        assert_eq!(bus.publish(2), 2);

        assert_eq!(first.drain(), vec![1, 2]);
        assert_eq!(second.drain(), vec![1, 2]);
    }

    #[test]
    fn nothing_published_before_subscribing_is_seen() {
        let bus = Bus::new();
        assert_eq!(bus.publish(1), 0);
        let mut late = bus.subscribe();
        bus.publish(2);
        assert_eq!(late.drain(), vec![2]);
    }

    #[test]
    fn a_slow_subscriber_loses_nothing() {
        let bus = Bus::new();
        let mut slow = bus.subscribe();
        for n in 0..10_000 {
            bus.publish(n);
        }
        assert_eq!(slow.len(), 10_000);
        assert_eq!(slow.drain(), (0..10_000).collect::<Vec<_>>());
        assert!(slow.is_empty());
    }

    #[test]
    fn a_filtered_subscriber_gets_only_what_it_asked_for() {
        let bus = Bus::new();
        let mut even = bus.subscribe_where(|n: &i32| n % 2 == 0);
        for n in 0..6 {
            bus.publish(n);
        }
        assert_eq!(even.drain(), vec![0, 2, 4]);
    }

    #[test]
    fn dropping_a_subscription_unsubscribes() {
        let bus = Bus::new();
        let kept = bus.subscribe();
        let dropped = bus.subscribe();
        assert_eq!(bus.subscriber_count(), 2);
        drop(dropped);
        assert_eq!(bus.publish(1), 1);
        assert_eq!(bus.subscriber_count(), 1);
        drop(kept);
    }

    #[test]
    fn a_clone_is_the_same_bus() {
        let bus = Bus::new();
        let mut subscription = bus.subscribe();
        bus.clone().publish("from the clone");
        assert_eq!(subscription.try_recv(), Some("from the clone"));
    }

    #[tokio::test]
    async fn recv_ends_when_the_bus_is_gone() {
        let bus = Bus::new();
        let mut subscription = bus.subscribe();
        bus.publish(7);
        drop(bus);
        assert_eq!(subscription.recv().await, Some(7));
        assert_eq!(subscription.recv().await, None);
    }
}

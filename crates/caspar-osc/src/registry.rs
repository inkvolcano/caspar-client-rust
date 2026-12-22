//! Port of `Core/OscSubscription` and `Core/OscSubscriptionRegistry`.
//!
//! In the original a subscription is a `QObject` that registers itself with
//! the global registry and emits `subscriptionReceived(path, arguments)`. Here
//! a subscription is a handler held by the registry, and the [`OscSubscription`]
//! guard unsubscribes it when dropped, as the C++ destructor did.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use crate::loaded_behind::LoadedBehind;
use crate::value::OscValue;

/// Called with the subscription's own path (not the event path, which may
/// carry the sender's address) and the arguments.
pub type Handler = Arc<dyn Fn(&str, &[OscValue]) + Send + Sync>;

/// Called with a server's address and what it says is loaded behind its
/// layers, when it is about to draw a frame.
pub type ReportHandler = Arc<dyn Fn(&str, &LoadedBehind) + Send + Sync>;

#[derive(Clone)]
struct Entry {
    id: u64,
    path: Arc<str>,
    handler: Handler,
    /// Cleared on unsubscribe, so a handler that a dispatch already took a
    /// snapshot of is not called once it has been unsubscribed.
    alive: Arc<AtomicBool>,
}

/// Who is listening to which OSC path.
#[derive(Default)]
pub struct OscSubscriptionRegistry {
    subscriptions: Mutex<HashMap<String, Vec<Entry>>>,
    reports: Mutex<Vec<(u64, ReportHandler)>>,
    next_id: AtomicU64,
}

/// Identifies one subscription for [`OscSubscriptionRegistry::unsubscribe`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SubscriptionId {
    path: String,
    id: u64,
}

impl SubscriptionId {
    /// The path.
    pub fn path(&self) -> &str {
        &self.path
    }
}

impl OscSubscriptionRegistry {
    /// Creates an `OscSubscriptionRegistry` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// The process-wide registry (`OscSubscriptionRegistry::getInstance()`).
    pub fn instance() -> &'static Arc<OscSubscriptionRegistry> {
        static INSTANCE: OnceLock<Arc<OscSubscriptionRegistry>> = OnceLock::new();
        INSTANCE.get_or_init(|| Arc::new(OscSubscriptionRegistry::new()))
    }

    /// Adds a subscriber for `path`. Subscribers for the same path are called
    /// in the order they subscribed.
    pub fn subscribe(&self, path: &str, handler: Handler) -> SubscriptionId {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let entry = Entry {
            id,
            path: Arc::from(path),
            handler,
            alive: Arc::new(AtomicBool::new(true)),
        };
        self.lock().entry(path.to_owned()).or_default().push(entry);
        SubscriptionId {
            path: path.to_owned(),
            id,
        }
    }

    /// Removes one subscription; the path's entry goes when it is empty.
    pub fn unsubscribe(&self, subscription: &SubscriptionId) {
        let mut subscriptions = self.lock();
        if let Some(entries) = subscriptions.get_mut(&subscription.path) {
            if let Some(at) = entries.iter().position(|e| e.id == subscription.id) {
                entries.remove(at).alive.store(false, Ordering::Release);
            }
            if entries.is_empty() {
                subscriptions.remove(&subscription.path);
            }
        }
    }

    /// Notifies subscribers of an event.
    ///
    /// 1. Exact match: monitor subscriptions include the sender's address,
    ///    e.g. `192.168.1.5/channel/1/stage/layer/10/foreground/file/time`.
    /// 2. Suffix match from the first `/`, when that is not the first
    ///    character: control and WebSocket subscriptions have no address, so
    ///    `192.168.1.5/control/abc123/stop` reaches `/control/abc123/stop`.
    ///
    /// Handlers run after the registry's lock is released, on a snapshot of
    /// the subscribers, so a handler may subscribe or unsubscribe. One that is
    /// unsubscribed during the dispatch, by an earlier handler, is not called.
    /// (In the original either invalidated the iterator in use.)
    pub fn dispatch(&self, event_path: &str, arguments: &[OscValue]) {
        let mut targets: Vec<Entry> = Vec::new();
        {
            let subscriptions = self.lock();
            if let Some(entries) = subscriptions.get(event_path) {
                targets.extend(entries.iter().cloned());
            }
            if let Some(slash) = event_path.find('/') {
                if slash > 0 {
                    if let Some(entries) = subscriptions.get(&event_path[slash..]) {
                        targets.extend(entries.iter().cloned());
                    }
                }
            }
        }
        for target in targets {
            if target.alive.load(Ordering::Acquire) {
                (target.handler)(&target.path, arguments);
            }
        }
    }

    /// Hands a server's report to whoever listens to those, on the caller's
    /// thread.
    pub fn report(&self, address: &str, behind: &LoadedBehind) {
        let handlers = self.report_handlers().clone();
        for (_, handler) in handlers {
            handler(address, behind);
        }
    }

    fn report_handlers(&self) -> std::sync::MutexGuard<'_, Vec<(u64, ReportHandler)>> {
        self.reports
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Number of subscriptions for exactly `path`.
    pub fn subscriber_count(&self, path: &str) -> usize {
        self.lock().get(path).map_or(0, Vec::len)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Vec<Entry>>> {
        // A handler that panicked cannot have left the map half-written: it
        // runs outside the lock.
        self.subscriptions
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// A subscription that lasts as long as this value (`OscSubscription`).
pub struct OscSubscription {
    registry: Arc<OscSubscriptionRegistry>,
    id: SubscriptionId,
}

impl OscSubscription {
    /// Subscribes `handler` to `path` in `registry`.
    pub fn new(
        registry: &Arc<OscSubscriptionRegistry>,
        path: &str,
        handler: impl Fn(&str, &[OscValue]) + Send + Sync + 'static,
    ) -> Self {
        let id = registry.subscribe(path, Arc::new(handler));
        Self {
            registry: Arc::clone(registry),
            id,
        }
    }

    /// Subscribes in the process-wide registry.
    pub fn global(path: &str, handler: impl Fn(&str, &[OscValue]) + Send + Sync + 'static) -> Self {
        Self::new(OscSubscriptionRegistry::instance(), path, handler)
    }

    /// The path.
    pub fn path(&self) -> &str {
        self.id.path()
    }
}

impl Drop for OscSubscription {
    fn drop(&mut self) {
        self.registry.unsubscribe(&self.id);
    }
}

/// Hears the servers' reports as they arrive, for as long as this value lasts.
pub struct ReportSubscription {
    registry: Arc<OscSubscriptionRegistry>,
    id: u64,
}

impl ReportSubscription {
    /// Subscribes `handler` in `registry`. It is called on the task that
    /// receives the reports, so it must not hold that up.
    pub fn new(
        registry: &Arc<OscSubscriptionRegistry>,
        handler: impl Fn(&str, &LoadedBehind) + Send + Sync + 'static,
    ) -> Self {
        let id = registry.next_id.fetch_add(1, Ordering::Relaxed);
        registry.report_handlers().push((id, Arc::new(handler)));
        Self {
            registry: Arc::clone(registry),
            id,
        }
    }
}

impl Drop for ReportSubscription {
    fn drop(&mut self) {
        self.registry
            .report_handlers()
            .retain(|(id, _)| *id != self.id);
    }
}

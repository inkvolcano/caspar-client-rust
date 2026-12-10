//! Remote triggering over OSC: the `/control/...` subscriptions the C++
//! rundown widgets make, for the rundowns the window has open.
//!
//! In the original every row widget subscribes its own addresses on the
//! global `OscSubscriptionRegistry` (`configureOscSubscriptions`,
//! `RundownWidgetHelper::configureBankOscSubscriptions`) and so does each
//! rundown tab, and the handlers run on the main thread. Here
//! [`RemoteTriggers`] keeps one subscription per address that any open
//! rundown listens on ([`RemoteTriggers::sync`]); what arrives waits in a
//! queue until the window takes it ([`RemoteTriggers::take`]) and hands it to
//! the rundowns ([`deliver`]), on the window's thread, as the original did.
//!
//! The rules (which row answers, the locked channel skip, the "Play (OSC)"
//! log line) are caspar-rundown's: [`Rundown::item_remote_trigger`],
//! [`Rundown::bank_remote_trigger`] and [`Rundown::remote_control`].

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use caspar_osc::{OscSubscription, OscSubscriptionRegistry, OscValue};
use caspar_rundown::remote::{bank_of_uid, parse_item_control_address, RUNDOWN_CONTROL_ADDRESSES};
use caspar_rundown::{Host, Rundown, RundownCommand, RundownControl};

/// One control message, as a subscription heard it.
#[derive(Clone, Debug, PartialEq)]
pub struct Received {
    /// The subscription's own path (`/control/cue1/play`), not the address
    /// it came from.
    pub path: String,
    /// The message's arguments.
    pub arguments: Vec<OscValue>,
}

impl Received {
    /// `arguments[0].toInt()`, `None` when there is no argument.
    pub fn argument(&self) -> Option<i32> {
        self.arguments.first().map(OscValue::to_int)
    }
}

type Queue = Arc<Mutex<Vec<Received>>>;

/// Called from the OSC thread when a message is queued.
type Waker = Arc<Mutex<Option<Arc<dyn Fn() + Send + Sync>>>>;

/// The control subscriptions of the open rundowns.
pub struct RemoteTriggers {
    registry: Arc<OscSubscriptionRegistry>,
    subscriptions: BTreeMap<String, OscSubscription>,
    queue: Queue,
    waker: Waker,
}

impl std::fmt::Debug for RemoteTriggers {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RemoteTriggers")
            .field("addresses", &self.subscriptions.keys().collect::<Vec<_>>())
            .finish_non_exhaustive()
    }
}

impl RemoteTriggers {
    /// Subscriptions in `registry`: the client's is
    /// `caspar_core::ClientCore::osc_registry()`.
    pub fn new(registry: Arc<OscSubscriptionRegistry>) -> Self {
        Self {
            registry,
            subscriptions: BTreeMap::new(),
            queue: Arc::default(),
            waker: Arc::default(),
        }
    }

    /// Called, on the OSC thread, each time a message is queued: the window
    /// passes `egui::Context::request_repaint`, so a trigger is taken on the
    /// next frame at once instead of at the next timed repaint (the
    /// original's queued signal runs as soon as the main thread is free).
    /// Work item 190: without it an OSC play waited up to 50 ms.
    pub fn set_waker(&mut self, waker: impl Fn() + Send + Sync + 'static) {
        *self.waker.lock().unwrap_or_else(|p| p.into_inner()) = Some(Arc::new(waker));
    }

    /// Follows the rundowns: subscribes what they listen on now and drops
    /// what nothing listens on any more. Cheap when nothing changed; call it
    /// once a frame, before [`take`](Self::take).
    pub fn sync<'a, C: RundownCommand + 'a>(
        &mut self,
        rundowns: impl IntoIterator<Item = &'a Rundown<C>>,
    ) {
        let mut wanted: Vec<String> = Vec::new();
        for rundown in rundowns {
            if rundown.allow_remote_triggering() {
                wanted.extend(RUNDOWN_CONTROL_ADDRESSES.iter().map(|a| a.to_string()));
            }
            wanted.extend(rundown.item_control_addresses());
        }
        wanted.sort();
        wanted.dedup();
        self.subscribe_exactly(&wanted);
    }

    fn subscribe_exactly(&mut self, wanted: &[String]) {
        if wanted.len() == self.subscriptions.len()
            && wanted
                .iter()
                .zip(self.subscriptions.keys())
                .all(|(a, b)| a == b)
        {
            return;
        }
        self.subscriptions
            .retain(|path, _| wanted.binary_search(path).is_ok());
        for path in wanted {
            if self.subscriptions.contains_key(path) {
                continue;
            }
            let queue = Arc::clone(&self.queue);
            let waker = Arc::clone(&self.waker);
            let subscription =
                OscSubscription::new(&self.registry, path, move |path, arguments| {
                    queue
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .push(Received {
                            path: path.to_string(),
                            arguments: arguments.to_vec(),
                        });
                    let wake = waker.lock().unwrap_or_else(|p| p.into_inner()).clone();
                    if let Some(wake) = wake {
                        wake();
                    }
                });
            self.subscriptions.insert(path.clone(), subscription);
        }
    }

    /// The addresses subscribed now, in order.
    pub fn addresses(&self) -> Vec<&str> {
        self.subscriptions.keys().map(String::as_str).collect()
    }

    /// Everything heard since the last call, in the order heard.
    pub fn take(&mut self) -> Vec<Received> {
        std::mem::take(&mut *self.queue.lock().unwrap_or_else(|p| p.into_inner()))
    }
}

/// What the window knows when a control message is handed over.
pub struct Situation<'a> {
    /// The rundown host.
    pub host: &'a dyn Host,
    /// The rundown tab on screen, an index into the rundowns given: the only
    /// one the rundown's own controls (`/control/play`) act on.
    pub active: Option<usize>,
    /// `shouldPreviewRedirect()` (the preview modifier held, a preview
    /// channel set) for executions that go through the rundown.
    pub preview_active: bool,
    /// The `MarkUsedItems` setting.
    pub mark_used_items: bool,
}

/// Hands one control message to the open rundowns, as the subscriptions of
/// the original do: the active rundown's own control, then every row that
/// answers the address itself, then every row holding the bank it names
/// (after `TriggerBankRegistry::fireBankTriggered` reached every rundown).
/// Returns how many handlers acted; what they did is in each rundown's
/// effects.
pub fn deliver<C: RundownCommand>(
    received: &Received,
    rundowns: &mut [&mut Rundown<C>],
    situation: &Situation<'_>,
) -> usize {
    let argument = received.argument();
    let host = situation.host;
    let mut acted = 0;

    if let Some(control) = RundownControl::from_address(&received.path) {
        if let Some(rundown) = situation.active.and_then(|at| rundowns.get_mut(at)) {
            if rundown.remote_control(host, control, argument, situation.preview_active) {
                acted += 1;
            }
        }
        return acted;
    }

    let Some((uid, playout)) = parse_item_control_address(&received.path) else {
        return 0;
    };
    for rundown in rundowns.iter_mut() {
        for row in rundown.rows_for_item_control(uid, playout) {
            if rundown.item_remote_trigger(
                host,
                row,
                playout,
                argument,
                situation.preview_active,
                situation.mark_used_items,
            ) {
                acted += 1;
            }
        }
    }

    let Some(bank) = bank_of_uid(uid) else {
        return acted;
    };
    if !caspar_rundown::remote::BANK_CONTROLS.contains(&playout) {
        return acted;
    }
    let holders: Vec<(usize, caspar_rundown::ItemId)> = rundowns
        .iter()
        .enumerate()
        .flat_map(|(at, r)| r.rows_for_bank(bank).into_iter().map(move |row| (at, row)))
        .collect();
    for (at, row) in holders {
        if argument.is_none_or(|a| a <= 0) {
            continue;
        }
        for rundown in rundowns.iter_mut() {
            rundown.bank_triggered(host, bank);
        }
        if rundowns[at].bank_remote_trigger(host, row, playout, argument) {
            acted += 1;
        }
    }
    acted
}

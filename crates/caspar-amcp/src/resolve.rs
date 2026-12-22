//! `CasparDevice::resolveIpAddress`: the server's address as an IP, for
//! matching the OSC it sends.
//!
//! A lookup blocks, and the original calls this for every OSC filter it
//! builds, so the answer is kept for as long as the address is the same, and a
//! failure is remembered for thirty seconds before it is tried again.
//!
//! [`SharedResolver`] is what the client holds: the same rules, with the
//! lookup on a thread of its own that the caller waits for at most
//! [`LOOKUP_BUDGET`]. The original waited on the GUI thread for as long as
//! the resolver took, which for a name whose DNS server stopped answering is
//! several seconds per call, for every item that builds a filter.

use std::net::{IpAddr, ToSocketAddrs};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// How long a failed lookup is remembered before it is tried again.
pub const FAILURE_RETRY: Duration = Duration::from_secs(30);

/// The longest [`SharedResolver::resolve`] waits for a lookup. One that takes
/// longer goes on in the background and its answer is kept for the next call.
pub const LOOKUP_BUDGET: Duration = Duration::from_millis(250);

/// A blocking lookup of a name's first address.
pub type BlockingLookup = Arc<dyn Fn(&str) -> Option<IpAddr> + Send + Sync>;

/// The system's resolver (`getaddrinfo`), first address.
pub fn system_blocking_lookup() -> BlockingLookup {
    Arc::new(|name: &str| {
        // `[::1]` is no host name to Qt; Windows' resolver takes it.
        if name.starts_with('[') {
            return None;
        }
        (name, 0)
            .to_socket_addrs()
            .ok()
            .and_then(|mut addrs| addrs.next())
            .map(|a| a.ip())
    })
}

/// Resolves a server's address, remembering the last answer.
#[derive(Debug, Default)]
pub struct Resolver {
    resolved_for: String,
    resolved_to: String,
    failed_for: String,
    failed_at: Option<Instant>,
}

impl Resolver {
    /// A resolver that has looked nothing up yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// The address as an IP, or empty when it does not resolve.
    pub fn resolve(&mut self, address: &str) -> String {
        let lookup = system_blocking_lookup();
        self.resolve_with(address, Instant::now(), |name| lookup(name))
    }

    /// The answer without a lookup: `Some` when the address is an IP, or the
    /// name's answer (or a recent failure, as empty) is kept.
    pub fn known(&self, address: &str, now: Instant) -> Option<String> {
        if address == "localhost" {
            return Some("127.0.0.1".to_string());
        }
        if qtcompat::ip::is_host_address(address) {
            return Some(address.to_string());
        }
        if self.resolved_for == address {
            return Some(self.resolved_to.clone());
        }
        if self.failed_for == address {
            if let Some(at) = self.failed_at {
                if now.duration_since(at) < FAILURE_RETRY {
                    return Some(String::new());
                }
            }
        }
        None
    }

    /// Keep a lookup's answer.
    pub fn record(&mut self, address: &str, answer: Option<IpAddr>, now: Instant) -> String {
        match answer {
            Some(ip) => {
                self.failed_for.clear();
                self.resolved_for = address.to_string();
                self.resolved_to = ip.to_string();
                self.resolved_to.clone()
            }
            None => {
                self.failed_for = address.to_string();
                self.failed_at = Some(now);
                String::new()
            }
        }
    }

    /// [`Resolver::resolve`] with the clock and the lookup given, for tests.
    pub fn resolve_with(
        &mut self,
        address: &str,
        now: Instant,
        lookup: impl FnOnce(&str) -> Option<IpAddr>,
    ) -> String {
        if let Some(known) = self.known(address, now) {
            return known;
        }
        let answer = lookup(address);
        self.record(address, answer, now)
    }
}

/// A lookup under way, which any number of callers can wait on.
type Slot = Arc<(Mutex<bool>, Condvar)>;

struct SharedState {
    resolver: Resolver,
    /// The name being looked up, and the slot its thread signals.
    pending: Option<(String, Slot)>,
}

/// [`Resolver`] for many threads, with the lookup on a thread of its own and
/// the caller's wait capped (see the module).
#[derive(Clone)]
pub struct SharedResolver {
    state: Arc<Mutex<SharedState>>,
    lookup: BlockingLookup,
    budget: Duration,
}

impl Default for SharedResolver {
    fn default() -> Self {
        Self::new(system_blocking_lookup(), LOOKUP_BUDGET)
    }
}

impl std::fmt::Debug for SharedResolver {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SharedResolver")
            .field("budget", &self.budget)
            .finish_non_exhaustive()
    }
}

impl SharedResolver {
    /// A resolver with the lookup and the longest wait given.
    pub fn new(lookup: BlockingLookup, budget: Duration) -> Self {
        SharedResolver {
            state: Arc::new(Mutex::new(SharedState {
                resolver: Resolver::new(),
                pending: None,
            })),
            lookup,
            budget,
        }
    }

    /// A resolver with the same lookup and budget that has looked nothing up
    /// (one per server: each keeps the answer for its own address).
    pub fn fresh(&self) -> Self {
        Self::new(Arc::clone(&self.lookup), self.budget)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, SharedState> {
        self.state.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Starts looking `address` up without waiting, so that the first
    /// [`SharedResolver::resolve`] (on the window's thread, when a panel
    /// builds its OSC filter) finds the answer kept instead of waiting up
    /// to the budget for it. Does nothing when the answer is known or a
    /// lookup of it is under way.
    pub fn prefetch(&self, address: &str) {
        let _ = self.slot_for(address);
    }

    /// The lookup of `address` under way, started if there is none; `None`
    /// when the answer is known.
    fn slot_for(&self, address: &str) -> Option<Slot> {
        let (slot, start) = {
            let mut state = self.lock();
            if state.resolver.known(address, Instant::now()).is_some() {
                return None;
            }
            match &state.pending {
                Some((name, slot)) if name == address => (slot.clone(), false),
                _ => {
                    let slot: Slot = Arc::new((Mutex::new(false), Condvar::new()));
                    state.pending = Some((address.to_string(), slot.clone()));
                    (slot, true)
                }
            }
        };
        if start {
            self.start(address.to_string(), slot.clone());
        }
        Some(slot)
    }

    /// The address as an IP; empty when it does not resolve, or when the
    /// lookup has not answered within the budget (its answer is kept when it
    /// comes).
    pub fn resolve(&self, address: &str) -> String {
        let Some(slot) = self.slot_for(address) else {
            return self
                .lock()
                .resolver
                .known(address, Instant::now())
                .unwrap_or_default();
        };

        let (done, signal) = &*slot;
        let done = done.lock().unwrap_or_else(|p| p.into_inner());
        let _ = signal
            .wait_timeout_while(done, self.budget, |done| !*done)
            .unwrap_or_else(|p| p.into_inner());
        self.lock()
            .resolver
            .known(address, Instant::now())
            .unwrap_or_default()
    }

    /// The answer when it is known now (an IP, a kept answer, or a recent
    /// failure as empty); otherwise `None`, and the lookup goes on in the
    /// background (one at a time) for a later call. Never waits: for the
    /// window's thread, which asks on every pass.
    pub fn try_resolve(&self, address: &str) -> Option<String> {
        let slot = {
            let mut state = self.lock();
            if let Some(known) = state.resolver.known(address, Instant::now()) {
                return Some(known);
            }
            if state
                .pending
                .as_ref()
                .is_some_and(|(name, _)| name == address)
            {
                return None;
            }
            let slot: Slot = Arc::new((Mutex::new(false), Condvar::new()));
            state.pending = Some((address.to_string(), slot.clone()));
            slot
        };
        self.start(address.to_string(), slot);
        None
    }

    fn start(&self, address: String, slot: Slot) {
        let job = {
            let state = Arc::clone(&self.state);
            let lookup = Arc::clone(&self.lookup);
            move || finish(&state, &lookup, &address, &slot)
        };
        let job = Arc::new(Mutex::new(Some(job)));
        let in_thread = Arc::clone(&job);
        let spawned = std::thread::Builder::new()
            .name("caspar-resolve".into())
            .spawn(move || {
                if let Some(job) = in_thread.lock().unwrap_or_else(|p| p.into_inner()).take() {
                    job();
                }
            });
        if spawned.is_err() {
            // No thread to be had: look it up here, as the original would.
            if let Some(job) = job.lock().unwrap_or_else(|p| p.into_inner()).take() {
                job();
            }
        }
    }
}

/// Look `address` up, keep the answer, and wake everyone waiting on `slot`.
fn finish(state: &Mutex<SharedState>, lookup: &BlockingLookup, address: &str, slot: &Slot) {
    let answer = lookup(address);
    {
        let mut state = state.lock().unwrap_or_else(|p| p.into_inner());
        state.resolver.record(address, answer, Instant::now());
        if state
            .pending
            .as_ref()
            .is_some_and(|(_, pending)| Arc::ptr_eq(pending, slot))
        {
            state.pending = None;
        }
    }
    let (done, signal) = &**slot;
    *done.lock().unwrap_or_else(|p| p.into_inner()) = true;
    signal.notify_all();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    // difference: amcp/resolveipaddress-returns-anything-qhostaddress-accepts-written
    #[test]
    fn an_ip_or_localhost_needs_no_lookup() {
        let mut r = Resolver::new();
        let never = |_: &str| -> Option<IpAddr> { panic!("looked up") };
        assert_eq!(
            r.resolve_with("localhost", Instant::now(), never),
            "127.0.0.1"
        );
        assert_eq!(
            r.resolve_with("10.0.0.5", Instant::now(), never),
            "10.0.0.5"
        );
        // QHostAddress takes these too, and the original returns them as given
        for literal in ["127.1", " 10.0.0.5 ", "fe80::1%eth0", "0x7f.1"] {
            assert_eq!(r.resolve_with(literal, Instant::now(), never), literal);
        }
    }

    #[test]
    fn a_name_is_looked_up_once() {
        let mut r = Resolver::new();
        let calls = Cell::new(0);
        let lookup = |_: &str| {
            calls.set(calls.get() + 1);
            Some("192.168.1.20".parse().unwrap())
        };
        assert_eq!(
            r.resolve_with("playout", Instant::now(), lookup),
            "192.168.1.20"
        );
        assert_eq!(
            r.resolve_with("playout", Instant::now(), lookup),
            "192.168.1.20"
        );
        assert_eq!(calls.get(), 1);
    }

    #[test]
    fn a_failure_is_retried_after_thirty_seconds() {
        let mut r = Resolver::new();
        let start = Instant::now();
        assert_eq!(r.resolve_with("gone", start, |_| None), "");
        let never = |_: &str| -> Option<IpAddr> { panic!("retried too soon") };
        assert_eq!(
            r.resolve_with("gone", start + Duration::from_secs(29), never),
            ""
        );
        assert_eq!(
            r.resolve_with("gone", start + Duration::from_secs(31), |_| Some(
                "10.1.1.1".parse().unwrap()
            )),
            "10.1.1.1"
        );
    }

    #[test]
    fn a_failure_is_retried_at_exactly_thirty_seconds() {
        let mut r = Resolver::new();
        let start = Instant::now();
        assert_eq!(r.resolve_with("gone", start, |_| None), "");
        assert_eq!(
            r.resolve_with("gone", start + FAILURE_RETRY, |_| Some(
                "10.1.1.2".parse().unwrap()
            )),
            "10.1.1.2"
        );
    }

    #[test]
    fn resolve_answers_an_ip_as_given() {
        let mut r = Resolver::new();
        assert_eq!(r.resolve("10.9.8.7"), "10.9.8.7");
        assert_eq!(r.resolve("localhost"), "127.0.0.1");
    }

    #[test]
    fn a_fresh_resolver_keeps_the_lookup_but_not_the_answers() {
        let calls = Arc::new(Mutex::new(Vec::<String>::new()));
        let lookup: BlockingLookup = {
            let calls = calls.clone();
            Arc::new(move |name: &str| {
                calls.lock().unwrap().push(name.to_string());
                Some("10.20.30.40".parse().unwrap())
            })
        };
        let first = SharedResolver::new(lookup, Duration::from_secs(5));
        assert_eq!(first.resolve("caspar.invalid"), "10.20.30.40");
        let second = first.fresh();
        assert_eq!(second.resolve("caspar.invalid"), "10.20.30.40");
        assert_eq!(calls.lock().unwrap().len(), 2);
    }

    #[test]
    fn a_hanging_lookup_of_one_name_does_not_hold_up_another() {
        let gate = Arc::new((Mutex::new(false), Condvar::new()));
        let lookup: BlockingLookup = {
            let gate = gate.clone();
            Arc::new(move |name: &str| {
                if name == "slow.invalid" {
                    let (open, signal) = &*gate;
                    let open = open.lock().unwrap();
                    drop(signal.wait_while(open, |open| !*open).unwrap());
                    return None;
                }
                Some("10.0.0.9".parse().unwrap())
            })
        };
        let r = SharedResolver::new(lookup, Duration::from_millis(100));
        assert_eq!(r.resolve("slow.invalid"), "");
        assert_eq!(r.resolve("fast.invalid"), "10.0.0.9");
        let (open, signal) = &*gate;
        *open.lock().unwrap() = true;
        signal.notify_all();
    }

    // difference: amcp/resolveipaddress-waits-most-250-ms
    #[test]
    fn a_lookup_that_hangs_costs_the_caller_only_the_budget() {
        let gate = Arc::new((Mutex::new(false), Condvar::new()));
        let calls = Arc::new(Mutex::new(0));
        let lookup: BlockingLookup = {
            let (gate, calls) = (gate.clone(), calls.clone());
            Arc::new(move |_: &str| {
                *calls.lock().unwrap() += 1;
                let (open, signal) = &*gate;
                let open = open.lock().unwrap();
                drop(signal.wait_while(open, |open| !*open).unwrap());
                Some("10.2.3.4".parse().unwrap())
            })
        };
        let r = SharedResolver::new(lookup, Duration::from_millis(50));
        for _ in 0..3 {
            let started = Instant::now();
            assert_eq!(r.resolve("stalled"), "");
            assert!(started.elapsed() < Duration::from_millis(500));
        }
        // One lookup, however often it was asked for while it ran.
        assert_eq!(*calls.lock().unwrap(), 1);

        let (open, signal) = &*gate;
        *open.lock().unwrap() = true;
        signal.notify_all();
        let started = Instant::now();
        while r.resolve("stalled").is_empty() {
            assert!(started.elapsed() < Duration::from_secs(5), "answer kept");
        }
        assert_eq!(r.resolve("stalled"), "10.2.3.4");
        assert_eq!(*calls.lock().unwrap(), 1);
    }

    #[test]
    fn a_quick_lookup_answers_the_first_call() {
        let r = SharedResolver::new(
            Arc::new(|_: &str| Some("192.168.7.7".parse().unwrap())),
            LOOKUP_BUDGET,
        );
        assert_eq!(r.resolve("playout"), "192.168.7.7");
        assert_eq!(r.resolve("localhost"), "127.0.0.1");
        assert_eq!(r.resolve("127.1"), "127.1");
    }

    #[test]
    fn try_resolve_never_waits_and_keeps_the_answer() {
        let gate = Arc::new((Mutex::new(false), Condvar::new()));
        let calls = Arc::new(Mutex::new(0));
        let lookup: BlockingLookup = {
            let (gate, calls) = (gate.clone(), calls.clone());
            Arc::new(move |_: &str| {
                *calls.lock().unwrap() += 1;
                let (open, signal) = &*gate;
                let open = open.lock().unwrap();
                drop(signal.wait_while(open, |open| !*open).unwrap());
                None
            })
        };
        // A budget far longer than the test: try_resolve must not use it.
        let r = SharedResolver::new(lookup, Duration::from_secs(60));
        let started = Instant::now();
        for _ in 0..3 {
            assert_eq!(r.try_resolve("stalled"), None);
        }
        assert!(started.elapsed() < Duration::from_millis(500));
        assert_eq!(r.try_resolve("10.0.0.9"), Some("10.0.0.9".into()));
        assert_eq!(r.try_resolve("localhost"), Some("127.0.0.1".into()));

        let (open, signal) = &*gate;
        *open.lock().unwrap() = true;
        signal.notify_all();
        let started = Instant::now();
        loop {
            match r.try_resolve("stalled") {
                // A failure is kept as empty, for thirty seconds.
                Some(answer) => {
                    assert_eq!(answer, "");
                    break;
                }
                None => assert!(started.elapsed() < Duration::from_secs(5)),
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(*calls.lock().unwrap(), 1);
    }

    #[test]
    fn a_prefetched_name_is_answered_without_waiting() {
        let calls = Arc::new(Mutex::new(0));
        let lookup: BlockingLookup = {
            let calls = calls.clone();
            Arc::new(move |_: &str| {
                *calls.lock().unwrap() += 1;
                std::thread::sleep(Duration::from_millis(100));
                Some("10.9.8.7".parse().unwrap())
            })
        };
        let r = SharedResolver::new(lookup, Duration::from_secs(5));
        let started = Instant::now();
        r.prefetch("studio");
        r.prefetch("studio");
        assert!(started.elapsed() < Duration::from_millis(50), "no wait");
        std::thread::sleep(Duration::from_millis(400));
        let started = Instant::now();
        assert_eq!(r.resolve("studio"), "10.9.8.7");
        assert!(started.elapsed() < Duration::from_millis(50), "kept");
        assert_eq!(*calls.lock().unwrap(), 1);
        r.prefetch("10.0.0.1");
        assert_eq!(*calls.lock().unwrap(), 1, "an IP needs no lookup");
    }
}

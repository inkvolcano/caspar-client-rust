//! One [`Takes`] for each server, shared by everything that plays on it.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use caspar_osc::{LoadedBehind, OscSubscriptionRegistry, ReportSubscription};
use caspar_playout::{Take, Takes};

/// Writes a command to the server of that name, from any thread.
pub type Sender = Arc<dyn Fn(&str, &str) + Send + Sync>;

/// How what waits is sent when a server's report arrives: at once, without
/// the thread the items play on.
#[derive(Clone)]
pub struct ReportLink {
    /// Writes to the servers.
    pub send: Sender,
    /// When the clock the items play on started; `None` while it stands.
    pub started: Option<Instant>,
    /// Milliseconds added to that clock.
    pub offset_ms: u64,
}

#[derive(Default)]
struct Shared {
    servers: BTreeMap<String, Takes>,
    /// Where each server's reports come from.
    addresses: BTreeMap<String, String>,
    link: Option<ReportLink>,
}

impl Shared {
    fn report(&mut self, address: &str, behind: &LoadedBehind) {
        let Some(link) = &self.link else {
            return;
        };
        let running = link.started.map_or(0, |at| at.elapsed().as_millis() as u64);
        let now_ms = running + link.offset_ms;
        for (device, takes) in &mut self.servers {
            if self.addresses.get(device).is_none_or(|at| at != address) {
                continue;
            }
            for (channel, layers) in behind {
                for line in takes.report(*channel, layers, now_ms) {
                    (link.send)(device, &line);
                }
            }
        }
    }
}

/// The servers' [`Takes`] by name. A clone is the same set.
#[derive(Clone, Default)]
pub struct SharedTakes(Arc<Mutex<Shared>>);

impl std::fmt::Debug for SharedTakes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("SharedTakes")
            .field(&self.lock().servers)
            .finish()
    }
}

impl SharedTakes {
    fn lock(&self) -> MutexGuard<'_, Shared> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Hears the servers' reports in `registry` for as long as the
    /// subscription lasts. What a report sets free is written while the lock
    /// is held, so that a command decided afterwards also goes out after it.
    pub fn hear_reports(&self, registry: &Arc<OscSubscriptionRegistry>) -> ReportSubscription {
        let takes = self.clone();
        ReportSubscription::new(registry, move |address, behind| {
            takes.lock().report(address, behind);
        })
    }

    /// Says how to write to the servers and where the reports of each come
    /// from. Until then, and for a server without an address, nothing is
    /// done with the reports.
    pub fn connect(&self, link: ReportLink, address_of: impl Fn(&str) -> Option<String>) {
        let mut shared = self.lock();
        shared.link = Some(link);
        shared.addresses = shared
            .servers
            .keys()
            .filter_map(|device| Some((device.clone(), address_of(device)?)))
            .collect();
    }

    /// [`Takes::play`] on `device`: what to send now, with the device.
    pub fn play(&self, device: &str, take: &Take, now_ms: u64) -> Vec<(String, String)> {
        let mut shared = self.lock();
        let takes = shared.servers.entry(device.to_string()).or_default();
        named(device, takes.play(take, now_ms))
    }

    /// [`Takes::pass`] on `device`.
    pub fn pass(&self, device: &str, command: &str) -> Vec<(String, String)> {
        match self.lock().servers.get_mut(device) {
            Some(takes) => named(device, takes.pass(command)),
            None => vec![(device.to_string(), command.to_string())],
        }
    }

    /// [`Takes::clip`] on `device`, for the layer `(channel, videolayer)`.
    pub fn clip(
        &self,
        device: &str,
        (channel, videolayer): (i32, i32),
        remaining_ms: u64,
        looping: bool,
        now_ms: u64,
    ) {
        if let Some(takes) = self.lock().servers.get_mut(device) {
            takes.clip(channel, videolayer, remaining_ms, looping, now_ms);
        }
    }

    /// When [`SharedTakes::poll`] has something to send.
    pub fn next_deadline(&self) -> Option<u64> {
        let shared = self.lock();
        shared
            .servers
            .values()
            .filter_map(Takes::next_deadline)
            .min()
    }

    /// What is due on every server, see [`Takes::poll`].
    pub fn poll(&self, now_ms: u64, armed_before: u64) -> Vec<(String, String)> {
        self.lock()
            .servers
            .iter_mut()
            .flat_map(|(device, takes)| named(device, takes.poll(now_ms, armed_before)))
            .collect()
    }
}

fn named(device: &str, commands: Vec<String>) -> Vec<(String, String)> {
    commands
        .into_iter()
        .map(|command| (device.to_string(), command))
        .collect()
}

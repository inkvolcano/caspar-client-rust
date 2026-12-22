//! One [`Takes`] for each server, shared by everything that plays on it.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use caspar_playout::{Take, Takes};

/// The servers' [`Takes`] by name. A clone is the same set.
#[derive(Debug, Clone, Default)]
pub struct SharedTakes(Arc<Mutex<BTreeMap<String, Takes>>>);

impl SharedTakes {
    fn lock(&self) -> MutexGuard<'_, BTreeMap<String, Takes>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// [`Takes::play`] on `device`: what to send now, with the device.
    pub fn play(&self, device: &str, take: &Take, now_ms: u64) -> Vec<(String, String)> {
        let mut servers = self.lock();
        let takes = servers.entry(device.to_string()).or_default();
        named(device, takes.play(take, now_ms))
    }

    /// [`Takes::pass`] on `device`.
    pub fn pass(&self, device: &str, command: &str) -> Vec<(String, String)> {
        match self.lock().get_mut(device) {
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
        if let Some(takes) = self.lock().get_mut(device) {
            takes.clip(channel, videolayer, remaining_ms, looping, now_ms);
        }
    }

    /// When [`SharedTakes::poll`] has something to send.
    pub fn next_deadline(&self) -> Option<u64> {
        self.lock().values().filter_map(Takes::next_deadline).min()
    }

    /// What is due on every server, see [`Takes::poll`].
    pub fn poll(&self, now_ms: u64, armed_before: u64) -> Vec<(String, String)> {
        self.lock()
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

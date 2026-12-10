//! `Core/DeviceManager`: the servers the client is connected to, and which of
//! their channels are locked.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use tokio::time::Instant;

use crate::bus::{Bus, Subscription};
use crate::interfaces::{DeviceFactory, DeviceModel, SharedDevice, Store};
use crate::sync::lock;
use qtcompat::Utf16Key as QtKey;

/// The original's signals.
#[derive(Clone)]
pub enum DeviceManagerEvent {
    /// A server Settings no longer lists was disconnected and dropped.
    DeviceRemoved,
    /// A server was added. It is told to connect straight after this.
    DeviceAdded(SharedDevice),
    /// A channel was locked or unlocked. An empty `device_name` says the
    /// change was to the lock that covers that channel on every server.
    ChannelLockChanged {
        /// Server (device) name.
        device_name: String,
        /// Channel on the server.
        channel: i32,
        /// Whether the channel is now locked.
        locked: bool,
    },
    /// Once a second for each timed lock that is still running.
    TimedLockTick {
        /// Server (device) name.
        device_name: String,
        /// Channel on the server.
        channel: i32,
        /// Seconds until the lock ends.
        remaining_secs: i32,
    },
}

impl fmt::Debug for DeviceManagerEvent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DeviceRemoved => f.write_str("DeviceRemoved"),
            Self::DeviceAdded(device) => {
                write!(f, "DeviceAdded({}:{})", device.address(), device.port())
            }
            Self::ChannelLockChanged {
                device_name,
                channel,
                locked,
            } => f
                .debug_struct("ChannelLockChanged")
                .field("device_name", device_name)
                .field("channel", channel)
                .field("locked", locked)
                .finish(),
            Self::TimedLockTick {
                device_name,
                channel,
                remaining_secs,
            } => f
                .debug_struct("TimedLockTick")
                .field("device_name", device_name)
                .field("channel", channel)
                .field("remaining_secs", remaining_secs)
                .finish(),
        }
    }
}

/// Called with each server as it is added, before it is told to connect.
pub type DeviceAddedHook = Box<dyn Fn(&SharedDevice) + Send + Sync>;

/// How often a running timed lock reports what is left of it.
pub const TIMED_LOCK_TICK: Duration = Duration::from_millis(1000);

struct TimedLockEntry {
    started: Instant,
    duration_secs: i32,
}

impl TimedLockEntry {
    /// Whole seconds left, as the original computes it; can be negative.
    fn remaining(&self, now: Instant) -> i32 {
        let elapsed = (now.saturating_duration_since(self.started).as_millis() / 1000) as i32;
        self.duration_secs - elapsed
    }
}

#[derive(Default)]
struct State {
    device_models: BTreeMap<QtKey, DeviceModel>,
    devices: BTreeMap<QtKey, SharedDevice>,
    locked_channels: BTreeMap<QtKey, BTreeSet<i32>>,
    global_locked_channels: BTreeSet<i32>,
    /// Per server, per channel.
    timed_locks: BTreeMap<QtKey, BTreeMap<i32, TimedLockEntry>>,
    /// The original's `tickTimer->isActive()`.
    tick_active: bool,
    /// Moves on each time the tick timer is started or stopped, so a ticker
    /// from before a stop does not carry on after the next start.
    tick_generation: u64,
    /// The ticker task of the running generation, for [`DeviceManager::close`].
    ticker: Option<tokio::task::AbortHandle>,
}

impl State {
    fn is_channel_locked(&self, device_name: &str, channel: i32) -> bool {
        if self.global_locked_channels.contains(&channel) {
            return true;
        }
        self.locked_channels
            .get(&QtKey(device_name.to_string()))
            .is_some_and(|channels| channels.contains(&channel))
    }

    fn is_timed_lock(&self, device_name: &str, channel: i32) -> bool {
        self.timed_locks
            .get(&QtKey(device_name.to_string()))
            .is_some_and(|channels| channels.contains_key(&channel))
    }

    fn clear_timed_lock(&mut self, device_name: &str, channel: i32) {
        let key = QtKey(device_name.to_string());
        if let Some(channels) = self.timed_locks.get_mut(&key) {
            channels.remove(&channel);
            if channels.is_empty() {
                self.timed_locks.remove(&key);
            }
        }

        // Stop the tick timer if no timed locks remain.
        if self.timed_locks.is_empty() && self.tick_active {
            self.tick_active = false;
            self.tick_generation += 1;
            // Ended now, not at its next tick (it may be the caller; an
            // abort then takes effect when it next waits).
            if let Some(ticker) = self.ticker.take() {
                ticker.abort();
            }
        }
    }
}

struct Inner {
    database: Arc<dyn Store>,
    factory: Box<dyn DeviceFactory>,
    bus: Bus<DeviceManagerEvent>,
    hooks: Mutex<Vec<DeviceAddedHook>>,
    state: Mutex<State>,
}

/// What `initialize`, `uninitialize` and `refresh` do to servers once the
/// maps are settled. Done with the state unlocked, in the original's order.
enum Step {
    Disconnect(SharedDevice),
    Removed,
    Added(SharedDevice),
    Connect(SharedDevice),
}

/// The servers the client is connected to. Cloning it gives another handle on
/// the same manager.
#[derive(Clone)]
pub struct DeviceManager {
    inner: Arc<Inner>,
}

impl DeviceManager {
    /// `database` is where Settings keeps its servers; `factory` is the
    /// original's `new CasparDevice(address, port)`.
    pub fn new(database: Arc<dyn Store>, factory: impl DeviceFactory + 'static) -> Self {
        Self {
            inner: Arc::new(Inner {
                database,
                factory: Box::new(factory),
                bus: Bus::new(),
                hooks: Mutex::new(Vec::new()),
                state: Mutex::new(State::default()),
            }),
        }
    }

    /// The manager's signals from now on.
    pub fn subscribe(&self) -> Subscription<DeviceManagerEvent> {
        self.inner.bus.subscribe()
    }

    /// Call `hook` with each server as it is added, before the server is told
    /// to connect and before `DeviceAdded` can be read by anyone.
    ///
    /// This is the original's direct connection to `deviceAdded`: the library
    /// subscribes to a new server's signals here, so it cannot miss the server
    /// saying it is connected.
    pub fn on_device_added(&self, hook: impl Fn(&SharedDevice) + Send + Sync + 'static) {
        lock(&self.inner.hooks).push(Box::new(hook));
    }

    /// Connect to every server Settings lists.
    pub fn initialize(&self) {
        let models = self.inner.database.get_devices();
        let mut steps = Vec::new();
        {
            let mut state = lock(&self.inner.state);
            for model in models {
                let device = self.inner.factory.create(&model.address, model.port);
                let key = QtKey(model.name.clone());
                state.device_models.insert(key.clone(), model);
                state.devices.insert(key, Arc::clone(&device));
                steps.push(Step::Added(Arc::clone(&device)));
                steps.push(Step::Connect(device));
            }
        }
        self.run(steps);
    }

    /// [`uninitialize`](Self::uninitialize) on quit: every server is
    /// disconnected as there, and then each connection's task ends
    /// ([`CasparDevice::close_device`](crate::interfaces::CasparDevice::close_device)), as does the timed-lock ticker, so
    /// nothing is left running for the runtime to cancel.
    pub fn close(&self) {
        let devices: Vec<SharedDevice> = {
            let mut state = lock(&self.inner.state);
            state.tick_active = false;
            state.tick_generation += 1;
            if let Some(ticker) = state.ticker.take() {
                ticker.abort();
            }
            state.devices.values().cloned().collect()
        };
        for device in devices {
            device.close_device();
        }
    }

    /// Disconnect from every server.
    pub fn uninitialize(&self) {
        let steps = lock(&self.inner.state)
            .devices
            .values()
            .map(|device| Step::Disconnect(Arc::clone(device)))
            .collect();
        self.run(steps);
    }

    /// Follow Settings: drop the servers it no longer lists, add the ones it
    /// now does.
    pub fn refresh(&self) {
        let models = self.inner.database.get_devices();
        let mut steps = Vec::new();
        {
            let mut state = lock(&self.inner.state);

            // Disconnect old devices. A server is old when no listed server
            // has its address; its name is not looked at.
            let keys: Vec<QtKey> = state.devices.keys().cloned().collect();
            for key in keys {
                let device = Arc::clone(&state.devices[&key]);
                let address = device.address();
                if !models.iter().any(|model| model.address == address) {
                    state.devices.remove(&key);
                    state.device_models.remove(&key);
                    steps.push(Step::Disconnect(device));
                    steps.push(Step::Removed);
                }
            }

            // Connect new devices.
            for model in models {
                let key = QtKey(model.name.clone());

                // A server already connected keeps its connection, but takes
                // the rest of what Settings now holds - its server, template
                // and media folders - so a folder changed there is followed
                // without restarting the client.
                let same_endpoint = state.device_models.get(&key).is_some_and(|known| {
                    known.address == model.address && known.port == model.port
                });
                if state.devices.contains_key(&key) && same_endpoint {
                    state.device_models.insert(key, model);
                    continue;
                }

                if !state.devices.contains_key(&key) {
                    let device = self.inner.factory.create(&model.address, model.port);
                    state.device_models.insert(key.clone(), model);
                    state.devices.insert(key, Arc::clone(&device));
                    steps.push(Step::Added(Arc::clone(&device)));
                    steps.push(Step::Connect(device));
                }
            }
        }
        self.run(steps);
    }

    fn run(&self, steps: Vec<Step>) {
        for step in steps {
            match step {
                Step::Disconnect(device) => device.disconnect_device(),
                Step::Removed => {
                    self.inner.bus.publish(DeviceManagerEvent::DeviceRemoved);
                }
                Step::Added(device) => {
                    for hook in lock(&self.inner.hooks).iter() {
                        hook(&device);
                    }
                    self.inner
                        .bus
                        .publish(DeviceManagerEvent::DeviceAdded(device));
                }
                Step::Connect(device) => device.connect_device(),
            }
        }
    }

    /// Every server's settings, in name order.
    pub fn device_models(&self) -> Vec<DeviceModel> {
        lock(&self.inner.state)
            .device_models
            .values()
            .cloned()
            .collect()
    }

    /// The settings of the server named `name`, if there is one.
    pub fn device_model_by_name(&self, name: &str) -> Option<DeviceModel> {
        let model = lock(&self.inner.state)
            .device_models
            .values()
            .find(|model| model.name == name)
            .cloned();
        if model.is_none() {
            tracing::warn!("No DeviceModel found for name: {name}");
        }
        model
    }

    /// The first server, in name order, at this address.
    pub fn device_model_by_address(&self, address: &str) -> Option<DeviceModel> {
        let model = lock(&self.inner.state)
            .device_models
            .values()
            .find(|model| model.address == address)
            .cloned();
        if model.is_none() {
            tracing::warn!("No DeviceModel found for address: {address}");
        }
        model
    }

    /// The device count.
    pub fn device_count(&self) -> usize {
        lock(&self.inner.state).devices.len()
    }

    /// How many of the servers are connected now.
    pub fn connected_count(&self) -> usize {
        lock(&self.inner.state)
            .devices
            .values()
            .filter(|device| device.is_connected())
            .count()
    }

    /// The connection to the server named `name`, if there is one.
    pub fn device_by_name(&self, name: &str) -> Option<SharedDevice> {
        // A handful of servers: looked through rather than looked up, so
        // the window's every-frame questions build no key.
        lock(&self.inner.state)
            .devices
            .iter()
            .find(|(key, _)| key.0 == name)
            .map(|(_, device)| device.clone())
    }

    /// Whether this very connection is one of the manager's servers.
    pub fn holds(&self, device: &SharedDevice) -> bool {
        lock(&self.inner.state)
            .devices
            .values()
            .any(|held| std::ptr::addr_eq(Arc::as_ptr(held), Arc::as_ptr(device)))
    }

    /// Locked on this server, or locked on every server.
    pub fn is_channel_locked(&self, device_name: &str, channel: i32) -> bool {
        lock(&self.inner.state).is_channel_locked(device_name, channel)
    }

    /// Lock an unlocked channel of one server, unlock a locked one.
    pub fn toggle_channel_lock(&self, device_name: &str, channel: i32) {
        let mut state = lock(&self.inner.state);

        // Cancel any active timed lock when manually toggling.
        state.clear_timed_lock(device_name, channel);

        let channels = state
            .locked_channels
            .entry(QtKey(device_name.to_string()))
            .or_default();
        if !channels.remove(&channel) {
            channels.insert(channel);
        }

        let locked = state.is_channel_locked(device_name, channel);
        self.inner
            .bus
            .publish(DeviceManagerEvent::ChannelLockChanged {
                device_name: device_name.to_string(),
                channel,
                locked,
            });
    }

    /// Lock or unlock a channel number on every server at once.
    pub fn toggle_global_channel_lock(&self, channel: i32) {
        let mut state = lock(&self.inner.state);

        if !state.global_locked_channels.remove(&channel) {
            state.global_locked_channels.insert(channel);
        }
        let global_locked = state.global_locked_channels.contains(&channel);

        // Emit for each device so UI updates all rows.
        for key in state.devices.keys() {
            let own = state
                .locked_channels
                .get(key)
                .is_some_and(|channels| channels.contains(&channel));
            self.inner
                .bus
                .publish(DeviceManagerEvent::ChannelLockChanged {
                    device_name: key.0.clone(),
                    channel,
                    locked: global_locked || own,
                });
        }

        // Emit with empty device name to signal global change.
        self.inner
            .bus
            .publish(DeviceManagerEvent::ChannelLockChanged {
                device_name: String::new(),
                channel,
                locked: global_locked,
            });
    }

    /// The channels locked on one server, not counting the global locks.
    pub fn locked_channels(&self, device_name: &str) -> BTreeSet<i32> {
        lock(&self.inner.state)
            .locked_channels
            .get(&QtKey(device_name.to_string()))
            .cloned()
            .unwrap_or_default()
    }

    /// The global locked channels.
    pub fn global_locked_channels(&self) -> BTreeSet<i32> {
        lock(&self.inner.state).global_locked_channels.clone()
    }

    /// Lock a channel for `duration_secs`, then unlock it. Reports what is
    /// left once a second while it runs.
    ///
    /// The countdown runs by itself: on the tokio runtime when called inside
    /// one, otherwise on a thread of its own (the window calls this from its
    /// UI thread, which has no runtime, and must not have to tick it: a lock
    /// that never ran out kept the channel locked for good).
    /// [`timed_lock_tick_update`](Self::timed_lock_tick_update) may still be
    /// called by hand.
    pub fn set_timed_channel_lock(&self, device_name: &str, channel: i32, duration_secs: i32) {
        let mut state = lock(&self.inner.state);

        // Clear any existing timed lock on this channel.
        state.clear_timed_lock(device_name, channel);

        // Lock the channel.
        let key = QtKey(device_name.to_string());
        state
            .locked_channels
            .entry(key.clone())
            .or_default()
            .insert(channel);

        // Record timed lock data.
        state.timed_locks.entry(key).or_default().insert(
            channel,
            TimedLockEntry {
                started: Instant::now(),
                duration_secs,
            },
        );

        // Start the master tick timer if not already running.
        if !state.tick_active {
            state.tick_active = true;
            state.tick_generation += 1;
            match self.spawn_ticker(state.tick_generation) {
                // A ticker stopped less than a tick ago is still asleep:
                // end it now rather than lose its handle.
                Some(task) => {
                    if let Some(old) = std::mem::replace(&mut state.ticker, task) {
                        old.abort();
                    }
                }
                // Try again with the next timed lock rather than never.
                None => state.tick_active = false,
            }
        }

        self.inner
            .bus
            .publish(DeviceManagerEvent::ChannelLockChanged {
                device_name: device_name.to_string(),
                channel,
                locked: true,
            });
        self.inner.bus.publish(DeviceManagerEvent::TimedLockTick {
            device_name: device_name.to_string(),
            channel,
            remaining_secs: duration_secs,
        });
    }

    /// Whether it is timed lock.
    pub fn is_timed_lock(&self, device_name: &str, channel: i32) -> bool {
        lock(&self.inner.state).is_timed_lock(device_name, channel)
    }

    /// Whole seconds left of a timed lock; 0 when there is none.
    pub fn remaining_lock_seconds(&self, device_name: &str, channel: i32) -> i32 {
        let state = lock(&self.inner.state);
        state
            .timed_locks
            .get(&QtKey(device_name.to_string()))
            .and_then(|channels| channels.get(&channel))
            .map_or(0, |entry| entry.remaining(Instant::now()).max(0))
    }

    /// One tick of the timed locks: report the ones still running, unlock the
    /// ones that have run out.
    pub fn timed_lock_tick_update(&self) {
        let mut state = lock(&self.inner.state);
        let now = Instant::now();

        // Collect expired entries to process after iteration.
        let mut expired = Vec::new();
        for (key, channels) in state.timed_locks.iter() {
            for (channel, entry) in channels.iter() {
                let remaining = entry.remaining(now);
                if remaining <= 0 {
                    expired.push((key.0.clone(), *channel));
                } else {
                    self.inner.bus.publish(DeviceManagerEvent::TimedLockTick {
                        device_name: key.0.clone(),
                        channel: *channel,
                        remaining_secs: remaining,
                    });
                }
            }
        }

        // Unlock expired timed locks.
        for (device_name, channel) in expired {
            state.clear_timed_lock(&device_name, channel);
            state
                .locked_channels
                .entry(QtKey(device_name.clone()))
                .or_default()
                .remove(&channel);

            // Still locked if the channel is locked on every server.
            let locked = state.is_channel_locked(&device_name, channel);
            self.inner
                .bus
                .publish(DeviceManagerEvent::ChannelLockChanged {
                    device_name,
                    channel,
                    locked,
                });
        }
    }

    /// The original's one-second `QTimer`, for as long as `generation` is the
    /// running one.
    /// `None` when no timer could be started; otherwise the task's abort
    /// handle when it runs on the runtime (a thread stands in without one).
    fn spawn_ticker(&self, generation: u64) -> Option<Option<tokio::task::AbortHandle>> {
        let inner: Weak<Inner> = Arc::downgrade(&self.inner);
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            let spawned = std::thread::Builder::new()
                .name("timed-channel-locks".into())
                .spawn(move || {
                    let mut next = Instant::now() + TIMED_LOCK_TICK;
                    loop {
                        std::thread::sleep(next.saturating_duration_since(Instant::now()));
                        next += TIMED_LOCK_TICK;
                        let Some(inner) = inner.upgrade() else {
                            return;
                        };
                        {
                            let state = lock(&inner.state);
                            if !state.tick_active || state.tick_generation != generation {
                                return;
                            }
                        }
                        DeviceManager { inner }.timed_lock_tick_update();
                    }
                });
            if let Err(error) = spawned {
                tracing::warn!("Could not start the timed channel lock timer: {error}");
                return None;
            }
            return Some(None);
        };
        let task = runtime.spawn(async move {
            let mut ticks =
                tokio::time::interval_at(Instant::now() + TIMED_LOCK_TICK, TIMED_LOCK_TICK);
            // After the process was stopped or the machine slept, a QTimer
            // fires once and carries on from then; tokio's default would
            // fire every missed second at once.
            ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                ticks.tick().await;
                let Some(inner) = inner.upgrade() else {
                    return;
                };
                {
                    let state = lock(&inner.state);
                    if !state.tick_active || state.tick_generation != generation {
                        return;
                    }
                }
                DeviceManager { inner }.timed_lock_tick_update();
            }
        });
        Some(Some(task.abort_handle()))
    }
}

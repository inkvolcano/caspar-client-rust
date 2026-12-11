//! `Core/LibraryManager`: keeps the Library in step with what each server
//! says it has.
//!
//! The original is a `QObject` whose slots run on the GUI thread as signals
//! arrive. Here every slot is a method, and the manager is driven in one of
//! two ways: [`LibraryManager::run`] on a tokio task, or
//! [`LibraryManager::pump`] from a loop the caller already has. Either way
//! one thing happens at a time, as on the GUI thread.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Weak};
use std::task::{Context, Poll, Waker};

use tokio::sync::mpsc;
use tokio::time::Instant;

use crate::bus::Subscription;
use crate::device_manager::{DeviceManager, DeviceManagerEvent};
use crate::event_manager::EventManager;
use crate::events::{
    AutoRefreshLibraryEvent, DataChangedEvent, Event, MediaChangedEvent, RefreshLibraryEvent,
    StatusbarEvent, TemplateChangedEvent,
};
use crate::interfaces::{
    CasparData, CasparDevice, CasparMedia, CasparTemplate, CasparThumbnail, DeviceEvent,
    DeviceModel, LibraryModel, SharedDevice, Store, ThumbnailModel,
};
use crate::thumbnail_worker::ThumbnailWorker;
use qtcompat::to_int_or_zero as to_int;

/// The other managers the library works with: the original's
/// `EventManager::getInstance()`, `DeviceManager::getInstance()` and
/// `DatabaseManager::getInstance()`.
#[derive(Clone)]
pub struct Services {
    /// Events.
    pub events: Arc<EventManager>,
    /// Devices.
    pub devices: DeviceManager,
    /// Database.
    pub database: Arc<dyn Store>,
}

/// A server whose signals the library listens to.
struct Watched {
    device: Weak<dyn CasparDevice>,
    signals: Subscription<DeviceEvent>,
    /// Whether the last connection signal dealt with said the server is up.
    ///
    /// The original's slots and its socket share the GUI thread, so
    /// `isConnected()` never says "up" before `connectionStateChanged` has
    /// been dealt with. Here the connection runs on its own task and the
    /// state changes as soon as the socket is up, while the signal waits in
    /// the queue. A refresh that looked only at the state then asked for
    /// everything, and the signal asked again: the handshake went out twice
    /// (venue acceptance run, item 108). A refresh asks only servers whose
    /// "up" signal has been dealt with, as in the original.
    signalled_up: bool,
}

/// The original's repeating `QTimer refreshTimer`.
#[derive(Default)]
struct RefreshTimer {
    /// Milliseconds. A new `QTimer` has an interval of 0.
    interval: i32,
    /// When it next fires, if it is running.
    deadline: Option<Instant>,
}

impl RefreshTimer {
    fn is_active(&self) -> bool {
        self.deadline.is_some()
    }

    /// `QTimer::setInterval`: a running timer starts over with the new
    /// interval, even when it is the interval it already had.
    fn set_interval(&mut self, interval: i32) {
        self.interval = interval;
        if self.is_active() {
            self.start();
        }
    }

    fn start(&mut self) {
        // Qt refuses a negative interval and the timer stays stopped.
        self.deadline = u64::try_from(self.interval)
            .ok()
            .map(|millis| Instant::now() + std::time::Duration::from_millis(millis));
        if self.deadline.is_none() {
            tracing::warn!("Timers cannot have negative intervals");
        }
    }

    fn stop(&mut self) {
        self.deadline = None;
    }
}

/// When each of the manager's timers was last started.
///
/// Qt fires the timers that are due in the order of its timer list: by
/// deadline, and of two with the same deadline, the one started first (a
/// timer that is started again goes behind the others). A refresh due at the
/// moment a thumbnail worker is due runs after the worker when the worker
/// was started first, and the other way round. Starts are numbered as the
/// manager sees the deadlines change: after each input, timer and slot.
#[derive(Default)]
struct TimerOrder {
    next: u64,
    refresh: (Option<Instant>, u64),
    workers: Vec<(Option<Instant>, u64)>,
}

impl TimerOrder {
    fn number(&mut self) -> u64 {
        self.next += 1;
        self.next
    }

    /// Number every deadline that changed since the last look.
    fn observe(&mut self, refresh: Option<Instant>, workers: &[ThumbnailWorker]) {
        if self.refresh.0 != refresh {
            self.refresh = (refresh, self.number());
        }
        self.workers.truncate(workers.len());
        for (i, worker) in workers.iter().enumerate() {
            let deadline = worker.deadline();
            if i == self.workers.len() {
                let number = self.number();
                self.workers.push((deadline, number));
            } else if self.workers[i].0 != deadline {
                self.workers[i] = (deadline, self.number());
            }
        }
    }
}

/// A timer of the manager's.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Timer {
    SingleShot(u64),
    Refresh,
    Worker(u64),
}

/// One thing for the manager to deal with.
enum Input {
    Added(Watched),
    Device(Weak<dyn CasparDevice>, DeviceEvent),
    DeviceGone(Weak<dyn CasparDevice>),
    Event(Event),
    Manager(DeviceManagerEvent),
}

/// `LibraryManager`: keeps the Library in step with what each server says it has.
pub struct LibraryManager {
    services: Services,

    events: Subscription<Event>,
    manager_events: Subscription<DeviceManagerEvent>,
    added: mpsc::UnboundedReceiver<Watched>,
    watched: Vec<Watched>,

    refresh_timer: RefreshTimer,
    /// `QTimer::singleShot(delay, refresh)`: refreshes asked for and not yet
    /// done, each with when it was started (see [`TimerOrder`]).
    single_shots: Vec<(Instant, u64)>,
    thumbnail_workers: Vec<ThumbnailWorker>,
    /// When each timer was last started, for firing timers due at once in
    /// the order Qt's timer list holds them.
    order: TimerOrder,
    /// What [`run`](Self::run) woke up for, dealt with by the next pump in
    /// its turn.
    woken_by: Option<Input>,
}

impl Input {
    fn is_from_server(&self) -> bool {
        matches!(self, Input::Device(..) | Input::DeviceGone(_))
    }
}

impl LibraryManager {
    /// Build this before [`DeviceManager::initialize`], as the original does:
    /// a server added earlier is not listened to.
    pub fn new(services: Services) -> Self {
        let events = services.events.subscribe_where(|event| {
            matches!(
                event,
                Event::RefreshLibrary(_) | Event::AutoRefreshLibrary(_)
            )
        });
        let manager_events = services.devices.subscribe();

        // Subscribed to inside the hook, so nothing a new server says after
        // it is told to connect is missed.
        let (sender, added) = mpsc::unbounded_channel();
        services.devices.on_device_added(move |device| {
            let _ = sender.send(Watched {
                device: Arc::downgrade(device),
                signals: device.subscribe(),
                // Told to connect only after this hook, so not up yet.
                signalled_up: false,
            });
        });

        Self {
            services,
            events,
            manager_events,
            added,
            watched: Vec::new(),
            refresh_timer: RefreshTimer::default(),
            single_shots: Vec::new(),
            thumbnail_workers: Vec::new(),
            order: TimerOrder::default(),
            woken_by: None,
        }
    }

    /// Ask for a first refresh, and for automatic ones if Settings says so.
    pub fn initialize(&self) {
        let database = &self.services.database;
        self.services.events.fire(RefreshLibraryEvent::new(0));
        self.services.events.fire(AutoRefreshLibraryEvent::new(
            database.get_configuration_by_name("AutoRefreshLibrary") == "true",
            to_int(&database.get_configuration_by_name("RefreshLibraryInterval"))
                .wrapping_mul(1000),
        ));
    }

    /// The original's `uninitialize()`, which does nothing.
    pub fn uninitialize(&self) {}

    /// Thumbnail fetches under way.
    pub fn thumbnail_workers(&self) -> &[ThumbnailWorker] {
        &self.thumbnail_workers
    }

    /// Whether automatic refreshing is on.
    pub fn auto_refresh_active(&self) -> bool {
        self.refresh_timer.is_active()
    }

    /// The automatic refresh timer's interval in milliseconds, whether or
    /// not it runs (the original's `refreshTimer.interval()`).
    pub fn auto_refresh_interval(&self) -> i32 {
        self.refresh_timer.interval
    }

    /// When the automatic refresh next runs, if it is on.
    pub fn auto_refresh_deadline(&self) -> Option<Instant> {
        self.refresh_timer.deadline
    }

    // -- Driving ------------------------------------------------------------

    /// Run until the task is dropped or aborted.
    pub async fn run(mut self) {
        loop {
            self.pump();

            let deadline = self.next_deadline();
            let input = std::future::poll_fn(|cx| self.poll_input(cx, true));
            match deadline {
                Some(deadline) => {
                    tokio::select! {
                        biased;
                        input = input => self.woken_by = Some(input),
                        _ = tokio::time::sleep_until(deadline) => {
                            // An interval of 0 is always due. Let everything
                            // else on this thread have its turn.
                            tokio::task::yield_now().await;
                        }
                    }
                }
                None => self.woken_by = Some(input.await),
            }
        }
    }

    /// Deal with the client's own events, then with every timer that is
    /// due, then with what servers said and whatever else came in. Returns
    /// whether there was anything to do. Call it again by
    /// [`next_deadline`](Self::next_deadline) at the latest.
    ///
    /// Servers come last because their sockets run on their own tasks: what a
    /// server said may have arrived before the refresh the client asked for
    /// earlier. In the original the socket is read on the GUI thread, behind
    /// the refresh already queued there (`LibraryManager::initialize`'s
    /// `singleShot(0)` runs before any server can be up).
    pub fn pump(&mut self) -> bool {
        let mut worked = self.drain_inputs(false);
        worked |= self.fire_due_timers();
        worked |= self.drain_inputs(true);
        worked
    }

    /// When a timer is next due, if any is running.
    pub fn next_deadline(&self) -> Option<Instant> {
        self.refresh_timer
            .deadline
            .into_iter()
            .chain(self.single_shots.iter().map(|(at, _)| *at))
            .chain(
                self.thumbnail_workers
                    .iter()
                    .filter_map(ThumbnailWorker::deadline),
            )
            .min()
    }

    fn drain_inputs(&mut self, from_servers: bool) -> bool {
        let mut cx = Context::from_waker(Waker::noop());
        let mut worked = false;
        while let Poll::Ready(input) = self.poll_input(&mut cx, from_servers) {
            self.handle(input);
            self.observe_timers();
            worked = true;
        }
        worked
    }

    fn observe_timers(&mut self) {
        self.order
            .observe(self.refresh_timer.deadline, &self.thumbnail_workers);
    }

    /// New servers first, so they are listened to before anything else is
    /// looked at; then the client's own events; then, if `from_servers`,
    /// what servers said.
    fn poll_input(&mut self, cx: &mut Context<'_>, from_servers: bool) -> Poll<Input> {
        if let Some(input) = self.woken_by.take() {
            if from_servers || !input.is_from_server() {
                return Poll::Ready(input);
            }
            self.woken_by = Some(input);
        }
        if let Poll::Ready(Some(watched)) = self.added.poll_recv(cx) {
            return Poll::Ready(Input::Added(watched));
        }
        if let Poll::Ready(Some(event)) = self.events.poll_recv(cx) {
            return Poll::Ready(Input::Event(event));
        }
        if let Poll::Ready(Some(event)) = self.manager_events.poll_recv(cx) {
            return Poll::Ready(Input::Manager(event));
        }
        if !from_servers {
            return Poll::Pending;
        }
        for watched in self.watched.iter_mut() {
            match watched.signals.poll_recv(cx) {
                Poll::Ready(Some(event)) => {
                    return Poll::Ready(Input::Device(watched.device.clone(), event))
                }
                Poll::Ready(None) => return Poll::Ready(Input::DeviceGone(watched.device.clone())),
                Poll::Pending => {}
            }
        }
        Poll::Pending
    }

    /// Where a server is in the list of those listened to, if it still is.
    fn watched_index(&self, device: &Weak<dyn CasparDevice>) -> Option<usize> {
        self.watched
            .iter()
            .position(|watched| Weak::ptr_eq(&watched.device, device))
    }

    fn handle(&mut self, input: Input) {
        match input {
            Input::Added(watched) => self.watched.push(watched),
            Input::Device(server, event) => {
                // No longer listened to: the server was removed.
                let Some(index) = self.watched_index(&server) else {
                    return;
                };
                match server.upgrade() {
                    Some(device) => {
                        if let DeviceEvent::ConnectionStateChanged { connected } = event {
                            self.watched[index].signalled_up = connected;
                        }
                        self.device_event(&device, &event);
                    }
                    // The server was removed: its connections went with it.
                    None => drop(self.watched.remove(index)),
                }
            }
            Input::DeviceGone(server) => {
                if let Some(index) = self.watched_index(&server) {
                    drop(self.watched.remove(index));
                }
            }
            Input::Event(Event::RefreshLibrary(event)) => self.refresh_library(&event),
            Input::Event(Event::AutoRefreshLibrary(event)) => self.auto_refresh_library(&event),
            Input::Event(_) => {}
            Input::Manager(DeviceManagerEvent::DeviceRemoved) => {
                // The original's connections end when the removed server is
                // destroyed. Here something else may still hold it, so it is
                // let go of by hand.
                let devices = &self.services.devices;
                self.watched.retain(|watched| {
                    watched
                        .device
                        .upgrade()
                        .is_some_and(|device| devices.holds(&device))
                });
                self.device_removed();
            }
            Input::Manager(_) => {}
        }
    }

    /// Fire each timer that is due, once, in the order Qt's timer list holds
    /// them (by deadline, then by when each was started; see
    /// [`TimerOrder`]). A timer that a fired one stops (a refresh clears the
    /// thumbnail workers) does not fire.
    fn fire_due_timers(&mut self) -> bool {
        let now = Instant::now();
        self.observe_timers();
        let mut fired: Vec<Timer> = Vec::new();

        loop {
            let mut due: Vec<(Instant, u64, Timer)> = Vec::new();
            for (at, number) in &self.single_shots {
                due.push((*at, *number, Timer::SingleShot(*number)));
            }
            if let Some(at) = self.refresh_timer.deadline {
                due.push((at, self.order.refresh.1, Timer::Refresh));
            }
            for (worker, (_, number)) in self.thumbnail_workers.iter().zip(&self.order.workers) {
                if let Some(at) = worker.deadline() {
                    due.push((at, *number, Timer::Worker(*number)));
                }
            }
            let Some(&(_, _, timer)) = due
                .iter()
                .filter(|(at, _, timer)| *at <= now && !fired.contains(timer))
                .min_by_key(|(at, number, _)| (*at, *number))
            else {
                break;
            };
            fired.push(timer);

            match timer {
                Timer::SingleShot(number) => {
                    self.single_shots.retain(|(_, n)| *n != number);
                    self.refresh();
                }
                Timer::Refresh => {
                    self.refresh_timer.start();
                    // Started again: behind every timer started before now.
                    self.order.refresh = (self.refresh_timer.deadline, self.order.number());
                    self.refresh();
                }
                Timer::Worker(number) => {
                    if let Some(i) = self.order.workers.iter().position(|(_, n)| *n == number) {
                        self.thumbnail_workers[i].process(&self.services);
                    }
                }
            }
            self.observe_timers();
        }

        !fired.is_empty()
    }

    // -- The original's slots -------------------------------------------------

    /// Refresh after the event's delay.
    pub fn refresh_library(&mut self, event: &RefreshLibraryEvent) {
        let delay = u64::try_from(event.delay).unwrap_or(0);
        let number = self.order.number();
        self.single_shots.push((
            Instant::now() + std::time::Duration::from_millis(delay),
            number,
        ));
    }

    /// Turn automatic refreshing on or off, or change how often it runs.
    pub fn auto_refresh_library(&mut self, event: &AutoRefreshLibraryEvent) {
        if self.refresh_timer.interval != event.interval {
            self.refresh_timer.set_interval(event.interval);
        }

        if self.refresh_timer.is_active() != event.auto_refresh {
            if event.auto_refresh {
                self.refresh_timer.start();
            } else {
                self.refresh_timer.stop();
            }
        }
    }

    /// Follow Settings' list of servers, then ask every connected server for
    /// everything it has.
    pub fn refresh(&mut self) {
        // Clear out all thumbnail workers.
        self.thumbnail_workers.clear();

        self.services.devices.refresh();
        // Servers that refresh just added: listened to from here on.
        while let Ok(watched) = self.added.try_recv() {
            self.watched.push(watched);
        }

        if self.services.devices.device_count() == 0 {
            return;
        }

        self.services
            .events
            .fire(StatusbarEvent::new("Refreshing library..."));

        // Only refresh library for all devices.
        for model in self.services.devices.device_models() {
            if model.shadow == "Yes" {
                continue;
            }

            if let Some(device) = self.services.devices.device_by_name(&model.name) {
                if device.is_connected() && self.signalled_up(&device) {
                    refresh_everything(device.as_ref());
                }
            }
        }

        self.refresh_timer.set_interval(
            to_int(
                &self
                    .services
                    .database
                    .get_configuration_by_name("RefreshLibraryInterval"),
            )
            .wrapping_mul(1000),
        );
    }

    /// Whether the library has dealt with the server's "up" signal. A server
    /// the library does not listen to has no signal waiting, so its state is
    /// taken as it is.
    fn signalled_up(&self, device: &SharedDevice) -> bool {
        self.watched
            .iter()
            .find(|watched| std::ptr::addr_eq(watched.device.as_ptr(), Arc::as_ptr(device)))
            .is_none_or(|watched| watched.signalled_up)
    }

    /// A server was removed: every tree of the Library is rebuilt.
    pub fn device_removed(&mut self) {
        self.services.events.fire(MediaChangedEvent::default());
        self.services.events.fire(TemplateChangedEvent::default());
        self.services.events.fire(DataChangedEvent::default());
    }

    /// One of a server's signals, to the slot the original connects it to.
    pub fn device_event(&mut self, device: &SharedDevice, event: &DeviceEvent) {
        match event {
            DeviceEvent::VersionChanged(version) => self.version_changed(version, device),
            DeviceEvent::InfoChanged(info) => self.info_changed(info, device),
            // A "down" signal for a server that is already up again leaves it
            // to the "up" signal behind it, so that is asked once.
            DeviceEvent::ConnectionStateChanged { connected: true } => {
                self.connection_state_changed(device)
            }
            DeviceEvent::ConnectionStateChanged { connected: false } => {}
            DeviceEvent::MediaChanged(items) => self.media_changed(items, device),
            DeviceEvent::TemplateChanged(items) => self.template_changed(items, device),
            DeviceEvent::DataChanged(items) => self.data_changed(items, device),
            DeviceEvent::ThumbnailChanged(items) => self.thumbnail_changed(items, device),
            DeviceEvent::ThumbnailRetrieveChanged(data) => {
                for worker in self.thumbnail_workers.iter_mut() {
                    if worker.is_listening_to(device) {
                        worker.thumbnail_retrieve_changed(data, device, &self.services);
                    }
                }
            }
            // `CasparDevice::readMessage`'s log line. The original writes it
            // on the GUI thread just before the slots above run for the same
            // reply; written here, in the same order as those slots, the log
            // shows each reply followed by what the Library made of it, as
            // the original's does. Every server is watched here.
            DeviceEvent::Received(line) => {
                caspar_amcp::notify::log_received(&device.address(), device.port(), line)
            }
            // Signals the library has no slot for.
            DeviceEvent::InfoSystemChanged(_)
            | DeviceEvent::ResponseChanged(_)
            | DeviceEvent::CommandFailed { .. } => {}
        }
    }

    /// `versionChanged`: stores the version `device` reported.
    pub fn version_changed(&mut self, version: &str, device: &SharedDevice) {
        self.services
            .database
            .update_device_version(&DeviceModel::new(
                0,
                "",
                device.address(),
                0,
                "",
                "",
                "",
                version,
                "",
                0,
                "",
                0,
                0,
            ));
    }

    /// `INFO`: how many channels the server has and the video format of each.
    pub fn info_changed(&mut self, info: &[String], device: &SharedDevice) {
        // The format is the second word of a line. The original indexes it
        // without looking; a line of one word is skipped here instead (see
        // PORTING.md, "Deliberate differences").
        let channel_formats: Vec<&str> = info
            .iter()
            .filter_map(|channel_info| channel_info.split(' ').nth(1))
            .collect();

        let address = device.address();
        let database = &self.services.database;
        database.update_device_channels(&DeviceModel::new(
            0,
            "",
            &address,
            0,
            "",
            "",
            "",
            "",
            "",
            i32::try_from(info.len()).unwrap_or(i32::MAX),
            "",
            0,
            0,
        ));
        database.update_device_channel_formats(&DeviceModel::new(
            0,
            "",
            &address,
            0,
            "",
            "",
            "",
            "",
            "",
            0,
            channel_formats.join(","),
            0,
            0,
        ));
    }

    /// `connectionStateChanged`: refreshes the Library when `device` connects.
    pub fn connection_state_changed(&mut self, device: &SharedDevice) {
        // Only refresh library for current device.
        if device.is_connected() {
            let model = self
                .services
                .devices
                .device_model_by_address(&device.address());
            if model.is_none_or(|model| model.shadow == "Yes") {
                return;
            }

            refresh_everything(device.as_ref());
        }
    }

    /// `CLS`: bring the stored media list in step with the server's.
    pub fn media_changed(&mut self, media_items: &[CasparMedia], device: &SharedDevice) {
        let started = Instant::now();
        let address = device.address();
        let database = &self.services.database;

        let library_models = database.get_library_media_by_device_address(&address);

        // Looked up by name rather than compared pairwise. These were nested
        // loops over the server's list and the library, with a copy of the
        // server item per inner step: 14.3 seconds for a 10,000-clip server on
        // the GUI thread, on every refresh, against 4 ms like this - same
        // deletes, inserts and detail rows, same order (measured). The first
        // library row of a name is the one the detail pass used, so that is
        // the one kept.
        let server_names: HashSet<&str> =
            media_items.iter().map(|item| item.name.as_str()).collect();

        let mut first_library_row: HashMap<&str, usize> =
            HashMap::with_capacity(library_models.len());
        for (row, library_model) in library_models.iter().enumerate() {
            first_library_row
                .entry(library_model.name.as_str())
                .or_insert(row);
        }

        // Find library items to delete.
        let delete_models: Vec<LibraryModel> = library_models
            .iter()
            .filter(|library_model| !server_names.contains(library_model.name.as_str()))
            .cloned()
            .collect();

        // Find library items to insert.
        let insert_models: Vec<LibraryModel> = media_items
            .iter()
            .filter(|item| !first_library_row.contains_key(item.name.as_str()))
            .map(|item| {
                LibraryModel::new(0, &item.name, &item.name, "", &item.kind, 0, "")
                    // No length in the listing: the C++ held a null QString,
                    // which is stored as NULL.
                    .with_timecode((!item.timecode.is_empty()).then(|| item.timecode.clone()))
                    .with_details(item.size, timestamp_of(item))
            })
            .collect();

        // Rows that already existed keep whatever they were stored with, and
        // before the server's size and date were kept that was nothing.
        // Without this, an upgraded client would sort by size and date
        // perfectly and have neither for anything already in its library -
        // which looks exactly like a broken sort.
        let mut detail_models = Vec::new();
        for item in media_items {
            if item.size < 0 && item.timestamp.is_empty() {
                continue;
            }

            let Some(&row) = first_library_row.get(item.name.as_str()) else {
                continue;
            };
            let library_model = &library_models[row];

            // Only when something is actually missing or has changed, so the
            // ordinary refresh where nothing moved writes nothing at all.
            // A null QString equals an empty one.
            if library_model.size != item.size
                || library_model.timestamp.as_deref().unwrap_or("") != item.timestamp
            {
                detail_models.push(
                    LibraryModel::new(
                        library_model.id,
                        &item.name,
                        &item.name,
                        "",
                        &item.kind,
                        0,
                        &item.timecode,
                    )
                    .with_details(item.size, timestamp_of(item)),
                );
            }
        }

        if !detail_models.is_empty() {
            database.update_library_media_details(&address, &detail_models);
        }

        if !delete_models.is_empty() || !insert_models.is_empty() || !detail_models.is_empty() {
            if !delete_models.is_empty() || !insert_models.is_empty() {
                database.update_library_media(&address, &delete_models, &insert_models);
            }

            self.services.events.fire(MediaChangedEvent::default());
        }

        tracing::debug!(
            "LibraryManager::mediaChanged {} msec",
            started.elapsed().as_millis()
        );
    }

    /// `TLS`: bring the stored template list in step with the server's.
    pub fn template_changed(&mut self, template_items: &[CasparTemplate], device: &SharedDevice) {
        let started = Instant::now();
        let address = device.address();
        let database = &self.services.database;

        let library_models = database.get_library_template_by_device_address(&address);
        let (delete_models, insert_models) = name_changes(
            &library_models,
            template_items.iter().map(|item| item.name.as_str()),
            "TEMPLATE",
        );

        if !delete_models.is_empty() || !insert_models.is_empty() {
            database.update_library_template(&address, &delete_models, &insert_models);
            self.services.events.fire(TemplateChangedEvent::default());
        }

        tracing::debug!(
            "LibraryManager::templateChanged {} msec",
            started.elapsed().as_millis()
        );
    }

    /// `DATA LIST`: bring the stored data list in step with the server's.
    pub fn data_changed(&mut self, data_items: &[CasparData], device: &SharedDevice) {
        let started = Instant::now();
        let address = device.address();
        let database = &self.services.database;

        let library_models = database.get_library_data_by_device_address(&address);
        let (delete_models, insert_models) = name_changes(
            &library_models,
            data_items.iter().map(|item| item.name.as_str()),
            "DATA",
        );

        if !delete_models.is_empty() || !insert_models.is_empty() {
            database.update_library_data(&address, &delete_models, &insert_models);
            self.services.events.fire(DataChangedEvent::default());
        }

        tracing::debug!(
            "LibraryManager::dataChanged {} msec",
            started.elapsed().as_millis()
        );
    }

    /// `THUMBNAIL LIST`: fetch the thumbnails that are new or have changed.
    pub fn thumbnail_changed(
        &mut self,
        thumbnail_items: &[CasparThumbnail],
        device: &SharedDevice,
    ) {
        let address = device.address();
        let database = &self.services.database;
        // difference: core/thumbnail-list-compared-without-pictures
        // Only name, timestamp and size are compared. The original reads every
        // stored picture of the server for that, on every THUMBNAIL LIST
        // answer: with 50,000 clips, gigabytes each refresh.
        let thumbnail_models = database.get_thumbnail_keys_by_device_address(&address);

        // Find thumbnail items to process: one whose name, timestamp and size
        // are not all stored already. A set of the three joined by a
        // separator no name holds, rather than comparing every server
        // thumbnail with every stored one.
        const SEPARATOR: char = '\u{1F}';
        let key = |name: &str, timestamp: &str, size: &str| {
            format!("{name}{SEPARATOR}{timestamp}{SEPARATOR}{size}")
        };
        let stored: HashSet<String> = thumbnail_models
            .iter()
            .map(|model| key(&model.name, &model.timestamp, &model.size))
            .collect();

        let process_models: Vec<ThumbnailModel> = thumbnail_items
            .iter()
            .filter(|item| !stored.contains(&key(&item.name, &item.timestamp, &item.size)))
            .map(|item| {
                ThumbnailModel::new(0, "", &item.timestamp, &item.size, &item.name, &address)
            })
            .collect();

        // Nothing new to fetch is nothing to do. A worker started with an
        // empty list still fired MediaChangedEvent two seconds later, and
        // every Library tree was cleared and rebuilt - losing its selection -
        // after every refresh of every connected server, for thumbnails that
        // had not changed.
        if process_models.is_empty() {
            return;
        }

        let store_thumbnails_in_database =
            database.get_configuration_by_name("StoreThumbnailsInDatabase") == "true";
        if store_thumbnails_in_database {
            // difference: core/one-thumbnail-worker-per-server
            // A second list from a server whose worker is still fetching (its
            // connection came back up between refreshes) goes into that
            // worker rather than a second one. Two workers on one server ask
            // for the same thumbnails twice, and both take each answer as
            // theirs, storing one picture under two names.
            if let Some(worker) = self
                .thumbnail_workers
                .iter_mut()
                .find(|worker| worker.address() == address)
            {
                worker.merge(process_models);
                return;
            }
            let mut thumbnail_worker = ThumbnailWorker::new(process_models);
            thumbnail_worker.start();

            self.thumbnail_workers.push(thumbnail_worker);
        }
    }
}

/// The timestamp a library row is stored with. The original stores a null
/// string (SQL NULL) for a listing that gave no date; `CasparMedia` has an
/// empty one for that.
fn timestamp_of(item: &CasparMedia) -> Option<String> {
    (!item.timestamp.is_empty()).then(|| item.timestamp.clone())
}

/// Everything the library asks of a server, in the original's order.
fn refresh_everything(device: &dyn CasparDevice) {
    device.refresh_server_version();
    device.refresh_channels();
    device.refresh_media();
    device.refresh_template();
    device.refresh_data();
    device.refresh_thumbnail();
}

/// What to delete from and insert into a stored list of names so that it
/// matches the server's: the body shared by templates and stored data.
fn name_changes<'a>(
    library_models: &[LibraryModel],
    server_items: impl Iterator<Item = &'a str> + Clone,
    kind: &str,
) -> (Vec<LibraryModel>, Vec<LibraryModel>) {
    // By name, as for media.
    let server_names: HashSet<&str> = server_items.clone().collect();
    let library_names: HashSet<&str> = library_models
        .iter()
        .map(|model| model.name.as_str())
        .collect();

    // Find library items to delete.
    let delete_models = library_models
        .iter()
        .filter(|model| !server_names.contains(model.name.as_str()))
        .cloned()
        .collect();

    // Find library items to insert.
    let insert_models = server_items
        .filter(|name| !library_names.contains(name))
        .map(|name| LibraryModel::new(0, name, name, "", kind, 0, ""))
        .collect();

    (delete_models, insert_models)
}

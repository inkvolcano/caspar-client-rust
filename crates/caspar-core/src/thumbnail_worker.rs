//! `Core/ThumbnailWorker`: fetches the thumbnails a refresh found missing,
//! one at a time.
//!
//! The original is a `QObject` with a single-shot `QTimer` and a slot on the
//! server's `thumbnailRetrieveChanged`. Here it is the same state with the
//! timer as a deadline: whoever owns the worker (the
//! [`LibraryManager`](crate::library_manager::LibraryManager)) calls
//! [`process`](ThumbnailWorker::process) when the deadline passes and
//! [`thumbnail_retrieve_changed`](ThumbnailWorker::thumbnail_retrieve_changed)
//! when a server the worker is listening to answers.

use std::collections::VecDeque;
use std::sync::{Arc, Weak};
use std::time::Duration;

use tokio::time::Instant;

use crate::events::{MediaChangedEvent, StatusbarEvent};
use crate::interfaces::{CasparDevice, SharedDevice, ThumbnailModel};
use crate::library_manager::Services;

// Paced by the server's answers rather than by a fixed clock. One thumbnail
// every two seconds, answered or not, meant a thousand new clips took more
// than half an hour to get their pictures in the Library. The next request
// now goes out a quarter of a second after an answer; a request that is not
// answered is given up on after two seconds, as long as a request ever got
// before, so no case is slower than it was.
/// Gap after answer.
pub const GAP_AFTER_ANSWER: Duration = Duration::from_millis(250);
/// Wait for answer.
pub const WAIT_FOR_ANSWER: Duration = Duration::from_millis(2000);

/// `ThumbnailWorker`: fetches the thumbnails a refresh found missing, one at a time.
pub struct ThumbnailWorker {
    /// The single-shot timer: when it next fires, if it is running.
    deadline: Option<Instant>,

    current_name: String,
    current_timestamp: String,
    current_size: String,
    current_address: String,

    thumbnail_models: VecDeque<ThumbnailModel>,
    /// The server the thumbnails are fetched from (every entry's address).
    address: String,

    /// Whether `current_name` was asked for and its wait is still running.
    /// Cleared on the answer and when the wait runs out, so a request lost
    /// with its connection is not counted as in flight for ever.
    awaiting: bool,

    /// The servers whose answer this worker is connected to. A server is
    /// added when a thumbnail is asked of it and taken off when it answers.
    listening: Vec<Weak<dyn CasparDevice>>,
}

impl ThumbnailWorker {
    /// Creates a `ThumbnailWorker` from the given parts.
    pub fn new(thumbnail_models: Vec<ThumbnailModel>) -> Self {
        let address = thumbnail_models
            .first()
            .map(|model| model.address.clone())
            .unwrap_or_default();
        Self {
            address,
            deadline: None,
            current_name: String::new(),
            current_timestamp: String::new(),
            current_size: String::new(),
            current_address: String::new(),
            thumbnail_models: thumbnail_models.into(),
            listening: Vec::new(),
            awaiting: false,
        }
    }

    /// Starts fetching: sets the deadline for the first request.
    pub fn start(&mut self) {
        // The first request waits as long as it always did, so a refresh that
        // has just asked the server for its lists is not answered with a burst
        // straight away.
        self.deadline = Some(Instant::now() + WAIT_FOR_ANSWER);
    }

    /// When [`process`](Self::process) is next due; `None` when the worker
    /// has stopped.
    pub fn deadline(&self) -> Option<Instant> {
        self.deadline
    }

    /// Thumbnails not asked for yet.
    pub fn remaining(&self) -> usize {
        self.thumbnail_models.len()
    }

    /// The server the thumbnails are fetched from.
    pub fn address(&self) -> &str {
        &self.address
    }

    /// Whether a request is out, its answer not in yet and its wait not
    /// run out.
    pub fn waiting_for_answer(&self) -> bool {
        self.awaiting
    }

    /// A newer list of the same server's missing thumbnails: the ones not
    /// already queued, and not the one whose answer is awaited, are queued
    /// behind the rest. A name that is already queued or awaited takes the
    /// newer list's timestamp and size, so the picture is stored under the
    /// file it was taken from. A worker that had stopped (finished, or its
    /// server was down) starts again, waiting as long as a new worker would.
    pub fn merge(&mut self, thumbnail_models: Vec<ThumbnailModel>) {
        let mut queued: std::collections::HashMap<String, usize> = self
            .thumbnail_models
            .iter()
            .enumerate()
            .map(|(index, model)| (model.name.clone(), index))
            .collect();
        for model in thumbnail_models {
            if self.waiting_for_answer() && model.name == self.current_name {
                self.current_timestamp = model.timestamp;
                self.current_size = model.size;
            } else if let Some(&index) = queued.get(&model.name) {
                let entry = &mut self.thumbnail_models[index];
                entry.timestamp = model.timestamp;
                entry.size = model.size;
            } else {
                queued.insert(model.name.clone(), self.thumbnail_models.len());
                self.thumbnail_models.push_back(model);
            }
        }
        if self.deadline.is_none() && !self.thumbnail_models.is_empty() {
            self.start();
        }
    }

    /// Whether an answer from `device` is for this worker.
    pub fn is_listening_to(&self, device: &SharedDevice) -> bool {
        self.listening
            .iter()
            .any(|known| std::ptr::addr_eq(known.as_ptr(), Arc::as_ptr(device)))
    }

    /// The timer fired: ask for the next thumbnail.
    pub fn process(&mut self, services: &Services) {
        // Single shot: not running again until something below starts it.
        self.deadline = None;
        // A request still unanswered here has had its two seconds.
        self.awaiting = false;

        let Some(next) = self.thumbnail_models.front() else {
            services.events.fire(MediaChangedEvent::default());
            return;
        };

        self.current_name = next.name.clone();
        self.current_address = next.address.clone();
        self.current_timestamp = next.timestamp.clone();
        self.current_size = next.size.clone();

        let device = services
            .devices
            .device_model_by_address(&self.current_address)
            .filter(|model| model.shadow != "Yes")
            // A model with no connection cannot happen while the two maps are
            // kept together; the original would dereference null. Treated as
            // a server that is gone.
            .and_then(|model| services.devices.device_by_name(&model.name));
        let Some(device) = device else {
            // Dropped, not retried. Returning with the entry still at the head
            // meant the same entry was looked at again every two seconds for
            // as long as the client ran - the timer never stopped for a
            // removed or shadow server.
            self.thumbnail_models.pop_front();
            self.deadline = Some(Instant::now() + GAP_AFTER_ANSWER);
            return;
        };

        if !device.is_connected() {
            services.events.fire(MediaChangedEvent::default());
            return;
        }

        services.events.fire(StatusbarEvent::new(format!(
            "Retrieving thumbnail {}...",
            self.current_name
        )));
        tracing::debug!("Retrieving thumbnail {}", self.current_name);

        // Once. This ran on every tick, and a reply slower than two seconds
        // found a second connection added before the first was removed, so it
        // was stored twice.
        if !self.is_listening_to(&device) {
            self.listening.push(Arc::downgrade(&device));
        }
        device.retrieve_thumbnail(&self.current_name);
        self.awaiting = true;

        self.thumbnail_models.pop_front();

        // Given up on if no answer comes; an answer brings the next request
        // forward.
        self.deadline = Some(Instant::now() + WAIT_FOR_ANSWER);
    }

    /// A server this worker is listening to sent a thumbnail.
    ///
    /// It is stored under the name asked for last. An answer that comes after
    /// its two seconds are up, when the next thumbnail has already been asked
    /// for, is therefore stored under that next name, and the next answer is
    /// not listened for. The original does the same; the wrong picture is put
    /// right by the next refresh that finds the file changed.
    pub fn thumbnail_retrieve_changed(
        &mut self,
        data: &str,
        device: &SharedDevice,
        services: &Services,
    ) {
        self.listening
            .retain(|known| !std::ptr::addr_eq(known.as_ptr(), Arc::as_ptr(device)));
        self.awaiting = false;
        services.database.update_thumbnail(&ThumbnailModel::new(
            0,
            data,
            &self.current_timestamp,
            &self.current_size,
            &self.current_name,
            &self.current_address,
        ));

        // Answered: the next one shortly, rather than when the two seconds
        // are up.
        if self.deadline.is_some() {
            self.deadline = Some(Instant::now() + GAP_AFTER_ANSWER);
        }
    }
}

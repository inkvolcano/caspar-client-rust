//! A [`Player`] on a real clock, writing to real servers.
//!
//! The original runs all of this on the GUI thread: a key press calls the
//! item, the item calls its devices, and `QTimer`s (precise ones,
//! `Utils::DEFAULT_TIMER_TYPE`) call back into the items later. Here the
//! player sits behind a mutex. Whoever has the operator's key press calls
//! [`OnAir::execute`]; a tokio task sleeps until the next timer of any item
//! is due and runs it. Commands are written to the servers while the mutex
//! is held, so they reach each connection in the order they were decided.

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use caspar_rundown::{ActionSource, Host, ItemId, PlayoutType, Rundown};
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use tokio::sync::Notify;
use tokio::time::Instant;

use crate::core::CoreEnv;
use crate::env::Env;
use crate::osc::MovieOscMessage;
use crate::player::{Event, Player, PlayoutSource};

/// The servers: what an item reads about them, and the way to write to one.
pub trait Servers: Env + Send + Sync {
    /// `CasparDevice::writeMessage` on the server of that name.
    fn send(&self, device: &str, command: &str);
}

impl Servers for CoreEnv {
    fn send(&self, device: &str, command: &str) {
        CoreEnv::send(self, device, command);
    }
}

/// Everything the rundown reported, commands included, in order. The
/// commands have already been written when they arrive here.
pub type OnAirEvents = UnboundedReceiver<Event>;

struct Shared<C> {
    player: Mutex<Player<C>>,
    servers: Arc<dyn Servers>,
    host: Arc<dyn Host + Send + Sync>,
    started: Instant,
    wake: Notify,
    events: UnboundedSender<Event>,
}

impl<C: PlayoutSource> Shared<C> {
    fn now_ms(&self) -> u64 {
        self.started.elapsed().as_millis() as u64
    }

    fn lock(&self) -> MutexGuard<'_, Player<C>> {
        // A panic in an item leaves the tree and the timers as they were
        // before the call that panicked; carry on rather than stop playout.
        self.player
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Writes the commands and passes everything on. Called with the player
    /// locked.
    fn deliver(&self, events: Vec<Event>) {
        for event in events {
            if let Event::Send { device, command } = &event {
                // One server's write failing must not keep the commands
                // after it from the other servers.
                let wrote = caspar_log::crash::catch("the on-air engine's server write", || {
                    self.servers.send(device, command)
                });
                if let Err(caught) = wrote {
                    let _ = self.events.send(Event::Fault {
                        item: None,
                        message: caught.to_string(),
                    });
                    continue;
                }
            }
            let _ = self.events.send(event);
        }
    }
}

/// One rundown, playing. Dropping it stops its timers.
pub struct OnAir<C> {
    shared: Arc<Shared<C>>,
    task: tokio::task::JoinHandle<()>,
}

impl<C> Drop for OnAir<C> {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl<C> OnAir<C>
where
    C: PlayoutSource + Send + 'static,
    Player<C>: Send,
{
    /// Starts the timer task. Must be called inside a tokio runtime.
    pub fn spawn(
        rundown: Rundown<C>,
        servers: Arc<dyn Servers>,
        host: Arc<dyn Host + Send + Sync>,
    ) -> (Self, OnAirEvents) {
        let (events, receiver) = mpsc::unbounded_channel();
        let shared = Arc::new(Shared {
            player: Mutex::new(Player::new(rundown)),
            servers,
            host,
            started: Instant::now(),
            wake: Notify::new(),
            events,
        });
        let task = tokio::spawn(run(shared.clone()));
        (OnAir { shared, task }, receiver)
    }

    /// `RundownTreeWidget::executeCommand`: a playout action on `item`, or
    /// on the current row.
    pub fn execute(
        &self,
        playout: PlayoutType,
        source: ActionSource,
        item: Option<ItemId>,
        preview_active: bool,
    ) {
        self.act(|player, host, env, now| {
            player.execute(host, env, now, playout, source, item, preview_active)
        });
    }

    /// One OSC value for a movie row.
    pub fn movie_osc(&self, item: ItemId, message: MovieOscMessage) {
        self.act(|player, host, env, now| player.movie_osc(host, env, now, item, message));
    }

    /// Reads the rundown.
    pub fn read<R>(&self, read: impl FnOnce(&Rundown<C>) -> R) -> R {
        read(self.shared.lock().rundown())
    }

    /// Edits the rundown, then acts on what the edit made it report.
    pub fn edit<R>(&self, edit: impl FnOnce(&mut Rundown<C>) -> R) -> R {
        let mut result = None;
        self.act(|player, host, env, now| {
            result = Some(edit(player.rundown_mut()));
            player.settle(host, env, now)
        });
        result.expect("act runs its closure")
    }

    /// Anything else on the player: `act` gets the player, the host, the
    /// servers and the time, and returns the events to deliver.
    pub fn act(&self, act: impl FnOnce(&mut Player<C>, &dyn Host, &dyn Env, u64) -> Vec<Event>) {
        let shared = &self.shared;
        let mut player = shared.lock();
        let events = act(
            &mut player,
            shared.host.as_ref(),
            shared.servers.as_ref(),
            shared.now_ms(),
        );
        shared.deliver(events);
        drop(player);
        // The next deadline may have moved.
        shared.wake.notify_one();
    }

    /// Milliseconds since this rundown started playing: the clock its
    /// timers run on.
    pub fn now_ms(&self) -> u64 {
        self.shared.now_ms()
    }
}

async fn run<C: PlayoutSource>(shared: Arc<Shared<C>>) {
    loop {
        let deadline = shared.lock().next_deadline();
        match deadline {
            Some(due_ms) => {
                tokio::select! {
                    _ = tokio::time::sleep_until(shared.started + Duration::from_millis(due_ms)) => {}
                    _ = shared.wake.notified() => continue,
                }
            }
            None => {
                shared.wake.notified().await;
                continue;
            }
        }
        // The last line of defence: whatever panics in a pass, the task
        // goes on to the next deadline instead of ending and taking every
        // timer of the rundown with it. Each timer and each output is
        // already caught on its own (`Engine::poll_with`, `Player::handle`);
        // this catches the rest. A timer is out of the queue before it runs,
        // so the next pass does not run the same one again.
        let pass = caspar_log::crash::catch("the on-air timers", || {
            let mut player = shared.lock();
            let now = shared.now_ms();
            let events = player.poll(shared.host.as_ref(), shared.servers.as_ref(), now);
            shared.deliver(events);
        });
        if let Err(caught) = pass {
            let _ = shared.events.send(Event::Fault {
                item: None,
                message: caught.to_string(),
            });
        }
    }
}

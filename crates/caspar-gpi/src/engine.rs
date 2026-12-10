//! The serial device's state machine, with no I/O and no clock of its own.
//!
//! Ported from `serial_port_device::impl`, `writer`, `gpo_trigger_impl` and
//! `gpo_switch_impl` in `src/Gpi/gpio-client.cpp`. The original runs all of
//! them on one boost::asio `io_context` thread; here the same steps are
//! methods on [`Engine`], which is told the time and what the port did and
//! answers with [`Action`]s for the driver (`serial.rs`) to carry out. That
//! keeps the timing rules testable to the millisecond without a serial port.
//!
//! Timing, as in the original:
//! - the port is opened at once; a failed open is retried after 300 ms,
//!   doubling to at most 5 s, back to 300 ms once a box answers;
//! - `a?` is sent on open; 500 ms after it is written the answer is checked;
//!   2 s after a good check `a?` is sent again;
//! - the first unanswered `a?` after opening only moves to the handshake
//!   state; any later miss closes the port and starts reconnecting;
//! - the connection timer is a single timer: setting it cancels what it was
//!   waiting for, exactly like `conn.timer.expires_after()`;
//! - GPO pulses on one port queue up: level on, written, wait the pulse
//!   length, level off, written, next pulse.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use crate::protocol::{
    byte_value, frame, level_frame, port_byte, Frame, GpiHandler, GpiReport, Voltage, KEEP_ALIVE,
    REQUEST_GPI, REQUEST_GPO,
};

/// Identifies one GPO setup (one `gpo_trigger_impl` or `gpo_switch_impl`).
pub type GpoId = u64;

/// Something the device reports to its owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceEvent {
    /// `connection_listener`: `true` once a box answers the handshake,
    /// `false` when it stops answering. `false` is also reported once when
    /// the device starts, before anything else.
    Connection(bool),
    /// A GPI port set up with [`Engine::setup_gpi_pulse`] saw its edge.
    GpiPulse {
        /// The GPI port, from 0.
        port: i32,
    },
    /// A GPI port set up with [`Engine::setup_gpi_tally`] reported a level.
    GpiTally {
        /// The GPI port, from 0.
        port: i32,
        /// The level, already inverted for an off level of high.
        on: bool,
    },
    /// The box reported a level on a port nobody listens to. The original
    /// prints "Unsubsribed GPI event on port N" to stdout.
    UnsubscribedGpi {
        /// The GPI port, from 0.
        port: i32,
    },
}

/// Which port count.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CountKind {
    /// Inputs (`get_num_gpi_ports`).
    Gpi,
    /// Outputs (`get_num_gpo_ports`).
    Gpo,
}

/// What the driver must do next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Open the serial port, then call [`Engine::opened`] or
    /// [`Engine::open_failed`]. Once open, read four-byte frames into
    /// [`Engine::frame_received`] until told to close.
    Open,
    /// Close the port. Anything still in flight on it is forgotten.
    Close,
    /// Write these bytes, then call [`Engine::write_done`] (or
    /// [`Engine::io_error`]). Only one write is ever outstanding.
    Write(Frame),
    /// Pass this to the owner.
    Event(DeviceEvent),
    /// A port count became known for this connection; `-1` means the box
    /// went away first.
    CountKnown(CountKind, i32),
}

/// Where the connection to the box is (the original's `connected_`
/// and handshake flags).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnState {
    /// No port open, or the box stopped answering.
    Disconnected,
    /// The port is open and the handshake was sent; no answer yet.
    Handshake,
    /// The box answered and keep-alives are flowing.
    Connected,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ConnTimer {
    Connect,
    SendKeepAlive,
    VerifyKeepAlive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Completion {
    None,
    KeepAliveSent,
    PulseOn(GpoId),
    PulseOff(GpoId),
}

#[derive(Debug, Clone, Copy)]
struct Package {
    payload: Frame,
    completion: Completion,
}

#[derive(Debug)]
enum GpoKind {
    Pulse {
        silent_state: Voltage,
        duration: Duration,
        pending: u32,
        triggering: bool,
        pulse_off_at: Option<Instant>,
    },
    Switch {
        off_state: Voltage,
        state: bool,
    },
}

#[derive(Debug)]
struct GpoEntry {
    port: i32,
    kind: GpoKind,
    /// The `writer` the original keeps in `writers`; the handle holds a weak
    /// reference and is expired once this is dropped.
    writer: Option<Arc<()>>,
    /// Alive while the caller still holds the handle (the original keeps a
    /// `weak_ptr` to the handler in `gpo_handlers`).
    handle: Weak<()>,
}

impl GpoEntry {
    fn idle(&self) -> bool {
        match &self.kind {
            GpoKind::Pulse {
                pending,
                triggering,
                pulse_off_at,
                ..
            } => *pending == 0 && !*triggering && pulse_off_at.is_none(),
            GpoKind::Switch { .. } => true,
        }
    }
}

/// The state of one serial GPIO device. See the module documentation.
#[derive(Debug)]
pub struct Engine {
    state: ConnState,
    port_open: bool,
    writing: bool,
    got_keep_alive: bool,
    connect_retry: Duration,
    conn_timer: Option<(Instant, ConnTimer)>,
    outgoing: VecDeque<Package>,
    gpi_handlers: HashMap<i32, GpiHandler>,
    gpo: HashMap<GpoId, GpoEntry>,
    /// `gpo_handlers` / `writers`: the current setup of each GPO port, in
    /// port order as `std::map` iterates.
    current_gpo: BTreeMap<i32, GpoId>,
    num_gpi: Option<i32>,
    num_gpo: Option<i32>,
    actions: VecDeque<Action>,
}

const FIRST_RETRY: Duration = Duration::from_millis(300);
const MAX_RETRY: Duration = Duration::from_millis(5000);
const KEEP_ALIVE_INTERVAL: Duration = Duration::from_millis(2000);
const KEEP_ALIVE_TIMEOUT: Duration = Duration::from_millis(500);

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

impl Engine {
    /// An engine for a box not yet connected; call [`Engine::start`].
    pub fn new() -> Self {
        Engine {
            state: ConnState::Disconnected,
            port_open: false,
            writing: false,
            got_keep_alive: false,
            connect_retry: FIRST_RETRY,
            conn_timer: None,
            outgoing: VecDeque::new(),
            gpi_handlers: HashMap::new(),
            gpo: HashMap::new(),
            current_gpo: BTreeMap::new(),
            num_gpi: None,
            num_gpo: None,
            actions: VecDeque::new(),
        }
    }

    /// The constructor posts `connect`, then the IO thread's `run()` reports
    /// "not connected" before running it.
    pub fn start(&mut self) {
        self.emit(DeviceEvent::Connection(false));
        self.actions.push_back(Action::Open);
    }

    /// Where the connection is now.
    pub fn state(&self) -> ConnState {
        self.state
    }

    /// The next thing for the driver to do.
    pub fn poll_action(&mut self) -> Option<Action> {
        self.actions.pop_front()
    }

    /// When [`Engine::handle_timeout`] next has something to do.
    pub fn next_deadline(&self) -> Option<Instant> {
        let pulses = self.gpo.values().filter_map(|e| match e.kind {
            GpoKind::Pulse { pulse_off_at, .. } => pulse_off_at,
            GpoKind::Switch { .. } => None,
        });
        self.conn_timer
            .map(|(at, _)| at)
            .into_iter()
            .chain(pulses)
            .min()
    }

    fn emit(&mut self, event: DeviceEvent) {
        self.actions.push_back(Action::Event(event));
    }

    // ---- connection --------------------------------------------------------

    /// `connect()` succeeded in opening the port.
    pub fn opened(&mut self, now: Instant) {
        self.port_open = true;
        self.num_gpi = None;
        self.num_gpo = None;
        self.writing = false;
        self.send_keep_alive(now);
    }

    /// `connect()` could not open the port.
    pub fn open_failed(&mut self, now: Instant) {
        self.schedule_connect(now);
    }

    fn schedule_connect(&mut self, now: Instant) {
        let wait = self.connect_retry;
        self.connect_retry = (self.connect_retry * 2).min(MAX_RETRY);
        self.conn_timer = Some((now + wait, ConnTimer::Connect));
    }

    /// A read or write on the open port failed.
    ///
    /// The original calls `disconnect()`, which does nothing while the state
    /// is still `DISCONNECTED` (the first half second after opening). A
    /// failed write then leaves `writing` set for good, the keep-alive is
    /// never written, its check never runs and the box is never connected
    /// until the client restarts. Here an error on an open port in that state
    /// closes it and retries instead. Listed under *Deliberate differences*.
    pub fn io_error(&mut self, now: Instant) {
        if self.state != ConnState::Disconnected {
            self.disconnect(now);
        } else if self.port_open {
            self.conn_timer = None;
            self.close_port();
            self.schedule_connect(now);
        }
    }

    fn close_port(&mut self) {
        self.port_open = false;
        self.actions.push_back(Action::Close);
    }

    fn disconnect(&mut self, now: Instant) {
        if self.state == ConnState::Disconnected {
            return;
        }
        self.conn_timer = None;
        self.close_port();
        self.disconnected(now);
    }

    fn disconnected(&mut self, now: Instant) {
        if self.state == ConnState::Disconnected {
            return;
        }
        // The original calls `set_value(-1)` on both promises. When a count
        // had already arrived on this connection that throws
        // `promise_already_satisfied` on the IO thread, which `run()`
        // rethrows and the process terminates. Here a known count is left
        // alone. Listed under *Deliberate differences*.
        for kind in [CountKind::Gpi, CountKind::Gpo] {
            let slot = match kind {
                CountKind::Gpi => &mut self.num_gpi,
                CountKind::Gpo => &mut self.num_gpo,
            };
            if slot.is_none() {
                *slot = Some(-1);
                self.actions.push_back(Action::CountKnown(kind, -1));
            }
        }
        if self.state == ConnState::Connected {
            self.emit(DeviceEvent::Connection(false));
        }
        self.state = ConnState::Disconnected;
        self.schedule_connect(now);
    }

    fn connected(&mut self) {
        self.connect_retry = FIRST_RETRY;
        self.state = ConnState::Connected;
        self.emit(DeviceEvent::Connection(true));
        let ports: Vec<GpoId> = self.current_gpo.values().copied().collect();
        for id in ports {
            if self
                .gpo
                .get(&id)
                .is_some_and(|e| e.handle.strong_count() > 0)
            {
                self.device_connected(id);
            }
        }
    }

    fn send_keep_alive(&mut self, _now: Instant) {
        self.got_keep_alive = false;
        self.outgoing.push_back(Package {
            payload: KEEP_ALIVE,
            completion: Completion::KeepAliveSent,
        });
        self.write_pending();
    }

    fn verify_keepalive_timeout(&mut self, now: Instant) {
        if self.got_keep_alive {
            if matches!(self.state, ConnState::Disconnected | ConnState::Handshake) {
                self.connected();
            }
            self.conn_timer = Some((now + KEEP_ALIVE_INTERVAL, ConnTimer::SendKeepAlive));
        } else if self.state == ConnState::Disconnected {
            self.state = ConnState::Handshake;
            self.conn_timer = Some((now + KEEP_ALIVE_INTERVAL, ConnTimer::SendKeepAlive));
        } else {
            self.disconnect(now);
        }
    }

    /// Run whatever timers are due at `now`.
    pub fn handle_timeout(&mut self, now: Instant) {
        if let Some((at, what)) = self.conn_timer {
            if at <= now {
                self.conn_timer = None;
                match what {
                    ConnTimer::Connect => self.actions.push_back(Action::Open),
                    ConnTimer::SendKeepAlive => self.send_keep_alive(now),
                    ConnTimer::VerifyKeepAlive => self.verify_keepalive_timeout(now),
                }
            }
        }
        let mut due: Vec<(Instant, GpoId)> = self
            .gpo
            .iter()
            .filter_map(|(id, e)| match e.kind {
                GpoKind::Pulse {
                    pulse_off_at: Some(at),
                    ..
                } if at <= now => Some((at, *id)),
                _ => None,
            })
            .collect();
        due.sort();
        for (_, id) in due {
            self.write_pulse_off(id);
        }
    }

    // ---- reading -----------------------------------------------------------

    /// `on_read`: one four-byte frame arrived.
    pub fn frame_received(&mut self, frame: Frame) {
        let (byte1, byte2) = (frame[0], frame[1]);
        match byte1 {
            b'i' => {
                if self.num_gpi.is_none() {
                    let n = byte_value(byte2);
                    self.num_gpi = Some(n);
                    self.actions
                        .push_back(Action::CountKnown(CountKind::Gpi, n));
                }
            }
            b'o' => {
                if self.num_gpo.is_none() {
                    let n = byte_value(byte2);
                    self.num_gpo = Some(n);
                    self.actions
                        .push_back(Action::CountKnown(CountKind::Gpo, n));
                }
            }
            b'a' => {
                if byte2 == b'!' {
                    self.got_keep_alive = true;
                }
            }
            _ => {
                let port = byte_value(byte1);
                match self.gpi_handlers.get_mut(&port) {
                    Some(handler) => match handler.handle(byte2 == b'1') {
                        Some(GpiReport::Pulse) => self.emit(DeviceEvent::GpiPulse { port }),
                        Some(GpiReport::Tally(on)) => self.emit(DeviceEvent::GpiTally { port, on }),
                        None => {}
                    },
                    None => self.emit(DeviceEvent::UnsubscribedGpi { port }),
                }
            }
        }
    }

    // ---- writing -----------------------------------------------------------

    fn push(&mut self, payload: Frame, completion: Completion) {
        self.outgoing.push_back(Package {
            payload,
            completion,
        });
        self.write_pending();
    }

    fn write_pending(&mut self) {
        if self.outgoing.is_empty() || self.writing {
            return;
        }
        self.writing = true;
        // On a closed port the original's async_write fails at once and its
        // handler calls disconnect(), which does nothing in DISCONNECTED (the
        // only state with the port closed). The package stays queued and
        // `writing` stays set until the next successful open, which writes
        // the queue out in order.
        if self.port_open {
            let payload = self.outgoing[0].payload;
            self.actions.push_back(Action::Write(payload));
        }
    }

    /// `on_wrote_pending`: the outstanding write finished.
    pub fn write_done(&mut self, now: Instant) {
        let Some(package) = self.outgoing.front().copied() else {
            return;
        };
        match package.completion {
            Completion::None => {}
            Completion::KeepAliveSent => {
                self.conn_timer = Some((now + KEEP_ALIVE_TIMEOUT, ConnTimer::VerifyKeepAlive));
            }
            Completion::PulseOn(id) => self.schedule_delayed_pulse_off(id, now),
            Completion::PulseOff(id) => self.written_pulse_off(id),
        }
        self.outgoing.pop_front();
        self.writing = false;
        self.write_pending();
    }

    // ---- GPI ---------------------------------------------------------------

    /// Listen for pulses on a GPI port, replacing any earlier setup.
    pub fn setup_gpi_pulse(&mut self, port: i32, silent_state: Voltage) {
        self.gpi_handlers
            .insert(port, GpiHandler::pulse(silent_state));
    }

    /// Listen for tally levels on a GPI port, replacing any earlier setup.
    pub fn setup_gpi_tally(&mut self, port: i32, off_state: Voltage) {
        self.gpi_handlers.insert(port, GpiHandler::tally(off_state));
    }

    /// Stop listening on a GPI port. No-op if not listening.
    pub fn stop_gpi(&mut self, port: i32) {
        self.gpi_handlers.remove(&port);
    }

    // ---- GPO ---------------------------------------------------------------

    fn replace_current(&mut self, port: i32, id: GpoId) {
        if let Some(old) = self.current_gpo.insert(port, id) {
            if let Some(entry) = self.gpo.get_mut(&old) {
                entry.writer = None;
            }
            self.collect(old);
        }
    }

    /// Forget a replaced setup once nothing can reach it any more.
    fn collect(&mut self, id: GpoId) {
        if let Some(entry) = self.gpo.get(&id) {
            if entry.writer.is_none() && entry.idle() && entry.handle.strong_count() == 0 {
                self.gpo.remove(&id);
            }
        }
    }

    /// `setup_gpo_pulse`: the port is driven to its silent level at once.
    ///
    /// `writer` is the engine's half of the handle's expiry token, `handle`
    /// the caller's liveness token.
    pub fn setup_gpo_pulse(
        &mut self,
        id: GpoId,
        port: i32,
        silent_state: Voltage,
        duration: Duration,
        writer: Arc<()>,
        handle: Weak<()>,
    ) {
        self.gpo.insert(
            id,
            GpoEntry {
                port,
                kind: GpoKind::Pulse {
                    silent_state,
                    duration,
                    pending: 0,
                    triggering: false,
                    pulse_off_at: None,
                },
                writer: Some(writer),
                handle,
            },
        );
        self.replace_current(port, id);
        self.write_silence(port, silent_state);
    }

    /// `setup_gpo_tally`: the port is switched off at once.
    pub fn setup_gpo_switch(
        &mut self,
        id: GpoId,
        port: i32,
        off_state: Voltage,
        writer: Arc<()>,
        handle: Weak<()>,
    ) {
        self.gpo.insert(
            id,
            GpoEntry {
                port,
                kind: GpoKind::Switch {
                    off_state,
                    state: false,
                },
                writer: Some(writer),
                handle,
            },
        );
        self.replace_current(port, id);
        self.switch_set(id, false);
    }

    fn write_silence(&mut self, port: i32, silent_state: Voltage) {
        self.push(
            frame(
                port_byte(port),
                if silent_state == Voltage::Low {
                    b'0'
                } else {
                    b'1'
                },
            ),
            Completion::None,
        );
    }

    fn device_connected(&mut self, id: GpoId) {
        let Some(entry) = self.gpo.get(&id) else {
            return;
        };
        let port = entry.port;
        match entry.kind {
            GpoKind::Pulse {
                silent_state,
                pending,
                triggering,
                ..
            } => {
                if pending == 0 && !triggering && entry.writer.is_some() {
                    self.write_silence(port, silent_state);
                }
            }
            GpoKind::Switch { state, .. } => self.switch_set(id, state),
        }
    }

    /// `gpo_switch::set`. The original never stores the new state, so its
    /// `get()` and `toggle()` read an uninitialised member and the level it
    /// re-sends on reconnect is garbage; here the state is kept. Listed under
    /// *Deliberate differences*.
    pub fn switch_set(&mut self, id: GpoId, state: bool) {
        let Some(entry) = self.gpo.get_mut(&id) else {
            return;
        };
        let port = entry.port;
        let GpoKind::Switch {
            off_state,
            state: stored,
        } = &mut entry.kind
        else {
            return;
        };
        *stored = state;
        let high = match off_state {
            Voltage::Low => state,
            Voltage::High => !state,
        };
        self.push(level_frame(port, high), Completion::None);
    }

    /// `gpo_trigger::fire` (`increment_and_process`).
    pub fn fire(&mut self, id: GpoId) {
        let Some(GpoEntry {
            kind: GpoKind::Pulse { pending, .. },
            ..
        }) = self.gpo.get_mut(&id)
        else {
            return;
        };
        *pending += 1;
        self.process_pending(id);
    }

    fn process_pending(&mut self, id: GpoId) {
        let Some(entry) = self.gpo.get_mut(&id) else {
            return;
        };
        let port = entry.port;
        let GpoKind::Pulse {
            silent_state,
            pending,
            triggering,
            ..
        } = &mut entry.kind
        else {
            return;
        };
        if *pending == 0 || *triggering {
            return;
        }
        *triggering = true;
        let on = level_frame(port, *silent_state == Voltage::Low);
        self.push(on, Completion::PulseOn(id));
    }

    fn schedule_delayed_pulse_off(&mut self, id: GpoId, now: Instant) {
        if let Some(GpoEntry {
            kind:
                GpoKind::Pulse {
                    duration,
                    pulse_off_at,
                    ..
                },
            ..
        }) = self.gpo.get_mut(&id)
        {
            *pulse_off_at = Some(now + *duration);
        }
    }

    fn write_pulse_off(&mut self, id: GpoId) {
        let Some(entry) = self.gpo.get_mut(&id) else {
            return;
        };
        let port = entry.port;
        let GpoKind::Pulse {
            silent_state,
            pulse_off_at,
            ..
        } = &mut entry.kind
        else {
            return;
        };
        *pulse_off_at = None;
        let off = level_frame(port, *silent_state == Voltage::High);
        self.push(off, Completion::PulseOff(id));
    }

    fn written_pulse_off(&mut self, id: GpoId) {
        let Some(entry) = self.gpo.get_mut(&id) else {
            return;
        };
        let expired = entry.writer.is_none();
        let GpoKind::Pulse {
            pending,
            triggering,
            ..
        } = &mut entry.kind
        else {
            return;
        };
        *triggering = false;
        *pending = pending.saturating_sub(1);
        if expired {
            // A replaced setup drops the pulses still queued, so it is idle
            // and can be forgotten (it stayed in the map for good before).
            *pending = 0;
        }
        if *pending != 0 {
            self.process_pending(id);
        }
        self.collect(id);
    }

    // ---- port counts -------------------------------------------------------

    /// `get_num_gpi_ports` / `get_num_gpo_ports`, without the wait.
    ///
    /// Returns the count when it is known (`-1` when no box is connected).
    /// Otherwise asks the box and returns `None`; the answer arrives as
    /// [`Action::CountKnown`]. The original waits up to one second for it.
    pub fn request_count(&mut self, kind: CountKind) -> Option<i32> {
        if self.state != ConnState::Connected {
            return Some(-1);
        }
        let known = match kind {
            CountKind::Gpi => self.num_gpi,
            CountKind::Gpo => self.num_gpo,
        };
        if known.is_some() {
            return known;
        }
        let request = match kind {
            CountKind::Gpi => REQUEST_GPI,
            CountKind::Gpo => REQUEST_GPO,
        };
        self.push(request, Completion::None);
        None
    }
}

#[cfg(test)]
mod tests {
    // No GPI test exists in the C++ tree; these walk gpio-client.cpp's state
    // machine step by step with a virtual clock. oracle/gpi_oracle.cpp checks
    // the same behaviour against the compiled original over a pty.
    use super::*;

    struct Rig {
        e: Engine,
        t0: Instant,
        now: Instant,
    }

    impl Rig {
        fn new() -> Self {
            let t0 = Instant::now();
            let mut e = Engine::new();
            e.start();
            Rig { e, t0, now: t0 }
        }
        fn ms(&self) -> u128 {
            (self.now - self.t0).as_millis()
        }
        fn drain(&mut self) -> Vec<Action> {
            std::iter::from_fn(|| self.e.poll_action()).collect()
        }
        fn advance(&mut self, ms: u64) {
            self.now += Duration::from_millis(ms);
            self.e.handle_timeout(self.now);
        }
        /// Advance to the next deadline and run it.
        fn tick(&mut self) {
            let at = self.e.next_deadline().expect("a timer is set");
            self.now = at;
            self.e.handle_timeout(self.now);
        }
        fn writes(actions: &[Action]) -> Vec<String> {
            actions
                .iter()
                .filter_map(|a| match a {
                    Action::Write(f) => Some(String::from_utf8_lossy(&f[..2]).into_owned()),
                    _ => None,
                })
                .collect()
        }
        /// Open the port and get through the handshake with a box that answers.
        fn connect(&mut self) -> Vec<Action> {
            let mut all = self.drain();
            self.e.opened(self.now);
            all.extend(self.drain());
            self.e.frame_received(*b"a!\r\n");
            self.e.write_done(self.now);
            all.extend(self.drain());
            self.tick(); // verify at +500
            all.extend(self.drain());
            all
        }
    }

    #[test]
    fn start_reports_disconnected_then_opens() {
        let mut r = Rig::new();
        assert_eq!(
            r.drain(),
            vec![Action::Event(DeviceEvent::Connection(false)), Action::Open]
        );
    }

    #[test]
    fn open_retry_backs_off_from_300ms_to_5s() {
        let mut r = Rig::new();
        r.drain();
        let mut waits = vec![];
        for _ in 0..8 {
            let before = r.now;
            r.e.open_failed(r.now);
            r.tick();
            waits.push((r.now - before).as_millis());
            assert_eq!(r.drain(), vec![Action::Open]);
        }
        assert_eq!(waits, vec![300, 600, 1200, 2400, 4800, 5000, 5000, 5000]);
    }

    #[test]
    fn handshake_connects_500ms_after_keepalive_is_written() {
        let mut r = Rig::new();
        r.drain();
        r.e.opened(r.now);
        assert_eq!(r.drain(), vec![Action::Write(KEEP_ALIVE)]);
        r.e.frame_received(*b"a!\r\n");
        r.e.write_done(r.now);
        assert_eq!(r.e.next_deadline(), Some(r.t0 + Duration::from_millis(500)));
        r.advance(499);
        assert!(r.drain().is_empty());
        r.advance(1);
        assert_eq!(
            r.drain(),
            vec![Action::Event(DeviceEvent::Connection(true))]
        );
        assert_eq!(r.e.state(), ConnState::Connected);
        // Next keep-alive 2 s later.
        r.tick();
        assert_eq!(r.ms(), 2500);
        assert_eq!(r.drain(), vec![Action::Write(KEEP_ALIVE)]);
    }

    #[test]
    fn first_silent_keepalive_only_moves_to_handshake() {
        let mut r = Rig::new();
        r.drain();
        r.e.opened(r.now);
        r.e.write_done(r.now);
        r.drain();
        r.tick();
        assert_eq!(r.e.state(), ConnState::Handshake);
        assert!(r.drain().is_empty());
        // a? again at 2.5 s; the box answers this time.
        r.tick();
        assert_eq!(r.drain(), vec![Action::Write(KEEP_ALIVE)]);
        r.e.frame_received(*b"a!\r\n");
        r.e.write_done(r.now);
        r.tick();
        assert_eq!(r.ms(), 3000);
        assert_eq!(
            r.drain(),
            vec![Action::Event(DeviceEvent::Connection(true))]
        );
    }

    #[test]
    fn second_silent_keepalive_closes_and_retries() {
        let mut r = Rig::new();
        r.drain();
        r.e.opened(r.now);
        r.e.write_done(r.now);
        r.tick(); // handshake
        r.tick(); // a?
        r.e.write_done(r.now);
        r.drain();
        r.tick(); // verify: still silent
        assert_eq!(
            r.drain(),
            vec![
                Action::Close,
                Action::CountKnown(CountKind::Gpi, -1),
                Action::CountKnown(CountKind::Gpo, -1),
            ]
        );
        assert_eq!(r.e.state(), ConnState::Disconnected);
        r.tick();
        assert_eq!(r.ms(), 3000 + 300);
        assert_eq!(r.drain(), vec![Action::Open]);
    }

    #[test]
    fn losing_a_connected_box_reports_false_once_and_resets_backoff() {
        let mut r = Rig::new();
        r.e.open_failed(r.now); // retry now at 600
        r.tick();
        r.connect();
        r.tick(); // a? at +2000
        r.e.write_done(r.now);
        r.drain();
        r.tick(); // no answer
        assert_eq!(
            r.drain(),
            vec![
                Action::Close,
                Action::CountKnown(CountKind::Gpi, -1),
                Action::CountKnown(CountKind::Gpo, -1),
                Action::Event(DeviceEvent::Connection(false)),
            ]
        );
        let before = r.now;
        r.tick();
        assert_eq!((r.now - before).as_millis(), 300);
    }

    #[test]
    fn known_counts_survive_disconnect_instead_of_crashing() {
        let mut r = Rig::new();
        r.connect();
        assert_eq!(r.e.request_count(CountKind::Gpi), None);
        assert_eq!(r.drain(), vec![Action::Write(REQUEST_GPI)]);
        r.e.write_done(r.now);
        r.e.frame_received(*b"i8\r\n");
        assert_eq!(r.drain(), vec![Action::CountKnown(CountKind::Gpi, 8)]);
        assert_eq!(r.e.request_count(CountKind::Gpi), Some(8));
        // A second answer on the same connection is ignored.
        r.e.frame_received(*b"i3\r\n");
        assert!(r.drain().is_empty());
        r.e.io_error(r.now);
        assert_eq!(
            r.drain(),
            vec![
                Action::Close,
                Action::CountKnown(CountKind::Gpo, -1),
                Action::Event(DeviceEvent::Connection(false)),
            ]
        );
        assert_eq!(r.e.request_count(CountKind::Gpi), Some(-1));
    }

    #[test]
    fn counts_are_minus_one_unless_connected_and_asked_again_per_call() {
        let mut r = Rig::new();
        assert_eq!(r.e.request_count(CountKind::Gpo), Some(-1));
        r.connect();
        assert_eq!(r.e.request_count(CountKind::Gpo), None);
        assert_eq!(r.e.request_count(CountKind::Gpo), None);
        let a = r.drain();
        assert_eq!(a, vec![Action::Write(REQUEST_GPO)]);
        r.e.write_done(r.now);
        assert_eq!(r.drain(), vec![Action::Write(REQUEST_GPO)]);
        r.e.frame_received(*b"o4\r\n");
        assert_eq!(r.drain(), vec![Action::CountKnown(CountKind::Gpo, 4)]);
    }

    #[test]
    fn gpi_frames_reach_their_handlers() {
        let mut r = Rig::new();
        r.connect();
        r.e.setup_gpi_pulse(1, Voltage::Low);
        r.e.setup_gpi_pulse(4, Voltage::High);
        r.e.setup_gpi_tally(5, Voltage::Low);
        for f in [
            b"11\r\n", b"10\r\n", b"40\r\n", b"41\r\n", b"40\r\n", b"51\r\n", b"71\r\n",
        ] {
            r.e.frame_received(*f);
        }
        assert_eq!(
            r.drain(),
            vec![
                Action::Event(DeviceEvent::GpiPulse { port: 1 }),
                Action::Event(DeviceEvent::GpiPulse { port: 4 }),
                Action::Event(DeviceEvent::GpiTally { port: 5, on: true }),
                Action::Event(DeviceEvent::UnsubscribedGpi { port: 7 }),
            ]
        );
        r.e.stop_gpi(1);
        r.e.frame_received(*b"11\r\n");
        assert_eq!(
            r.drain(),
            vec![Action::Event(DeviceEvent::UnsubscribedGpi { port: 1 })]
        );
        // Replacing a pulse handler with a tally one takes effect at once.
        r.e.setup_gpi_tally(4, Voltage::High);
        r.e.frame_received(*b"41\r\n");
        assert_eq!(
            r.drain(),
            vec![Action::Event(DeviceEvent::GpiTally { port: 4, on: false })]
        );
    }

    /// Set up a pulse GPO whose handle stays alive for the rest of the test.
    fn pulse(r: &mut Rig, id: GpoId, port: i32, silent: Voltage, ms: u64) {
        let handle = Arc::new(());
        r.e.setup_gpo_pulse(
            id,
            port,
            silent,
            Duration::from_millis(ms),
            Arc::new(()),
            Arc::downgrade(&handle),
        );
        std::mem::forget(handle);
    }

    #[test]
    fn gpo_setup_before_open_is_written_after_the_keepalive_slot() {
        let mut r = Rig::new();
        r.drain();
        // Not open yet: queued, nothing written.
        pulse(&mut r, 1, 2, Voltage::Low, 50);
        pulse(&mut r, 2, 3, Voltage::High, 50);
        assert!(r.drain().is_empty());
        r.e.opened(r.now);
        // The queue goes out in order, the keep-alive last.
        let mut written = vec![];
        loop {
            let a = r.drain();
            if a.is_empty() {
                break;
            }
            written.extend(Rig::writes(&a));
            r.e.write_done(r.now);
        }
        assert_eq!(written, vec!["20", "31", "a?"]);
    }

    #[test]
    fn reconnect_resends_silence_for_idle_pulse_ports_in_port_order() {
        let mut r = Rig::new();
        r.drain();
        r.e.opened(r.now);
        r.drain();
        pulse(&mut r, 1, 3, Voltage::High, 50);
        pulse(&mut r, 2, 2, Voltage::Low, 50);
        let mut written = vec![];
        r.e.frame_received(*b"a!\r\n");
        for _ in 0..3 {
            r.e.write_done(r.now);
            written.extend(Rig::writes(&r.drain()));
        }
        r.tick();
        let a = r.drain();
        assert_eq!(a[0], Action::Event(DeviceEvent::Connection(true)));
        written.extend(Rig::writes(&a));
        r.e.write_done(r.now);
        written.extend(Rig::writes(&r.drain()));
        assert_eq!(written, vec!["31", "20", "20", "31"]);
    }

    #[test]
    fn pulses_queue_and_respect_their_length() {
        let mut r = Rig::new();
        r.connect();
        pulse(&mut r, 1, 2, Voltage::Low, 50);
        assert_eq!(Rig::writes(&r.drain()), vec!["20"]);
        r.e.write_done(r.now);
        r.e.fire(1);
        r.e.fire(1);
        assert_eq!(Rig::writes(&r.drain()), vec!["21"]);
        r.e.write_done(r.now); // on written: off in 50 ms
        r.advance(49);
        assert!(r.drain().is_empty());
        r.advance(1);
        assert_eq!(Rig::writes(&r.drain()), vec!["20"]);
        r.e.write_done(r.now); // off written: the queued pulse starts
        assert_eq!(Rig::writes(&r.drain()), vec!["21"]);
        r.e.write_done(r.now);
        r.advance(50);
        assert_eq!(Rig::writes(&r.drain()), vec!["20"]);
        r.e.write_done(r.now);
        assert!(r.drain().is_empty());
        assert_eq!(
            r.e.next_deadline(),
            Some(r.t0 + Duration::from_millis(2500))
        );
    }

    #[test]
    fn replaced_gpo_finishes_its_pulse_but_drops_the_rest() {
        let mut r = Rig::new();
        r.connect();
        pulse(&mut r, 1, 2, Voltage::Low, 50);
        r.e.write_done(r.now);
        r.drain();
        r.e.fire(1);
        r.e.fire(1);
        assert_eq!(Rig::writes(&r.drain()), vec!["21"]);
        // Replace port 2 while the first pulse is on.
        pulse(&mut r, 2, 2, Voltage::High, 10);
        r.e.write_done(r.now); // 21 written -> off in 50 ms
        assert_eq!(Rig::writes(&r.drain()), vec!["21"]); // new silence (high)
        r.e.write_done(r.now);
        r.advance(50);
        assert_eq!(Rig::writes(&r.drain()), vec!["20"]);
        r.e.write_done(r.now);
        // The second queued pulse of the replaced setup is not sent.
        assert!(Rig::writes(&r.drain()).is_empty());
    }

    /// Set up a pulse GPO; the caller holds (and may drop) the handle.
    fn pulse_held(r: &mut Rig, id: GpoId, port: i32, ms: u64) -> Arc<()> {
        let handle = Arc::new(());
        r.e.setup_gpo_pulse(
            id,
            port,
            Voltage::Low,
            Duration::from_millis(ms),
            Arc::new(()),
            Arc::downgrade(&handle),
        );
        handle
    }

    /// Write everything queued, running timers, until nothing is left.
    fn settle(r: &mut Rig) {
        for _ in 0..20 {
            r.e.write_done(r.now);
            r.drain();
            if r.e
                .next_deadline()
                .is_some_and(|at| at <= r.now + Duration::from_millis(100))
            {
                r.tick();
            }
        }
    }

    #[test]
    fn replaced_setups_are_forgotten_once_idle_and_unreachable() {
        let mut r = Rig::new();
        r.connect();

        // Idle, replaced, handle dropped: forgotten at once.
        let h1 = pulse_held(&mut r, 1, 2, 50);
        settle(&mut r);
        drop(h1);
        let _h2 = pulse_held(&mut r, 2, 2, 50);
        assert!(!r.e.gpo.contains_key(&1));
        assert!(r.e.gpo.contains_key(&2));

        // Replaced while its handle is alive: kept.
        let h3 = pulse_held(&mut r, 3, 4, 50);
        settle(&mut r);
        let _h4 = pulse_held(&mut r, 4, 4, 50);
        settle(&mut r);
        assert!(r.e.gpo.contains_key(&3));
        drop(h3);

        // The current setup stays even with its handle gone and a pulse done.
        let h5 = pulse_held(&mut r, 5, 5, 20);
        settle(&mut r);
        drop(h5);
        r.e.fire(5);
        settle(&mut r);
        assert!(r.e.gpo.contains_key(&5));

        // Replaced mid-pulse with more queued: kept until its pulse is off,
        // then forgotten with the queued ones dropped.
        let h6 = pulse_held(&mut r, 6, 6, 50);
        settle(&mut r);
        r.e.fire(6);
        r.e.fire(6);
        r.drain();
        // Its handle is gone before it is replaced: still kept, so its
        // pulse can end.
        drop(h6);
        let _h7 = pulse_held(&mut r, 7, 6, 50);
        assert!(r.e.gpo.contains_key(&6));
        r.e.write_done(r.now); // pulse on written
        r.drain();
        assert!(r.e.gpo.contains_key(&6));
        let mut written = vec![];
        for _ in 0..20 {
            r.e.write_done(r.now);
            written.extend(Rig::writes(&r.drain()));
            if r.e
                .next_deadline()
                .is_some_and(|at| at <= r.now + Duration::from_millis(100))
            {
                r.tick();
                written.extend(Rig::writes(&r.drain()));
            }
        }
        // The old pulse ends (the new setup's silence went out above); no
        // second pulse.
        assert_eq!(written, ["60"]);
        assert!(!written.contains(&"61".to_string()), "{written:?}");
        assert!(!r.e.gpo.contains_key(&6));
    }

    #[test]
    fn a_reconnect_mid_pulse_does_not_cut_the_pulse_short() {
        let mut r = Rig::new();
        r.connect();
        let _h = pulse_held(&mut r, 1, 2, 5000);
        settle(&mut r);
        r.e.fire(1);
        assert_eq!(Rig::writes(&r.drain()), vec!["21"]);
        r.e.write_done(r.now); // on: off due in 5 s
        r.drain();
        // The box drops and comes back before the pulse ends.
        r.e.io_error(r.now);
        r.drain();
        let all = r.connect();
        assert!(all.contains(&Action::Event(DeviceEvent::Connection(true))));
        // No silence for port 2 on reconnect while its pulse is on.
        assert_eq!(Rig::writes(&all), vec!["a?"]);
    }

    #[test]
    fn switch_writes_levels_and_resends_its_state_on_reconnect() {
        let mut r = Rig::new();
        r.drain();
        r.e.opened(r.now);
        r.drain();
        let handle = Arc::new(());
        r.e.setup_gpo_switch(9, 6, Voltage::High, Arc::new(()), Arc::downgrade(&handle));
        r.e.switch_set(9, true);
        let mut written = vec![];
        r.e.frame_received(*b"a!\r\n");
        for _ in 0..3 {
            r.e.write_done(r.now);
            written.extend(Rig::writes(&r.drain()));
        }
        assert_eq!(written, vec!["61", "60"]);
        r.tick();
        assert_eq!(
            r.drain(),
            vec![
                Action::Event(DeviceEvent::Connection(true)),
                Action::Write(*b"60\r\n")
            ]
        );
    }

    #[test]
    fn dropped_handles_are_not_refreshed_on_connect() {
        let mut r = Rig::new();
        r.drain();
        r.e.opened(r.now);
        r.drain();
        {
            let handle = Arc::new(());
            r.e.setup_gpo_switch(9, 6, Voltage::Low, Arc::new(()), Arc::downgrade(&handle));
        }
        r.e.frame_received(*b"a!\r\n");
        r.e.write_done(r.now);
        r.e.write_done(r.now);
        r.drain();
        r.tick();
        assert_eq!(
            r.drain(),
            vec![Action::Event(DeviceEvent::Connection(true))]
        );
    }

    #[test]
    fn write_error_before_handshake_retries_instead_of_hanging() {
        let mut r = Rig::new();
        r.drain();
        r.e.opened(r.now);
        r.drain();
        r.e.io_error(r.now);
        assert_eq!(r.drain(), vec![Action::Close]);
        r.tick();
        assert_eq!(r.ms(), 300);
        assert_eq!(r.drain(), vec![Action::Open]);
        r.e.opened(r.now);
        // The keep-alive that never went out is first in the queue again,
        // followed by the new one.
        assert_eq!(r.drain(), vec![Action::Write(KEEP_ALIVE)]);
        r.e.write_done(r.now);
        assert_eq!(r.drain(), vec![Action::Write(KEEP_ALIVE)]);
    }

    #[test]
    fn misaligned_frames_are_taken_as_they_come() {
        // The original never resynchronises: four bytes are one message.
        let mut r = Rig::new();
        r.connect();
        r.e.setup_gpi_tally(0, Voltage::Low);
        r.e.frame_received(*b"\n01\r");
        assert_eq!(
            r.drain(),
            vec![Action::Event(DeviceEvent::UnsubscribedGpi {
                port: i32::from(b'\n') - 48
            })]
        );
    }
}

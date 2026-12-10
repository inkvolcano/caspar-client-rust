//! Wayland: the core protocol's `wl_data_device`, beside winit, as Qt's
//! Wayland plugin speaks it (`QWaylandDataDevice`, `QWaylandDrag`).
//!
//! winit 0.30 binds no `wl_data_device`, so a native Wayland window took no
//! drops at all, files included, and started no drags. The backend opens
//! its own event queue on winit's `wl_display` (the same connection, so
//! winit's `wl_surface` can be named in requests and recognised in events),
//! binds the seat and the data device manager again, and asks for a data
//! device and a pointer of its own:
//!
//! - **Drop target.** The compositor sends a drag's `enter`, `motion`,
//!   `leave` and `drop` to every data device of the client. Those over
//!   winit's surface become [`TargetEvent`]s; the offer is accepted (copy,
//!   as Qt's rundown `supportedDropActions`) while the window says it
//!   takes the drop, and at the drop the client formats and the file list
//!   are read through pipes.
//! - **Drag source.** `start_drag` needs the serial of the button press
//!   that holds the pointer. The compositor sends button events to every
//!   `wl_pointer` of the client, so the backend's own pointer hears the
//!   same serial winit does. When the window's drag leaves it, a data
//!   source with the drag's formats is handed to the compositor, which
//!   takes the pointer from then on; the source writes each format when a
//!   target asks for it. A drop back onto the window comes in as the
//!   window's own drop.
//!
//! Everything runs on one thread with the backend's event queue. The
//! window's side wakes it with a `wl_display.sync` on that queue.
//!
//! Positions: Wayland gives surface-local logical coordinates; they are
//! multiplied by the scale the window last gave ([`Backend::set_scale`]).

use std::collections::HashMap;
use std::io::{Read, Write};
use std::os::fd::{AsFd, OwnedFd};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use wayland_backend::client::{Backend as WlBackend, ObjectId};
use wayland_client::protocol::wl_callback::{self, WlCallback};
use wayland_client::protocol::wl_data_device::{self, WlDataDevice};
use wayland_client::protocol::wl_data_device_manager::{self, DndAction, WlDataDeviceManager};
use wayland_client::protocol::wl_data_offer::{self, WlDataOffer};
use wayland_client::protocol::wl_data_source::{self, WlDataSource};
use wayland_client::protocol::wl_pointer::{self, WlPointer};
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::protocol::wl_seat::{self, WlSeat};
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{
    event_created_child, Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum,
};

use crate::{DragData, Position, SourceEnd, TargetEvent, Waker, CLIENT_FORMATS, URI_LIST};

/// How long a drop waits for the source's data (as the X11 backend).
const DATA_WAIT: Duration = Duration::from_secs(3);

pub struct Backend {
    conn: Connection,
    qh: QueueHandle<State>,
    shared: Arc<Shared>,
    /// Hears when the thread has stopped using winit's display.
    stopped: mpsc::Receiver<()>,
}

/// How long dropping the backend waits for its thread to let go of winit's
/// display (one round trip to the compositor).
const STOP_WAIT: Duration = Duration::from_secs(1);

#[derive(Default)]
struct Shared {
    events: Mutex<Vec<TargetEvent>>,
    commands: Mutex<Vec<DragData>>,
    accepting: AtomicBool,
    dragging: AtomicBool,
    end: Mutex<Option<SourceEnd>>,
    stop: AtomicBool,
    /// The window's scale factor, as `f32` bits.
    scale: AtomicU32,
}

impl Shared {
    fn push(&self, waker: &Waker, event: TargetEvent) {
        self.events
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(event);
        waker();
    }

    fn scale(&self) -> f32 {
        f32::from_bits(self.scale.load(Ordering::Relaxed))
    }

    fn end(&self, waker: &Waker, end: SourceEnd) {
        *self.end.lock().unwrap_or_else(|e| e.into_inner()) = Some(end);
        self.dragging.store(false, Ordering::Release);
        waker();
    }
}

/// User data of the wake-up `wl_display.sync`.
struct Wake;

impl Backend {
    pub fn attach(
        window: raw_window_handle::RawWindowHandle,
        display: raw_window_handle::RawDisplayHandle,
        waker: Waker,
    ) -> Option<Self> {
        let (
            raw_window_handle::RawWindowHandle::Wayland(w),
            raw_window_handle::RawDisplayHandle::Wayland(d),
        ) = (window, display)
        else {
            return None;
        };
        // SAFETY: the pointer is winit's live `wl_display`, which outlives
        // the window this backend belongs to (`OsDnd::attach_raw_wayland`'s
        // contract); a foreign display is never disconnected by this side.
        let backend = unsafe { WlBackend::from_foreign_display(d.display.as_ptr().cast()) };
        let conn = Connection::from_backend(backend);
        // SAFETY: the pointer is winit's live `wl_surface` proxy on that
        // display, for as long as the window lives (same contract).
        let surface_id =
            unsafe { ObjectId::from_ptr(WlSurface::interface(), w.surface.as_ptr().cast()) }
                .ok()?;
        let surface = WlSurface::from_id(&conn, surface_id).ok()?;
        let mut queue: EventQueue<State> = conn.new_event_queue();
        let qh = queue.handle();
        let shared = Arc::new(Shared::default());
        shared.accepting.store(true, Ordering::Relaxed);
        shared.scale.store(1f32.to_bits(), Ordering::Relaxed);
        let mut state = State {
            conn: conn.clone(),
            qh: qh.clone(),
            shared: shared.clone(),
            waker,
            surface,
            seat: None,
            manager: None,
            device: None,
            pointer: None,
            press_serial: None,
            offers: HashMap::new(),
            incoming: None,
            source: None,
        };
        conn.display().get_registry(&qh, ());
        // Globals, then the seat's capabilities (the pointer).
        queue.roundtrip(&mut state).ok()?;
        queue.roundtrip(&mut state).ok()?;
        if state.device.is_none() {
            log::debug!("Wayland: the compositor has no data device manager or seat");
            return None;
        }
        let (stopped_tx, stopped) = mpsc::channel();
        std::thread::Builder::new()
            .name("caspar-dnd".into())
            .spawn(move || {
                state.run(queue);
                let _ = stopped_tx.send(());
            })
            .ok()?;
        log::debug!("Drag and drop with other programs: Wayland wl_data_device");
        Some(Self {
            conn,
            qh,
            shared,
            stopped,
        })
    }

    fn wake(&self) {
        self.conn.display().sync(&self.qh, Wake);
        let _ = self.conn.flush();
    }

    pub fn take_events(&mut self) -> Vec<TargetEvent> {
        std::mem::take(&mut *self.shared.events.lock().unwrap_or_else(|e| e.into_inner()))
    }

    pub fn set_accepting(&mut self, accept: bool) {
        self.shared.accepting.store(accept, Ordering::Relaxed);
    }

    pub fn set_scale(&mut self, scale: f32) {
        if scale.is_finite() && scale > 0.0 {
            self.shared.scale.store(scale.to_bits(), Ordering::Relaxed);
        }
    }

    pub fn start_drag(&mut self, data: DragData) -> bool {
        if self.shared.dragging.swap(true, Ordering::AcqRel) {
            return false;
        }
        self.shared
            .commands
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(data);
        self.wake();
        true
    }

    pub fn dragging(&self) -> bool {
        self.shared.dragging.load(Ordering::Acquire)
    }

    pub fn take_source_end(&mut self) -> Option<SourceEnd> {
        self.shared
            .end
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
    }
}

impl Drop for Backend {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Release);
        self.wake();
        // winit disconnects the display once the window is gone; the thread
        // must not be reading from it by then.
        if self.stopped.recv_timeout(STOP_WAIT).is_err() {
            log::warn!("Wayland: the drag-and-drop thread did not stop in time");
        }
    }
}

/// A drag over the window.
struct Incoming {
    offer: Option<WlDataOffer>,
    serial: u32,
    types: Vec<String>,
    at: Position,
    /// The drag is the window's own.
    own: bool,
    /// The MIME type last accepted (`None`: refused).
    accepted: Option<String>,
}

/// A drag the window started.
struct Outgoing {
    source: WlDataSource,
    data: Arc<DragData>,
    /// Dropped onto the window itself.
    over_own: bool,
}

struct State {
    conn: Connection,
    qh: QueueHandle<State>,
    shared: Arc<Shared>,
    waker: Waker,
    /// winit's surface.
    surface: WlSurface,
    seat: Option<WlSeat>,
    manager: Option<WlDataDeviceManager>,
    device: Option<WlDataDevice>,
    pointer: Option<WlPointer>,
    /// The last button press on the backend's pointer: what `start_drag`
    /// needs.
    press_serial: Option<u32>,
    /// MIME types of each offer, as they are announced.
    offers: HashMap<ObjectId, Vec<String>>,
    incoming: Option<Incoming>,
    source: Option<Outgoing>,
}

impl State {
    fn run(mut self, mut queue: EventQueue<State>) {
        loop {
            if let Err(e) = queue.blocking_dispatch(&mut self) {
                log::warn!("Drag and drop with other programs stopped: {e}");
                return;
            }
            if self.shared.stop.load(Ordering::Acquire) {
                if let Some(device) = self.device.take() {
                    if device.version() >= 2 {
                        device.release();
                    }
                }
                if let Some(pointer) = self.pointer.take() {
                    if pointer.version() >= 3 {
                        pointer.release();
                    }
                }
                let _ = queue.flush();
                return;
            }
        }
    }

    fn push(&self, event: TargetEvent) {
        self.shared.push(&self.waker, event);
    }

    fn position(&self, x: f64, y: f64) -> Position {
        let scale = self.shared.scale();
        Position {
            x: x as f32 * scale,
            y: y as f32 * scale,
        }
    }

    /// The commands the window queued: drags to start.
    fn commands(&mut self) {
        let drags = std::mem::take(
            &mut *self
                .shared
                .commands
                .lock()
                .unwrap_or_else(|e| e.into_inner()),
        );
        for data in drags {
            if !self.start_drag(data) {
                self.shared.end(&self.waker, SourceEnd::Cancelled);
            }
        }
    }

    fn start_drag(&mut self, data: DragData) -> bool {
        let (Some(manager), Some(device), Some(serial)) = (
            self.manager.as_ref(),
            self.device.as_ref(),
            self.press_serial,
        ) else {
            log::debug!("Wayland: no button press to start a drag from");
            return false;
        };
        if let Some(old) = self.source.take() {
            old.source.destroy();
        }
        let source = manager.create_data_source(&self.qh, ());
        for (mime, _) in &data.formats {
            source.offer(mime.clone());
        }
        if source.version() >= 3 {
            // `drag->exec(Qt::CopyAction)`.
            source.set_actions(DndAction::Copy);
        }
        // Qt gives no picture (no `QDrag::setPixmap`): the cursor alone.
        device.start_drag(Some(&source), &self.surface, None, serial);
        log::debug!("Wayland: drag started with {:?}", data.mime_types());
        self.source = Some(Outgoing {
            source,
            data: Arc::new(data),
            over_own: false,
        });
        true
    }

    fn source_done(&mut self, end: SourceEnd) {
        log::debug!("Wayland: the window's drag ended: {end:?}");
        if let Some(out) = self.source.take() {
            out.source.destroy();
        }
        self.shared.end(&self.waker, end);
    }

    /// Accepts the drag (or refuses it) for where it now is.
    fn accept(&mut self) {
        let accepting = self.shared.accepting.load(Ordering::Relaxed);
        let Some(inc) = self.incoming.as_mut() else {
            return;
        };
        let Some(offer) = inc.offer.as_ref() else {
            return;
        };
        let mime = inc
            .types
            .iter()
            .find(|t| CLIENT_FORMATS.contains(&t.as_str()) || *t == URI_LIST)
            .filter(|_| accepting)
            .cloned();
        if mime == inc.accepted {
            return;
        }
        offer.accept(inc.serial, mime.clone());
        if offer.version() >= 3 {
            let action = if mime.is_some() {
                DndAction::Copy
            } else {
                DndAction::empty()
            };
            offer.set_actions(action, action);
        }
        inc.accepted = mime;
    }

    fn enter(
        &mut self,
        serial: u32,
        surface: &WlSurface,
        x: f64,
        y: f64,
        offer: Option<WlDataOffer>,
    ) {
        self.leave_quietly();
        if surface.id() != self.surface.id() {
            // Another window of the client (Live, a dialog): not a drop
            // target, as in the C++ client.
            if let Some(offer) = offer {
                self.offers.remove(&offer.id());
                offer.destroy();
            }
            return;
        }
        let types = offer
            .as_ref()
            .and_then(|o| self.offers.get(&o.id()).cloned())
            .unwrap_or_default();
        let own = self.source.is_some();
        let at = self.position(x, y);
        log::debug!("Wayland: drag entered the window (own {own}, {types:?})");
        self.incoming = Some(Incoming {
            offer: offer.clone(),
            serial,
            types: types.clone(),
            at,
            own,
            accepted: None,
        });
        self.push(TargetEvent::Enter {
            formats: types.clone(),
            own,
        });
        self.push(TargetEvent::Over(at));
        self.accept();
        // Files are read as soon as they are known (winit's HoveredFile):
        // the window shows them while the drag is over it.
        let files_only = types.iter().any(|t| t == URI_LIST)
            && !types.iter().any(|t| CLIENT_FORMATS.contains(&t.as_str()));
        if files_only && !own {
            if let Some(offer) = offer.as_ref() {
                if let Some(rx) = self.receive(offer, URI_LIST) {
                    let shared = self.shared.clone();
                    let waker = self.waker.clone();
                    std::thread::spawn(move || {
                        if let Ok(Some(data)) = rx.recv_timeout(DATA_WAIT) {
                            let paths = crate::uri_list_paths(&data);
                            if !paths.is_empty() {
                                shared.push(&waker, TargetEvent::Files(paths));
                            }
                        }
                    });
                }
            }
        }
    }

    /// Forgets the drag over the window without telling it (a new `enter`
    /// replaces the old one).
    fn leave_quietly(&mut self) {
        if let Some(inc) = self.incoming.take() {
            if let Some(offer) = inc.offer {
                self.offers.remove(&offer.id());
                offer.destroy();
            }
        }
    }

    /// Asks the source for one format; the bytes come on the receiver once
    /// the source closed its end (`None` on a read error).
    fn receive(&self, offer: &WlDataOffer, mime: &str) -> Option<mpsc::Receiver<Option<Vec<u8>>>> {
        let (reader, writer) = std::io::pipe().ok()?;
        offer.receive(mime.to_string(), writer.as_fd());
        // The source must hear the request before we wait on it, and our
        // copy of the write end must be closed for the read to end.
        let _ = self.conn.flush();
        drop(writer);
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("caspar-dnd-read".into())
            .spawn(move || {
                let mut reader = reader;
                let mut data = Vec::new();
                let read = reader.read_to_end(&mut data).ok().map(|_| data);
                let _ = tx.send(read);
            })
            .ok()?;
        Some(rx)
    }

    fn drop_here(&mut self) {
        let Some(inc) = self.incoming.take() else {
            return;
        };
        log::debug!("Wayland: dropped on the window (own {})", inc.own);
        let Some(offer) = inc.offer.clone() else {
            return;
        };
        self.offers.remove(&offer.id());
        if inc.own {
            let data = self
                .source
                .as_mut()
                .map(|out| {
                    out.over_own = true;
                    (*out.data).clone()
                })
                .unwrap_or_default();
            self.push(TargetEvent::Drop {
                at: inc.at,
                data,
                own: true,
            });
        } else {
            let wanted: Vec<String> = inc
                .types
                .iter()
                .filter(|t| CLIENT_FORMATS.contains(&t.as_str()) || *t == URI_LIST)
                .cloned()
                .collect();
            let pending: Vec<_> = wanted
                .iter()
                .filter_map(|m| self.receive(&offer, m).map(|rx| (m.clone(), rx)))
                .collect();
            let until = Instant::now() + DATA_WAIT;
            let mut data = DragData::default();
            for (mime, rx) in pending {
                let left = until.saturating_duration_since(Instant::now());
                match rx.recv_timeout(left) {
                    Ok(Some(bytes)) => data.set(&mime, bytes),
                    _ => log::debug!("Wayland: no {mime} from the drag's source"),
                }
            }
            let files = data
                .get(URI_LIST)
                .map(crate::uri_list_paths)
                .unwrap_or_default();
            data.formats.retain(|(m, _)| m != URI_LIST);
            if !files.is_empty() {
                self.push(TargetEvent::Files(files));
            }
            self.push(TargetEvent::Drop {
                at: inc.at,
                data,
                own: false,
            });
        }
        if inc.accepted.is_some() && offer.version() >= 3 {
            offer.finish();
        }
        offer.destroy();
    }
}

impl Dispatch<WlRegistry, ()> for State {
    fn event(
        state: &mut Self,
        registry: &WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = event
        else {
            return;
        };
        match interface.as_str() {
            "wl_seat" if state.seat.is_none() => {
                state.seat = Some(registry.bind::<WlSeat, _, _>(name, version.min(5), qh, ()));
            }
            "wl_data_device_manager" if state.manager.is_none() => {
                state.manager =
                    Some(registry.bind::<WlDataDeviceManager, _, _>(name, version.min(3), qh, ()));
            }
            _ => return,
        }
        if let (Some(manager), Some(seat), None) = (&state.manager, &state.seat, &state.device) {
            state.device = Some(manager.get_data_device(seat, qh, ()));
        }
    }
}

impl Dispatch<WlSeat, ()> for State {
    fn event(
        state: &mut Self,
        seat: &WlSeat,
        event: wl_seat::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(caps),
        } = event
        {
            // A seat loses its pointer when the last mouse goes, and gets a
            // new one when one comes back: the old `wl_pointer` hears nothing
            // after that.
            if caps.contains(wl_seat::Capability::Pointer) {
                if state.pointer.is_none() {
                    state.pointer = Some(seat.get_pointer(qh, ()));
                }
            } else if let Some(pointer) = state.pointer.take() {
                if pointer.version() >= 3 {
                    pointer.release();
                }
                state.press_serial = None;
            }
        }
    }
}

impl Dispatch<WlPointer, ()> for State {
    fn event(
        state: &mut Self,
        _: &WlPointer,
        event: wl_pointer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_pointer::Event::Button {
            serial,
            state: WEnum::Value(wl_pointer::ButtonState::Pressed),
            ..
        } = event
        {
            state.press_serial = Some(serial);
        }
    }
}

impl Dispatch<WlDataDeviceManager, ()> for State {
    fn event(
        _: &mut Self,
        _: &WlDataDeviceManager,
        _: wl_data_device_manager::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WlDataDevice, ()> for State {
    fn event(
        state: &mut Self,
        _: &WlDataDevice,
        event: wl_data_device::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_data_device::Event::DataOffer { id } => {
                state.offers.insert(id.id(), Vec::new());
            }
            wl_data_device::Event::Enter {
                serial,
                surface,
                x,
                y,
                id,
            } => state.enter(serial, &surface, x, y, id),
            wl_data_device::Event::Motion { x, y, .. } => {
                let at = state.position(x, y);
                if let Some(inc) = state.incoming.as_mut() {
                    inc.at = at;
                    state.push(TargetEvent::Over(at));
                    state.accept();
                }
            }
            wl_data_device::Event::Leave => {
                if state.incoming.is_some() {
                    state.leave_quietly();
                    state.push(TargetEvent::Leave);
                }
            }
            wl_data_device::Event::Drop => state.drop_here(),
            wl_data_device::Event::Selection { id: Some(offer) } => {
                // The clipboard is smithay-clipboard's business: an offer
                // that is the selection (never a drag's) is let go.
                state.offers.remove(&offer.id());
                offer.destroy();
            }
            _ => {}
        }
    }

    event_created_child!(State, WlDataDevice, [
        wl_data_device::EVT_DATA_OFFER_OPCODE => (WlDataOffer, ()),
    ]);
}

impl Dispatch<WlDataOffer, ()> for State {
    fn event(
        state: &mut Self,
        offer: &WlDataOffer,
        event: wl_data_offer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_data_offer::Event::Offer { mime_type } = event {
            if let Some(types) = state.offers.get_mut(&offer.id()) {
                types.push(mime_type);
            }
        }
    }
}

impl Dispatch<WlDataSource, ()> for State {
    fn event(
        state: &mut Self,
        source: &WlDataSource,
        event: wl_data_source::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let ours = state.source.as_ref().is_some_and(|o| &o.source == source);
        match event {
            wl_data_source::Event::Send { mime_type, fd } => {
                let Some(out) = state.source.as_ref().filter(|_| ours) else {
                    return;
                };
                let data = out.data.clone();
                // Written on a thread of its own: a slow reader must not
                // hold up the drag.
                let _ = std::thread::Builder::new()
                    .name("caspar-dnd-write".into())
                    .spawn(move || write_format(&data, &mime_type, fd));
            }
            wl_data_source::Event::Cancelled => {
                if ours {
                    state.source_done(SourceEnd::Cancelled);
                } else {
                    source.destroy();
                }
            }
            wl_data_source::Event::DndFinished if ours => {
                let over_own = state.source.as_ref().is_some_and(|o| o.over_own);
                state.source_done(if over_own {
                    SourceEnd::OverOwnWindow
                } else {
                    SourceEnd::Dropped
                });
            }
            // `dnd_drop_performed` and `target`/`action` only say how far
            // the drag got; `dnd_finished` or `cancelled` ends it.
            _ => {}
        }
    }
}

impl Dispatch<WlCallback, Wake> for State {
    fn event(
        state: &mut Self,
        _: &WlCallback,
        event: wl_callback::Event,
        _: &Wake,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_callback::Event::Done { .. } = event {
            state.commands();
        }
    }
}

fn write_format(data: &DragData, mime: &str, fd: OwnedFd) {
    let mut file = std::fs::File::from(fd);
    if let Some(bytes) = data.get(mime) {
        if let Err(e) = file.write_all(bytes) {
            log::debug!("Wayland: writing {mime} to the drop target: {e}");
        }
    }
}

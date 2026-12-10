//! X11: XDND 5 beside winit, as Qt's xcb plugin speaks it (`QXcbDrag`,
//! `QXcbDrop`, `QXcbMime`).
//!
//! winit's window already says `XdndAware`, but winit reads only
//! `text/uri-list`. The backend puts an `XdndProxy` on winit's window that
//! points to a window of its own, so every XDND message for the client's
//! window comes here (Qt's source follows `XdndProxy`, and reads the
//! version from the proxy's `XdndAware`). Files from a file manager are read
//! here too and handed on as [`TargetEvent::Files`].
//!
//! As a source the backend does what `QXcbDrag::move` does, but without
//! grabbing the pointer: the button went down in winit's window, so winit
//! holds the implicit grab and keeps hearing the motion and the release,
//! which is what lets the window's own drag go on underneath. The backend
//! follows the pointer with `QueryPointer` every 10 ms, finds the
//! `XdndAware` window under it, and talks to it.
//!
//! Everything runs on one thread with its own connection. The window's side
//! wakes it with a client message to the proxy window.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    AtomEnum, ClientMessageEvent, ConnectionExt as _, CreateWindowAux, EventMask, KeyButMask,
    PropMode, Property, SelectionNotifyEvent, SelectionRequestEvent, Window, WindowClass,
};
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;
use x11rb::{COPY_DEPTH_FROM_PARENT, CURRENT_TIME, NONE};

use crate::xdnd::{self, Atoms, Message, Out, Source, Under};
use crate::{DragData, Position, SourceEnd, TargetEvent, Waker, CLIENT_FORMATS, URI_LIST};

/// How often the pointer is looked at during a drag (Qt moves on every
/// motion event; 10 ms is under a 60 Hz frame).
const POLL: Duration = Duration::from_millis(10);
/// How long a target may take to read a drop
/// (`QXcbDrag::XdndDropTransactionTimeout`, 600 s, is for slow targets; a
/// rundown reads at once).
const FINISH_WAIT: Duration = Duration::from_secs(5);
/// How long a drop waits for the source's data.
const DATA_WAIT: Duration = Duration::from_secs(3);

pub struct Backend {
    conn: Arc<RustConnection>,
    proxy: Window,
    wake: u32,
    shared: Arc<Shared>,
}

#[derive(Default)]
struct Shared {
    events: Mutex<Vec<TargetEvent>>,
    commands: Mutex<Vec<Command>>,
    accepting: AtomicBool,
    dragging: AtomicBool,
    end: Mutex<Option<SourceEnd>>,
    stop: AtomicBool,
}

enum Command {
    Drag(DragData),
}

struct Names {
    xdnd: Atoms,
    aware: u32,
    proxy: u32,
    type_list: u32,
    selection: u32,
    targets: u32,
    incr: u32,
    wake: u32,
}

impl Backend {
    pub fn attach(window: raw_window_handle::RawWindowHandle, waker: Waker) -> Option<Self> {
        let window = match window {
            raw_window_handle::RawWindowHandle::Xlib(h) => h.window as u32,
            raw_window_handle::RawWindowHandle::Xcb(h) => h.window.get(),
            _ => return None,
        };
        let (conn, screen) = x11rb::connect(None).ok()?;
        let root = conn.setup().roots.get(screen)?.root;
        let names = intern(&conn).ok()?;
        let proxy = conn.generate_id().ok()?;
        conn.create_window(
            COPY_DEPTH_FROM_PARENT,
            proxy,
            root,
            -100,
            -100,
            1,
            1,
            0,
            WindowClass::INPUT_ONLY,
            x11rb::COPY_FROM_PARENT,
            &CreateWindowAux::new()
                .override_redirect(1)
                .event_mask(EventMask::PROPERTY_CHANGE),
        )
        .ok()?;
        // XDND: the proxy names itself, and says the version (Qt reads it
        // from the proxy).
        conn.change_property32(
            PropMode::REPLACE,
            proxy,
            names.proxy,
            AtomEnum::WINDOW,
            &[proxy],
        )
        .ok()?;
        conn.change_property32(
            PropMode::REPLACE,
            proxy,
            names.aware,
            AtomEnum::ATOM,
            &[xdnd::VERSION],
        )
        .ok()?;
        conn.change_property32(
            PropMode::REPLACE,
            window,
            names.proxy,
            AtomEnum::WINDOW,
            &[proxy],
        )
        .ok()?;
        conn.change_property32(
            PropMode::REPLACE,
            window,
            names.aware,
            AtomEnum::ATOM,
            &[xdnd::VERSION],
        )
        .ok()?;
        conn.flush().ok()?;
        let conn = Arc::new(conn);
        let shared = Arc::new(Shared::default());
        shared.accepting.store(true, Ordering::Relaxed);
        let wake = names.wake;
        let worker = Worker {
            conn: conn.clone(),
            root,
            window,
            proxy,
            names,
            shared: shared.clone(),
            waker,
            atom_names: HashMap::new(),
            incoming: None,
            source: None,
            escape: None,
        };
        std::thread::Builder::new()
            .name("caspar-dnd".into())
            .spawn(move || worker.run())
            .ok()?;
        log::debug!(
            "Drag and drop with other programs: XDND on window {window:#x}, proxy {proxy:#x}"
        );
        Some(Self {
            conn,
            proxy,
            wake,
            shared,
        })
    }

    fn wake(&self) {
        let event = ClientMessageEvent::new(32, self.proxy, self.wake, [0u32; 5]);
        let _ = self
            .conn
            .send_event(false, self.proxy, EventMask::NO_EVENT, event);
        let _ = self.conn.flush();
    }

    pub fn take_events(&mut self) -> Vec<TargetEvent> {
        std::mem::take(&mut *self.shared.events.lock().unwrap_or_else(|e| e.into_inner()))
    }

    pub fn set_accepting(&mut self, accept: bool) {
        self.shared.accepting.store(accept, Ordering::Relaxed);
    }

    pub fn start_drag(&mut self, data: DragData) -> bool {
        if self.shared.dragging.swap(true, Ordering::AcqRel) {
            return false;
        }
        self.shared
            .commands
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(Command::Drag(data));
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
    }
}

fn intern(conn: &RustConnection) -> Result<Names, Box<dyn std::error::Error>> {
    let atom = |name: &str| -> Result<u32, Box<dyn std::error::Error>> {
        Ok(conn.intern_atom(false, name.as_bytes())?.reply()?.atom)
    };
    Ok(Names {
        xdnd: Atoms {
            enter: atom("XdndEnter")?,
            position: atom("XdndPosition")?,
            status: atom("XdndStatus")?,
            leave: atom("XdndLeave")?,
            drop: atom("XdndDrop")?,
            finished: atom("XdndFinished")?,
            action_copy: atom("XdndActionCopy")?,
        },
        aware: atom("XdndAware")?,
        proxy: atom("XdndProxy")?,
        type_list: atom("XdndTypeList")?,
        selection: atom("XdndSelection")?,
        targets: atom("TARGETS")?,
        incr: atom("INCR")?,
        wake: atom("_CASPAR_DND_WAKE")?,
    })
}

/// A drag from another program over the window.
struct Incoming {
    source: Window,
    /// The window the messages were about (winit's): XdndStatus names it.
    target: Window,
    /// MIME type and atom, as offered.
    types: Vec<(String, u32)>,
    at: Position,
    /// Asked for `text/uri-list` already.
    asked_files: bool,
    drop: Option<Reading>,
}

/// Reading a drop's data: one `ConvertSelection` per format.
struct Reading {
    /// Property atom -> (MIME type, data so far, INCR in progress).
    pending: HashMap<u32, (String, Vec<u8>, bool)>,
    data: DragData,
    since: Instant,
}

struct Outgoing {
    source: Source,
    data: DragData,
    /// Atom -> index into `data.formats`.
    atoms: Vec<(u32, usize)>,
    dropped_at: Option<Instant>,
}

struct Worker {
    conn: Arc<RustConnection>,
    root: Window,
    window: Window,
    proxy: Window,
    names: Names,
    shared: Arc<Shared>,
    waker: Waker,
    atom_names: HashMap<u32, String>,
    incoming: Option<Incoming>,
    source: Option<Outgoing>,
    /// The key that sends Escape, looked up at the first drag.
    escape: Option<u8>,
}

type Res<T = ()> = Result<T, Box<dyn std::error::Error>>;

impl Worker {
    fn run(mut self) {
        if let Err(e) = self.serve() {
            log::warn!("Drag and drop with other programs stopped: {e}");
        }
    }

    fn serve(&mut self) -> Res {
        loop {
            if self.shared.stop.load(Ordering::Acquire) {
                return Ok(());
            }
            let busy =
                self.source.is_some() || self.incoming.as_ref().is_some_and(|i| i.drop.is_some());
            if busy {
                while let Some(event) = self.conn.poll_for_event()? {
                    self.event(event)?;
                }
                self.commands()?;
                self.tick()?;
                std::thread::sleep(POLL);
            } else {
                let event = self.conn.wait_for_event()?;
                self.event(event)?;
                while let Some(event) = self.conn.poll_for_event()? {
                    self.event(event)?;
                }
                self.commands()?;
            }
            self.conn.flush()?;
        }
    }

    fn push(&self, event: TargetEvent) {
        self.shared
            .events
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(event);
        (self.waker)();
    }

    fn atom_name(&mut self, atom: u32) -> Res<String> {
        if let Some(n) = self.atom_names.get(&atom) {
            return Ok(n.clone());
        }
        let name =
            String::from_utf8_lossy(&self.conn.get_atom_name(atom)?.reply()?.name).into_owned();
        self.atom_names.insert(atom, name.clone());
        Ok(name)
    }

    fn atom(&mut self, name: &str) -> Res<u32> {
        if let Some((a, _)) = self.atom_names.iter().find(|(_, n)| *n == name) {
            return Ok(*a);
        }
        let a = self.conn.intern_atom(false, name.as_bytes())?.reply()?.atom;
        self.atom_names.insert(a, name.to_string());
        Ok(a)
    }

    fn send(&self, to: Window, window: Window, message: &Message) -> Res {
        let (kind, l) = message.encode(&self.names.xdnd);
        let event = ClientMessageEvent::new(32, window, kind, l);
        self.conn
            .send_event(false, to, EventMask::NO_EVENT, event)?;
        Ok(())
    }

    fn event(&mut self, event: Event) -> Res {
        match event {
            Event::ClientMessage(e) if e.format == 32 => {
                if e.type_ == self.names.wake {
                    return Ok(());
                }
                if let Some(m) = Message::decode(&self.names.xdnd, e.type_, e.data.as_data32()) {
                    self.message(e.window, m)?;
                }
            }
            Event::SelectionRequest(e) => self.selection_request(&e)?,
            Event::SelectionNotify(e) => self.selection_notify(&e)?,
            Event::PropertyNotify(e)
                if e.state == Property::NEW_VALUE && e.window == self.proxy =>
            {
                self.incr_chunk(e.atom)?;
            }
            _ => {}
        }
        Ok(())
    }

    fn message(&mut self, window: Window, m: Message) -> Res {
        match m {
            Message::Enter {
                source,
                more,
                types,
                ..
            } => {
                let atoms = if more {
                    self.conn
                        .get_property(false, source, self.names.type_list, AtomEnum::ATOM, 0, 1024)?
                        .reply()?
                        .value32()
                        .map(|v| v.collect())
                        .unwrap_or(types)
                } else {
                    types
                };
                let mut named = Vec::new();
                for a in atoms {
                    named.push((self.atom_name(a)?, a));
                }
                let formats = named.iter().map(|(n, _)| n.clone()).collect();
                self.incoming = Some(Incoming {
                    source,
                    target: window,
                    types: named,
                    at: Position::default(),
                    asked_files: false,
                    drop: None,
                });
                self.push(TargetEvent::Enter {
                    formats,
                    own: false,
                });
            }
            Message::Position { source, x, y, .. } => {
                let Some(inc) = self.incoming.as_mut().filter(|i| i.source == source) else {
                    return Ok(());
                };
                let t = self
                    .conn
                    .translate_coordinates(self.root, self.window, x, y)?
                    .reply()?;
                inc.at = Position {
                    x: f32::from(t.dst_x),
                    y: f32::from(t.dst_y),
                };
                let at = inc.at;
                let takes = inc
                    .types
                    .iter()
                    .any(|(n, _)| CLIENT_FORMATS.contains(&n.as_str()) || n == URI_LIST);
                let ask_files = !inc.asked_files
                    && inc.types.iter().any(|(n, _)| n == URI_LIST)
                    && !inc
                        .types
                        .iter()
                        .any(|(n, _)| CLIENT_FORMATS.contains(&n.as_str()));
                if ask_files {
                    inc.asked_files = true;
                    let uri = self.atom(URI_LIST)?;
                    let prop = self.atom("_CASPAR_DND_FILES")?;
                    self.conn.convert_selection(
                        self.proxy,
                        self.names.selection,
                        uri,
                        prop,
                        CURRENT_TIME,
                    )?;
                }
                let target = self.incoming.as_ref().map_or(window, |i| i.target);
                self.push(TargetEvent::Over(at));
                let accept = takes && self.shared.accepting.load(Ordering::Relaxed);
                self.send(
                    source,
                    source,
                    &Message::Status {
                        target,
                        accept,
                        action: self.names.xdnd.action_copy,
                    },
                )?;
            }
            Message::Leave { source } => {
                if self.incoming.as_ref().is_some_and(|i| i.source == source) {
                    self.incoming = None;
                    self.push(TargetEvent::Leave);
                }
            }
            Message::Drop { source, time } => {
                let Some(types) = self
                    .incoming
                    .as_ref()
                    .filter(|i| i.source == source)
                    .map(|i| i.types.clone())
                else {
                    return Ok(());
                };
                let mut pending = HashMap::new();
                for (i, (name, atom)) in types.iter().enumerate() {
                    if !(CLIENT_FORMATS.contains(&name.as_str()) || name == URI_LIST) {
                        continue;
                    }
                    let prop = self.atom(&format!("_CASPAR_DND_{i}"))?;
                    self.conn.convert_selection(
                        self.proxy,
                        self.names.selection,
                        *atom,
                        prop,
                        time,
                    )?;
                    pending.insert(prop, (name.clone(), Vec::new(), false));
                }
                if let Some(inc) = self.incoming.as_mut() {
                    inc.drop = Some(Reading {
                        pending,
                        data: DragData::default(),
                        since: Instant::now(),
                    });
                }
                self.finish_drop_if_read()?;
            }
            Message::Status { .. } | Message::Finished { .. } => {
                if let Some(out) = self.source.as_mut() {
                    let outs = out.source.message(&m, &self.names.xdnd);
                    self.run_outs(outs)?;
                }
            }
        }
        Ok(())
    }

    fn selection_notify(&mut self, e: &SelectionNotifyEvent) -> Res {
        if e.requestor != self.proxy || e.selection != self.names.selection {
            return Ok(());
        }
        let files = self.atom("_CASPAR_DND_FILES")?;
        if e.property == files {
            let reply = self
                .conn
                .get_property(true, self.proxy, files, AtomEnum::ANY, 0, u32::MAX / 4)?
                .reply()?;
            let paths = uri_list_paths(&reply.value);
            if !paths.is_empty() {
                self.push(TargetEvent::Files(paths));
            }
            return Ok(());
        }
        let Some(reading) = self.incoming.as_mut().and_then(|i| i.drop.as_mut()) else {
            return Ok(());
        };
        if e.property == NONE {
            // A format the source would not give: forget the one asked for
            // with this target.
            let target = e.target;
            let name = self.atom_name(target)?;
            if let Some(reading) = self.incoming.as_mut().and_then(|i| i.drop.as_mut()) {
                reading.pending.retain(|_, (n, _, _)| *n != name);
            }
            return self.finish_drop_if_read();
        }
        if !reading.pending.contains_key(&e.property) {
            return Ok(());
        }
        let reply = self
            .conn
            .get_property(true, self.proxy, e.property, AtomEnum::ANY, 0, u32::MAX / 4)?
            .reply()?;
        let Some(reading) = self.incoming.as_mut().and_then(|i| i.drop.as_mut()) else {
            return Ok(());
        };
        if reply.type_ == self.names.incr {
            // The data comes in pieces, each a new value of the property.
            if let Some(slot) = reading.pending.get_mut(&e.property) {
                slot.2 = true;
            }
            return Ok(());
        }
        if let Some((name, _, _)) = reading.pending.remove(&e.property) {
            reading.data.set(&name, reply.value);
        }
        self.finish_drop_if_read()
    }

    fn incr_chunk(&mut self, prop: u32) -> Res {
        let incr = self
            .incoming
            .as_ref()
            .and_then(|i| i.drop.as_ref())
            .and_then(|r| r.pending.get(&prop))
            .is_some_and(|p| p.2);
        if !incr {
            return Ok(());
        }
        let reply = self
            .conn
            .get_property(true, self.proxy, prop, AtomEnum::ANY, 0, u32::MAX / 4)?
            .reply()?;
        let Some(reading) = self.incoming.as_mut().and_then(|i| i.drop.as_mut()) else {
            return Ok(());
        };
        if reply.value.is_empty() {
            if let Some((name, data, _)) = reading.pending.remove(&prop) {
                reading.data.set(&name, data);
            }
            return self.finish_drop_if_read();
        }
        if let Some(slot) = reading.pending.get_mut(&prop) {
            slot.1.extend_from_slice(&reply.value);
        }
        Ok(())
    }

    fn finish_drop_if_read(&mut self) -> Res {
        let done = self
            .incoming
            .as_ref()
            .and_then(|i| i.drop.as_ref())
            .is_some_and(|r| r.pending.is_empty() || r.since.elapsed() > DATA_WAIT);
        if !done {
            return Ok(());
        }
        let Some(mut inc) = self.incoming.take() else {
            return Ok(());
        };
        let Some(reading) = inc.drop.take() else {
            return Ok(());
        };
        let mut data = reading.data;
        let files = data.get(URI_LIST).map(uri_list_paths).unwrap_or_default();
        data.formats.retain(|(m, _)| m != URI_LIST);
        let accepted = !data.formats.is_empty() || !files.is_empty();
        if !files.is_empty() {
            self.push(TargetEvent::Files(files));
        }
        self.push(TargetEvent::Drop {
            at: inc.at,
            data,
            own: false,
        });
        self.send(
            inc.source,
            inc.source,
            &Message::Finished {
                target: inc.target,
                accepted,
                action: self.names.xdnd.action_copy,
            },
        )?;
        Ok(())
    }

    fn commands(&mut self) -> Res {
        let commands = std::mem::take(
            &mut *self
                .shared
                .commands
                .lock()
                .unwrap_or_else(|e| e.into_inner()),
        );
        for c in commands {
            match c {
                Command::Drag(data) => self.begin_drag(data)?,
            }
        }
        Ok(())
    }

    /// The keycode whose first symbol is Escape (XK_Escape).
    fn escape_key(&self) -> Res<Option<u8>> {
        let setup = self.conn.setup();
        let (min, max) = (setup.min_keycode, setup.max_keycode);
        let map = self
            .conn
            .get_keyboard_mapping(min, max - min + 1)?
            .reply()?;
        let per = usize::from(map.keysyms_per_keycode).max(1);
        Ok(map
            .keysyms
            .chunks(per)
            .position(|syms| syms.first() == Some(&0xff1b))
            .and_then(|i| u8::try_from(usize::from(min) + i).ok()))
    }

    fn begin_drag(&mut self, data: DragData) -> Res {
        if self.escape.is_none() {
            self.escape = self.escape_key()?;
        }
        let mut atoms = Vec::new();
        for (i, (mime, _)) in data.formats.iter().enumerate() {
            atoms.push((self.atom(mime)?, i));
        }
        let list: Vec<u32> = atoms.iter().map(|(a, _)| *a).collect();
        self.conn
            .set_selection_owner(self.proxy, self.names.selection, CURRENT_TIME)?;
        self.conn.change_property32(
            PropMode::REPLACE,
            self.proxy,
            self.names.type_list,
            AtomEnum::ATOM,
            &list,
        )?;
        log::debug!(
            "Drag left the window: offered to other programs as {}",
            data.mime_types().join(", ")
        );
        self.source = Some(Outgoing {
            source: Source::new(self.proxy, self.window, list),
            data,
            atoms,
            dropped_at: None,
        });
        Ok(())
    }

    /// One look at the pointer during a drag.
    fn tick(&mut self) -> Res {
        if let Some(inc) = self.incoming.as_ref() {
            if inc.drop.is_some() {
                self.finish_drop_if_read()?;
            }
        }
        let Some(out) = self.source.as_ref() else {
            return Ok(());
        };
        if out.source.dropped() {
            if out.dropped_at.is_some_and(|t| t.elapsed() > FINISH_WAIT) {
                let outs = self
                    .source
                    .as_mut()
                    .map(|o| o.source.give_up())
                    .unwrap_or_default();
                self.run_outs(outs)?;
            }
            return Ok(());
        }
        // Escape cancels, as `QBasicDrag` does. The keyboard is not grabbed
        // (the window keeps it), so its state is read like the pointer's.
        if let Some(key) = self.escape {
            let keys = self.conn.query_keymap()?.reply()?.keys;
            if keys[usize::from(key / 8)] & (1 << (key % 8)) != 0 {
                let outs = self
                    .source
                    .as_mut()
                    .map(|o| o.source.cancel())
                    .unwrap_or_default();
                return self.run_outs(outs);
            }
        }
        let pointer = self.conn.query_pointer(self.root)?.reply()?;
        let down = pointer.mask.contains(KeyButMask::BUTTON1);
        let under = self.under(pointer.child)?;
        let outs = match self.source.as_mut() {
            Some(o) => o.source.pointer(
                under,
                pointer.root_x,
                pointer.root_y,
                down,
                &self.names.xdnd,
            ),
            None => Vec::new(),
        };
        self.run_outs(outs)?;
        if let Some(o) = self.source.as_mut() {
            if o.source.dropped() && o.dropped_at.is_none() {
                o.dropped_at = Some(Instant::now());
            }
        }
        Ok(())
    }

    fn run_outs(&mut self, outs: Vec<Out>) -> Res {
        for o in outs {
            match o {
                Out::Send {
                    to,
                    window,
                    message,
                } => self.send(to, window, &message)?,
                Out::End(end) => {
                    log::debug!("Drag to other programs ended: {end:?}");
                    // Keep serving the data a little: some targets read
                    // after XdndFinished's sender has moved on. Qt keeps
                    // the transaction too.
                    self.source = None;
                    *self.shared.end.lock().unwrap_or_else(|e| e.into_inner()) = Some(end);
                    self.shared.dragging.store(false, Ordering::Release);
                    (self.waker)();
                }
            }
        }
        Ok(())
    }

    /// The `XdndAware` window under the pointer, from the root's child down
    /// (`QXcbDrag::findRealWindow`), and where its messages go.
    fn under(&mut self, mut window: Window) -> Res<Option<Under>> {
        for _ in 0..16 {
            if window == NONE {
                return Ok(None);
            }
            if let Some(version) = self.aware(window)? {
                let proxy = self.proxy_of(window)?;
                let version = match proxy {
                    Some(p) => self.aware(p)?.unwrap_or(version),
                    None => version,
                };
                return Ok(Some(Under {
                    window,
                    send_to: proxy.unwrap_or(window),
                    version,
                }));
            }
            window = self.conn.query_pointer(window)?.reply()?.child;
        }
        Ok(None)
    }

    fn aware(&self, window: Window) -> Res<Option<u32>> {
        let r = self
            .conn
            .get_property(false, window, self.names.aware, AtomEnum::ATOM, 0, 1)?
            .reply()?;
        Ok(r.value32().and_then(|mut v| v.next()))
    }

    /// `QXcbDrag::xdndProxy`: the window's `XdndProxy`, if the proxy names
    /// itself too.
    fn proxy_of(&self, window: Window) -> Res<Option<Window>> {
        let read = |w: Window| -> Res<Option<Window>> {
            let r = self
                .conn
                .get_property(false, w, self.names.proxy, AtomEnum::WINDOW, 0, 1)?
                .reply()?;
            Ok(r.value32()
                .and_then(|mut v| v.next())
                .filter(|&p| p != NONE))
        };
        match read(window)? {
            Some(p)
                if self.conn.get_window_attributes(p)?.reply().is_ok() && read(p)? == Some(p) =>
            {
                Ok(Some(p))
            }
            _ => Ok(None),
        }
    }

    /// Another program asks for the drag's data (`QXcbDrag::handleSelectionRequest`).
    fn selection_request(&mut self, e: &SelectionRequestEvent) -> Res {
        if e.selection != self.names.selection {
            return Ok(());
        }
        let property = if e.property == NONE {
            e.target
        } else {
            e.property
        };
        let mut answered = NONE;
        if let Some(out) = self.source.as_ref() {
            if e.target == self.names.targets {
                let list: Vec<u32> = out.atoms.iter().map(|(a, _)| *a).collect();
                self.conn.change_property32(
                    PropMode::REPLACE,
                    e.requestor,
                    property,
                    AtomEnum::ATOM,
                    &list,
                )?;
                answered = property;
            } else if let Some((_, i)) = out.atoms.iter().find(|(a, _)| *a == e.target) {
                let bytes = &out.data.formats[*i].1;
                self.conn.change_property8(
                    PropMode::REPLACE,
                    e.requestor,
                    property,
                    e.target,
                    bytes,
                )?;
                answered = property;
            }
        }
        let notify = SelectionNotifyEvent {
            response_type: x11rb::protocol::xproto::SELECTION_NOTIFY_EVENT,
            sequence: 0,
            time: e.time,
            requestor: e.requestor,
            selection: e.selection,
            target: e.target,
            property: answered,
        };
        self.conn
            .send_event(false, e.requestor, EventMask::NO_EVENT, notify)?;
        Ok(())
    }
}

/// The local files in a `text/uri-list` (`QUrl::toLocalFile` of each line
/// that is a `file:` URL; `#` lines are comments).
fn uri_list_paths(data: &[u8]) -> Vec<std::path::PathBuf> {
    String::from_utf8_lossy(crate::trim_nul(data))
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| l.strip_prefix("file://"))
        .map(|rest| {
            // file://host/path: the host is dropped (localhost or empty).
            let path = match rest.find('/') {
                Some(i) => &rest[i..],
                None => rest,
            };
            std::path::PathBuf::from(percent_decode(path))
        })
        .collect()
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(b) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(b);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uri_lists_become_local_paths() {
        let list = b"# from nautilus\r\nfile:///home/op/My%20Pictures/logo.png\r\nfile://localhost/tmp/a.jpg\r\nhttps://example.com/x.png\r\n";
        assert_eq!(
            uri_list_paths(list),
            vec![
                std::path::PathBuf::from("/home/op/My Pictures/logo.png"),
                std::path::PathBuf::from("/tmp/a.jpg"),
            ]
        );
        assert_eq!(percent_decode("a%2"), "a%2");
        assert_eq!(percent_decode("%41%"), "A%");
    }
}

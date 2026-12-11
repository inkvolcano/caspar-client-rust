//! Two windows of this process drag to each other over a real X server
//! (Xvfb in CI), the pointer driven with XTest: the same XDND messages a Qt
//! client exchanges with the Rust one. Without a display the tests pass
//! without doing anything.
#![cfg(all(unix, not(target_os = "macos")))]

use std::num::NonZeroU32;
use std::sync::Arc;
use std::time::{Duration, Instant};

use caspar_dnd::{DragData, OsDnd, SourceEnd, TargetEvent};
use raw_window_handle::{RawWindowHandle, XcbWindowHandle};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{ConnectionExt as _, CreateWindowAux, Window, WindowClass};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::rust_connection::RustConnection;

/// One test at a time: they share the pointer.
static POINTER: std::sync::Mutex<()> = std::sync::Mutex::new(());

struct Screen {
    conn: RustConnection,
    root: Window,
}

fn screen() -> Option<Screen> {
    if std::env::var("DISPLAY").map_or(true, |d| d.is_empty()) {
        eprintln!("no DISPLAY: skipped");
        return None;
    }
    let (conn, n) = x11rb::connect(None).ok()?;
    let root = conn.setup().roots[n].root;
    Some(Screen { conn, root })
}

impl Screen {
    fn window(&self, x: i16) -> Window {
        let w = self.conn.generate_id().unwrap();
        self.conn
            .create_window(
                x11rb::COPY_DEPTH_FROM_PARENT,
                w,
                self.root,
                x,
                0,
                200,
                200,
                0,
                WindowClass::INPUT_OUTPUT,
                x11rb::COPY_FROM_PARENT,
                &CreateWindowAux::new().override_redirect(1),
            )
            .unwrap();
        self.conn.map_window(w).unwrap();
        self.conn.flush().unwrap();
        w
    }

    fn pointer(&self, x: i16, y: i16) {
        self.conn
            .xtest_fake_input(6, 0, x11rb::CURRENT_TIME, self.root, x, y, 0)
            .unwrap();
        self.conn.flush().unwrap();
        std::thread::sleep(Duration::from_millis(30));
    }

    fn button(&self, down: bool) {
        let kind = if down { 4 } else { 5 };
        self.conn
            .xtest_fake_input(kind, 1, x11rb::CURRENT_TIME, self.root, 0, 0, 0)
            .unwrap();
        self.conn.flush().unwrap();
        std::thread::sleep(Duration::from_millis(30));
    }
}

fn attach(w: Window) -> OsDnd {
    let handle = RawWindowHandle::Xcb(XcbWindowHandle::new(NonZeroU32::new(w).unwrap()));
    OsDnd::attach_raw(handle, Arc::new(|| {})).expect("XDND attaches")
}

fn wait<T>(mut f: impl FnMut() -> Option<T>) -> Option<T> {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(5) {
        if let Some(t) = f() {
            return Some(t);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    None
}

#[test]
fn rows_go_from_one_window_to_the_other() {
    let _one = POINTER.lock().unwrap_or_else(|e| e.into_inner());
    let Some(s) = screen() else { return };
    let (a, b) = (s.window(0), s.window(400));
    let (mut target, mut source) = (attach(a), attach(b));
    std::thread::sleep(Duration::from_millis(100));

    let mut data = DragData::new(
        caspar_dnd::RUNDOWN_ITEM,
        "<items><item><type>SEPARATOR</type></item></items>",
    );
    data.set(caspar_dnd::RUNDOWN_CLONE, "1");
    s.pointer(450, 50);
    s.button(true);
    assert!(source.start_drag(data.clone()));
    for x in [400, 350, 300, 250, 190, 150, 120] {
        s.pointer(x, 60);
    }
    let mut seen = Vec::new();
    wait(|| {
        seen.extend(target.take_events());
        seen.iter()
            .any(|e| matches!(e, TargetEvent::Over(_)))
            .then_some(())
    })
    .expect("the drag came over the target");
    assert_eq!(
        seen[0],
        TargetEvent::Enter {
            formats: vec![
                caspar_dnd::RUNDOWN_ITEM.into(),
                caspar_dnd::RUNDOWN_CLONE.into()
            ],
            own: false
        }
    );
    s.button(false);
    let dropped = wait(|| {
        target.take_events().into_iter().find_map(|e| match e {
            TargetEvent::Drop { at, data, own } => Some((at, data, own)),
            _ => None,
        })
    })
    .expect("dropped on the target");
    assert_eq!(dropped.1, data);
    assert!(!dropped.2);
    // Where it was let go, not where the target last answered.
    assert_eq!((dropped.0.x, dropped.0.y), (120.0, 60.0));
    assert_eq!(wait(|| source.take_source_end()), Some(SourceEnd::Dropped));
    assert!(!source.dragging());
}

#[test]
fn let_go_over_its_own_window_is_its_own_drop() {
    let _one = POINTER.lock().unwrap_or_else(|e| e.into_inner());
    let Some(s) = screen() else { return };
    let (a, b) = (s.window(800), s.window(1200));
    let (mut other, mut source) = (attach(a), attach(b));
    std::thread::sleep(Duration::from_millis(100));
    s.pointer(1250, 50);
    s.button(true);
    assert!(source.start_drag(DragData::new(
        caspar_dnd::LIBRARY_ITEM,
        "<treeWidgetTool>,,x"
    )));
    // Over the other window and back.
    for x in [1100, 900, 850, 1000, 1150, 1250] {
        s.pointer(x, 60);
    }
    s.button(false);
    assert_eq!(
        wait(|| source.take_source_end()),
        Some(SourceEnd::OverOwnWindow)
    );
    let events = other.take_events();
    assert!(
        events.iter().any(|e| matches!(e, TargetEvent::Leave)),
        "{events:?}"
    );
    assert!(!events.iter().any(|e| matches!(e, TargetEvent::Drop { .. })));
}

// difference: dnd/x11-escape-read-keyboard-state
#[test]
fn escape_cancels_a_drag() {
    let _one = POINTER.lock().unwrap_or_else(|e| e.into_inner());
    let Some(s) = screen() else { return };
    let (a, b) = (s.window(0), s.window(400));
    let (mut target, mut source) = (attach(a), attach(b));
    std::thread::sleep(Duration::from_millis(100));
    s.pointer(450, 50);
    s.button(true);
    assert!(source.start_drag(DragData::new(caspar_dnd::RUNDOWN_ITEM, "<items/>")));
    for x in [350, 250, 150, 100] {
        s.pointer(x, 60);
    }
    // Escape (keycode from the server's map), then let go over the target.
    let setup = s.conn.setup();
    let map = s
        .conn
        .get_keyboard_mapping(setup.min_keycode, setup.max_keycode - setup.min_keycode + 1)
        .unwrap()
        .reply()
        .unwrap();
    let per = usize::from(map.keysyms_per_keycode);
    let esc = map
        .keysyms
        .chunks(per)
        .position(|k| k.first() == Some(&0xff1b))
        .unwrap() as u8
        + setup.min_keycode;
    s.conn
        .xtest_fake_input(2, esc, x11rb::CURRENT_TIME, s.root, 0, 0, 0)
        .unwrap();
    s.conn.flush().unwrap();
    assert_eq!(
        wait(|| source.take_source_end()),
        Some(SourceEnd::Cancelled)
    );
    s.conn
        .xtest_fake_input(3, esc, x11rb::CURRENT_TIME, s.root, 0, 0, 0)
        .unwrap();
    s.button(false);
    std::thread::sleep(Duration::from_millis(200));
    let events = target.take_events();
    assert!(
        events.iter().any(|e| matches!(e, TargetEvent::Leave)),
        "{events:?}"
    );
    assert!(!events.iter().any(|e| matches!(e, TargetEvent::Drop { .. })));
}

#[test]
fn an_x_error_from_another_program_does_not_end_drag_and_drop() {
    let _one = POINTER.lock().unwrap_or_else(|e| e.into_inner());
    let Some(s) = screen() else { return };
    let (a, b) = (s.window(0), s.window(400));
    let (mut target, mut source) = (attach(a), attach(b));
    std::thread::sleep(Duration::from_millis(100));

    // An XdndEnter whose type list lives on a window that is gone: reading
    // it is a BadWindow, which used to stop the worker for good.
    let atom = |n: &str| {
        s.conn
            .intern_atom(false, n.as_bytes())
            .unwrap()
            .reply()
            .unwrap()
            .atom
    };
    let proxy = s
        .conn
        .get_property(
            false,
            a,
            atom("XdndProxy"),
            x11rb::protocol::xproto::AtomEnum::WINDOW,
            0,
            1,
        )
        .unwrap()
        .reply()
        .unwrap()
        .value32()
        .and_then(|mut v| v.next())
        .expect("the target has a proxy");
    let gone = s.window(900);
    s.conn.destroy_window(gone).unwrap();
    let enter = x11rb::protocol::xproto::ClientMessageEvent::new(
        32,
        a,
        atom("XdndEnter"),
        [gone, (5 << 24) | 1, 0, 0, 0],
    );
    s.conn
        .send_event(
            false,
            proxy,
            x11rb::protocol::xproto::EventMask::NO_EVENT,
            enter,
        )
        .unwrap();
    s.conn.flush().unwrap();
    std::thread::sleep(Duration::from_millis(200));

    // A real drag still gets through.
    let data = DragData::new(caspar_dnd::LIBRARY_ITEM, "<treeWidgetTool>,,x");
    s.pointer(450, 50);
    s.button(true);
    assert!(source.start_drag(data.clone()));
    for x in [400, 300, 200, 150, 120] {
        s.pointer(x, 60);
    }
    std::thread::sleep(Duration::from_millis(200));
    s.button(false);
    let dropped = wait(|| {
        target.take_events().into_iter().find_map(|e| match e {
            TargetEvent::Drop { data, .. } => Some(data),
            _ => None,
        })
    });
    assert_eq!(dropped, Some(data));
    assert_eq!(wait(|| source.take_source_end()), Some(SourceEnd::Dropped));
}

#[test]
fn a_window_on_top_is_not_its_own() {
    let _one = POINTER.lock().unwrap_or_else(|e| e.into_inner());
    let Some(s) = screen() else { return };
    // Ours at 1600..1800; the other program's window is mapped later, so
    // it lies on top of ours from 1700.
    let ours = s.window(1600);
    let dnd = attach(ours);
    let _other = s.window(1700);
    std::thread::sleep(Duration::from_millis(100));
    s.pointer(1650, 50);
    assert_eq!(dnd.pointer_over_own_window(), Some(true));
    // Inside our rect, but the other window covers the spot.
    s.pointer(1750, 50);
    assert_eq!(dnd.pointer_over_own_window(), Some(false));
    s.pointer(10, 1000);
    assert_eq!(dnd.pointer_over_own_window(), Some(false));
}

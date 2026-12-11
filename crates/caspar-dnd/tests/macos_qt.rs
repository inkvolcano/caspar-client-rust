//! Drags between a Qt 6 window and a window with the macOS backend, both
//! ways, with the mouse driven by posted Quartz events; and the pasteboard
//! layout read and written by Qt's own pasteboard code (work item 420).
//!
//! The Qt side is `oracle/dnd_mac` (`dnd_peer`), which drags and takes
//! drops as the C++ client does. Set `CASPAR_QT_DND_PEER` to its path; without
//! it, or off macOS, the test passes without doing anything. The process
//! posting mouse events needs the Accessibility permission (GitHub's macOS
//! runners have it).
//!
//! AppKit wants the main thread, so this runs without libtest's harness.

#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
fn main() {
    mac::main();
}

#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
mod mac {
    use std::io::{BufRead, BufReader, Write};
    use std::process::{Child, ChildStdin, Command, Stdio};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::{channel, Receiver};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use caspar_dnd::{
        macos_pasteboard, qt_mac, DragData, OsDnd, SourceEnd, TargetEvent, LIBRARY_DATA_ITEM,
        LIBRARY_ITEM, RUNDOWN_CLONE, RUNDOWN_ITEM,
    };
    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, NSObjectProtocol, ProtocolObject};
    use objc2::{define_class, msg_send, MainThreadMarker, MainThreadOnly};
    use objc2_app_kit::{
        NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSEventMask,
        NSPasteboard, NSScreen, NSView, NSWindow, NSWindowDelegate, NSWindowStyleMask,
    };
    use objc2_foundation::{
        NSArray, NSDate, NSDefaultRunLoopMode, NSObject, NSPoint, NSRect, NSSize, NSString,
        NSUInteger,
    };

    // Quartz event services, for the mouse.
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CGPoint {
        x: f64,
        y: f64,
    }
    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGEventCreateMouseEvent(
            source: *const std::ffi::c_void,
            kind: u32,
            at: CGPoint,
            button: u32,
        ) -> *mut std::ffi::c_void;
        fn CGEventPost(tap: u32, event: *mut std::ffi::c_void);
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFRelease(cf: *const std::ffi::c_void);
    }
    const LEFT_DOWN: u32 = 1;
    const LEFT_UP: u32 = 2;
    const MOVED: u32 = 5;
    const LEFT_DRAGGED: u32 = 6;

    fn post(kind: u32, x: f64, y: f64) {
        // SAFETY: a mouse event with no source, posted then released once.
        unsafe {
            let e = CGEventCreateMouseEvent(std::ptr::null(), kind, CGPoint { x, y }, 0);
            if !e.is_null() {
                CGEventPost(0, e);
                CFRelease(e);
            }
        }
        std::thread::sleep(Duration::from_millis(15));
    }

    /// Drags with the button held from `from` to `to`, in 10 px steps.
    fn drag_line(from: (f64, f64), to: (f64, f64)) {
        let steps = (((to.0 - from.0).abs().max((to.1 - from.1).abs())) / 10.0)
            .ceil()
            .max(1.0);
        for i in 1..=steps as usize {
            let t = i as f64 / steps;
            post(
                LEFT_DRAGGED,
                from.0 + (to.0 - from.0) * t,
                from.1 + (to.1 - from.1) * t,
            );
        }
    }

    define_class!(
        // A view that takes the first click and is flipped, as winit's is.
        #[unsafe(super(NSView))]
        #[name = "CasparDndTestView"]
        struct TestView;

        impl TestView {
            #[unsafe(method(acceptsFirstMouse:))]
            fn accepts_first_mouse(&self, _event: Option<&objc2_app_kit::NSEvent>) -> bool {
                true
            }

            #[unsafe(method(isFlipped))]
            fn is_flipped(&self) -> bool {
                true
            }
        }
    );

    /// The file a drop on the window itself (not the view) carried, as
    /// winit's window delegate reads file drops.
    static FILE_DROPPED: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

    define_class!(
        // What winit does for files: the window, not the view, is registered
        // for them, and its delegate answers.
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "CasparDndTestWindowDelegate"]
        struct FileDelegate;

        unsafe impl NSObjectProtocol for FileDelegate {}
        unsafe impl NSWindowDelegate for FileDelegate {}

        impl FileDelegate {
            #[unsafe(method(draggingEntered:))]
            fn dragging_entered(&self, _sender: &AnyObject) -> NSUInteger {
                1
            }

            #[unsafe(method(prepareForDragOperation:))]
            fn prepare(&self, _sender: &AnyObject) -> bool {
                true
            }

            #[unsafe(method(performDragOperation:))]
            fn perform(&self, sender: &AnyObject) -> bool {
                // SAFETY: AppKit passes an `NSDraggingInfo`.
                let pasteboard: Retained<NSPasteboard> =
                    unsafe { msg_send![sender, draggingPasteboard] };
                let url = pasteboard
                    .stringForType(&NSString::from_str("public.file-url"))
                    .map(|s| s.to_string());
                *FILE_DROPPED.lock().unwrap() = url.clone();
                url.is_some()
            }
        }
    );

    /// Where things are, in global points from the main display's top-left.
    const RUST: (f64, f64, f64, f64) = (100.0, 150.0, 400.0, 300.0);
    const QT: (f64, f64, f64, f64) = (650.0, 150.0, 400.0, 300.0);
    // Off the window's vertical centre, so a y measured from the wrong edge shows.
    const RUST_IN: (f64, f64) = (300.0, 220.0);
    const BETWEEN: (f64, f64) = (575.0, 220.0);
    const QT_IN: (f64, f64) = (850.0, 220.0);

    struct Peer {
        child: Child,
        stdin: ChildStdin,
        lines: Receiver<String>,
    }

    impl Peer {
        fn start(path: &str) -> Peer {
            let mut child = Command::new(path)
                .args([QT.0, QT.1, QT.2, QT.3].map(|v| (v as i32).to_string()))
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
                .expect("dnd_peer starts");
            let stdin = child.stdin.take().unwrap();
            let stdout = child.stdout.take().unwrap();
            let (tx, lines) = channel();
            std::thread::spawn(move || {
                for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                    eprintln!("peer: {line}");
                    if tx.send(line).is_err() {
                        break;
                    }
                }
            });
            Peer {
                child,
                stdin,
                lines,
            }
        }

        fn send(&mut self, line: &str) {
            writeln!(self.stdin, "{line}").unwrap();
            self.stdin.flush().unwrap();
        }

        /// The next line starting with `prefix`, pumping AppKit meanwhile.
        fn wait(&self, ui: &mut Ui, prefix: &str, within: Duration) -> Option<String> {
            let end = Instant::now() + within;
            while Instant::now() < end {
                ui.pump(Duration::from_millis(10));
                while let Ok(line) = self.lines.try_recv() {
                    if line.starts_with(prefix) {
                        return Some(line);
                    }
                }
            }
            None
        }

        fn ask(&mut self, ui: &mut Ui, line: &str, prefix: &str) -> String {
            self.send(line);
            self.wait(ui, prefix, Duration::from_secs(5))
                .unwrap_or_else(|| panic!("dnd_peer did not answer {line:?}"))
        }
    }

    struct Ui {
        app: Retained<NSApplication>,
        dnd: OsDnd,
        events: Vec<TargetEvent>,
        /// The driver asks for the drag out to start (the pointer left).
        start: Arc<AtomicBool>,
        /// The drag out is going.
        started: Arc<AtomicBool>,
        outgoing: Option<DragData>,
    }

    impl Ui {
        fn pump(&mut self, for_: Duration) {
            let end = Instant::now() + for_;
            loop {
                let until = NSDate::dateWithTimeIntervalSinceNow(0.005);
                // SAFETY: the default run loop mode, a static AppKit string.
                let mode = unsafe { NSDefaultRunLoopMode };
                if let Some(event) = self.app.nextEventMatchingMask_untilDate_inMode_dequeue(
                    NSEventMask::Any,
                    Some(&until),
                    mode,
                    true,
                ) {
                    self.app.sendEvent(&event);
                }
                self.events.extend(self.dnd.take_events());
                if self.start.load(Ordering::Acquire) && !self.started.load(Ordering::Acquire) {
                    if let Some(data) = self.outgoing.take() {
                        let ok = self.dnd.start_drag(data);
                        eprintln!("start_drag: {ok}");
                        self.started.store(ok, Ordering::Release);
                    }
                }
                if Instant::now() >= end {
                    break;
                }
            }
        }

        /// Pumps until `driver` is done, then a little more.
        fn run(&mut self, driver: impl FnOnce(&AtomicBool, &AtomicBool) + Send + 'static) {
            self.start.store(false, Ordering::Release);
            self.started.store(false, Ordering::Release);
            self.events.clear();
            let _ = self.dnd.take_source_end();
            let (start, started) = (self.start.clone(), self.started.clone());
            let done = Arc::new(AtomicBool::new(false));
            let flag = done.clone();
            std::thread::spawn(move || {
                driver(&start, &started);
                flag.store(true, Ordering::Release);
            });
            let end = Instant::now() + Duration::from_secs(30);
            while !done.load(Ordering::Acquire) && Instant::now() < end {
                self.pump(Duration::from_millis(10));
            }
            self.pump(Duration::from_millis(500));
        }

        fn source_end(&mut self) -> Option<SourceEnd> {
            let end = Instant::now() + Duration::from_secs(3);
            while Instant::now() < end {
                if let Some(e) = self.dnd.take_source_end() {
                    return Some(e);
                }
                self.pump(Duration::from_millis(10));
            }
            None
        }
    }

    /// Presses in the Rust window, leaves it, has the window start its drag
    /// out, and lets go at `to`.
    fn drag_out_of_rust(to: (f64, f64)) -> impl FnOnce(&AtomicBool, &AtomicBool) + Send {
        move |start, started| {
            post(MOVED, RUST_IN.0, RUST_IN.1);
            std::thread::sleep(Duration::from_millis(200));
            post(LEFT_DOWN, RUST_IN.0, RUST_IN.1);
            drag_line(RUST_IN, BETWEEN);
            start.store(true, Ordering::Release);
            let end = Instant::now() + Duration::from_secs(3);
            while !started.load(Ordering::Acquire) && Instant::now() < end {
                std::thread::sleep(Duration::from_millis(10));
            }
            drag_line(BETWEEN, to);
            std::thread::sleep(Duration::from_millis(300));
            post(LEFT_UP, to.0, to.1);
        }
    }

    /// Presses in the Qt window and lets go in the Rust window.
    fn drag_out_of_qt(_: &AtomicBool, _: &AtomicBool) {
        post(MOVED, QT_IN.0, QT_IN.1);
        std::thread::sleep(Duration::from_millis(200));
        post(LEFT_DOWN, QT_IN.0, QT_IN.1);
        drag_line(QT_IN, (QT_IN.0 - 40.0, QT_IN.1));
        drag_line((QT_IN.0 - 40.0, QT_IN.1), RUST_IN);
        std::thread::sleep(Duration::from_millis(300));
        post(LEFT_UP, RUST_IN.0, RUST_IN.1);
    }

    fn hex(b: &[u8]) -> String {
        b.iter().map(|b| format!("{b:02x}")).collect()
    }

    fn peer_args(data: &DragData) -> String {
        data.formats
            .iter()
            .map(|(m, b)| format!("{m} {}", hex(b)))
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn drop_line(data: &DragData) -> String {
        let mut parts = vec!["drop".to_string()];
        parts.extend(data.formats.iter().map(|(m, b)| format!("{m}={}", hex(b))));
        parts.join(" ")
    }

    struct Checks(Vec<String>);

    impl Checks {
        fn eq<T: PartialEq + std::fmt::Debug>(&mut self, what: &str, got: T, want: T) {
            if got == want {
                eprintln!("ok: {what}");
            } else {
                let line = format!("FAILED: {what}\n   got: {got:?}\n  want: {want:?}");
                eprintln!("{line}");
                self.0.push(line);
            }
        }
    }

    fn rows() -> DragData {
        let mut d = DragData::new(
            RUNDOWN_ITEM,
            "<items><item><type>MOVIE</type><label>Ünïcode clip</label></item></items>",
        );
        d.set(RUNDOWN_CLONE, "1");
        d
    }

    pub fn main() {
        let Ok(peer_path) = std::env::var("CASPAR_QT_DND_PEER") else {
            eprintln!("CASPAR_QT_DND_PEER not set: skipped");
            return;
        };
        let mtm = MainThreadMarker::new().expect("main thread");
        let app = NSApplication::sharedApplication(mtm);
        app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
        app.finishLaunching();

        let screen_h = NSScreen::mainScreen(mtm).map_or(1080.0, |s| s.frame().size.height);
        let rect = NSRect::new(
            NSPoint::new(RUST.0, screen_h - RUST.1 - RUST.3),
            NSSize::new(RUST.2, RUST.3),
        );
        // SAFETY: a plain titled window, kept alive below.
        let window = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(mtm),
                rect,
                NSWindowStyleMask::Titled,
                NSBackingStoreType::Buffered,
                false,
            )
        };
        // SAFETY: the window is owned by `window` here.
        unsafe { window.setReleasedWhenClosed(false) };
        let view: Retained<TestView> = unsafe { msg_send![TestView::alloc(mtm), init] };
        window.setContentView(Some(&view));
        // SAFETY: `init` on a fresh `NSObject` subclass.
        let delegate: Retained<FileDelegate> = unsafe { msg_send![FileDelegate::alloc(mtm), init] };
        window.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
        window.registerForDraggedTypes(&NSArray::from_retained_slice(&[
            NSString::from_str("public.file-url"),
            NSString::from_str("NSFilenamesPboardType"),
        ]));
        window.makeKeyAndOrderFront(None);
        #[allow(deprecated)]
        app.activateIgnoringOtherApps(true);

        let handle =
            raw_window_handle::AppKitWindowHandle::new(std::ptr::NonNull::from(&*view).cast());
        let dnd = OsDnd::attach_raw(handle.into(), Arc::new(|| {})).expect("backend attaches");
        let mut ui = Ui {
            app,
            dnd,
            events: Vec::new(),
            start: Arc::new(AtomicBool::new(false)),
            started: Arc::new(AtomicBool::new(false)),
            outgoing: None,
        };
        let mut checks = Checks(Vec::new());

        let mut peer = Peer::start(&peer_path);
        peer.wait(&mut ui, "ready", Duration::from_secs(20))
            .expect("dnd_peer shows its window");
        ui.pump(Duration::from_millis(500));

        // 1. The pasteboard both ways through Qt's own pasteboard code.
        let data = rows();
        let _ = peer.ask(&mut ui, &format!("put {}", peer_args(&data)), "ok");
        ui.pump(Duration::from_millis(200));
        let mut qt_types = macos_pasteboard::general_types();
        qt_types.retain(|t| t.starts_with("com.trolltech."));
        let ours: Vec<String> = qt_mac::pasteboard_item(&data)
            .into_iter()
            .map(|(t, _)| t)
            .collect();
        checks.eq("Qt's pasteboard types are ours", qt_types, ours);
        checks.eq(
            "Qt's pasteboard reads as the rows",
            macos_pasteboard::read_general(),
            data.clone(),
        );
        let lib = DragData::new(LIBRARY_ITEM, "<treeWidgetVideo>,,AMB,,MOVIE");
        assert!(macos_pasteboard::write_general(&lib));
        checks.eq(
            "Qt reads our formats",
            peer.ask(&mut ui, "formats", "formats"),
            format!("formats {LIBRARY_ITEM}"),
        );
        checks.eq(
            "Qt reads our bytes",
            peer.ask(&mut ui, &format!("get {LIBRARY_ITEM}"), "data"),
            format!("data {}", hex(lib.get(LIBRARY_ITEM).unwrap())),
        );

        // 2. Rows from Qt into the Rust window.
        let _ = peer.ask(&mut ui, &format!("drag {}", peer_args(&data)), "ok");
        ui.run(drag_out_of_qt);
        let enters: Vec<_> = ui
            .events
            .iter()
            .filter_map(|e| match e {
                TargetEvent::Enter { formats, own } => Some((formats.clone(), *own)),
                _ => None,
            })
            .collect();
        checks.eq(
            "Qt rows enter with their formats",
            enters.first().cloned(),
            Some((
                vec![RUNDOWN_ITEM.to_string(), RUNDOWN_CLONE.to_string()],
                false,
            )),
        );
        let drops: Vec<_> = ui
            .events
            .iter()
            .filter_map(|e| match e {
                TargetEvent::Drop { data, own, at } => Some((data.clone(), *own, *at)),
                _ => None,
            })
            .collect();
        checks.eq(
            "Qt rows drop with their bytes",
            drops.first().map(|d| (d.0.clone(), d.1)),
            Some((data.clone(), false)),
        );
        if let Some((_, _, at)) = drops.first() {
            let scale = view.window().map_or(1.0, |w| w.backingScaleFactor()) as f32;
            let (x, y) = (at.x / scale, at.y / scale);
            let want = ((RUST_IN.0 - RUST.0) as f32, (RUST_IN.1 - RUST.1) as f32);
            checks.eq(
                "the drop is where the pointer was",
                (x - want.0).abs() < 3.0 && (y - want.1).abs() < 3.0,
                true,
            );
        }
        // The window answers every update and the drop with a copy, but
        // Qt 6.5.3's QDrag::exec still returns IgnoreAction for a drop in
        // another program: draggingSession:endedAtPoint:operation: only takes
        // the operation when no QDrag is current (qnsview_dragging.mm, "for
        // internal drag'n'drop, don't override the action"), and its QDrag is
        // current until exec returns. The C++ client sees the same for any
        // drop outside it. Traced on macos-15 at 935cf767.
        checks.eq(
            "Qt's exec ends as Qt 6.5.3 ends drops in other programs",
            peer.wait(&mut ui, "dragged", Duration::from_secs(3)),
            Some("dragged 0".to_string()),
        );

        // 3. Rows from the Rust window into Qt.
        ui.outgoing = Some(data.clone());
        ui.run(drag_out_of_rust(QT_IN));
        checks.eq(
            "Qt gets the rows",
            peer.wait(&mut ui, "drop", Duration::from_secs(3)),
            Some(drop_line(&data)),
        );
        checks.eq(
            "the drag out ends as dropped",
            ui.source_end(),
            Some(SourceEnd::Dropped),
        );

        // 4. A Library entry each way.
        let qt_lib = DragData::new(LIBRARY_ITEM, "<treeWidgetVideo>,,AMB,,MOVIE");
        let _ = peer.ask(&mut ui, &format!("drag {}", peer_args(&qt_lib)), "ok");
        ui.run(drag_out_of_qt);
        let dropped = ui.events.iter().find_map(|e| match e {
            TargetEvent::Drop { data, .. } => Some(data.clone()),
            _ => None,
        });
        checks.eq("a Qt Library entry drops", dropped, Some(qt_lib));
        let _ = peer.wait(&mut ui, "dragged", Duration::from_secs(3));
        let rust_lib = DragData::new(LIBRARY_DATA_ITEM, "<treeWidgetData>,,stored");
        ui.outgoing = Some(rust_lib.clone());
        ui.run(drag_out_of_rust(QT_IN));
        checks.eq(
            "Qt gets a Library entry",
            peer.wait(&mut ui, "drop", Duration::from_secs(3)),
            Some(drop_line(&rust_lib)),
        );
        let _ = ui.source_end();

        // 5. Out of the Rust window and back: the window's own drag.
        ui.outgoing = Some(data.clone());
        ui.run(drag_out_of_rust(RUST_IN));
        checks.eq(
            "back over its window the drag is its own",
            ui.events
                .iter()
                .any(|e| matches!(e, TargetEvent::Enter { own: true, .. }))
                && ui
                    .events
                    .iter()
                    .any(|e| matches!(e, TargetEvent::Drop { own: true, .. })),
            true,
        );
        checks.eq(
            "and ends over its own window",
            ui.source_end(),
            Some(SourceEnd::OverOwnWindow),
        );
        checks.eq(
            "Qt got nothing",
            peer.wait(&mut ui, "drop", Duration::from_millis(500)),
            None,
        );

        // 6. A file from another program still goes to the window (winit's
        // file drops), not to the backend's view.
        let file = std::env::temp_dir().join("caspar-dnd-file.png");
        std::fs::write(&file, b"png").unwrap();
        *FILE_DROPPED.lock().unwrap() = None;
        let _ = peer.ask(&mut ui, &format!("dragfile {}", file.display()), "ok");
        ui.run(drag_out_of_qt);
        checks.eq(
            "a file drop reaches the window's own file handling",
            FILE_DROPPED
                .lock()
                .unwrap()
                .clone()
                .is_some_and(|u| u.contains("caspar-dnd-file.png")),
            true,
        );
        checks.eq(
            "and not the backend",
            ui.events
                .iter()
                .any(|e| matches!(e, TargetEvent::Enter { .. } | TargetEvent::Drop { .. })),
            false,
        );
        let _ = peer.wait(&mut ui, "dragged", Duration::from_secs(3));

        peer.send("quit");
        let _ = peer.child.wait();
        drop(ui);
        window.close();
        if !checks.0.is_empty() {
            eprintln!("{} check(s) failed", checks.0.len());
            std::process::exit(1);
        }
        eprintln!("all checks passed");
    }
}

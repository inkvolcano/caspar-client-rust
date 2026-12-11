//! macOS: Cocoa drag and drop on winit's `NSView`, in the pasteboard types
//! Qt's cocoa plugin uses (`QCocoaDrag`, `QNSView (Dragging)`,
//! `QMacMimeAny`; see [`crate::qt_mac`]).
//!
//! winit's view (`WinitView`) is neither a drag destination nor a drag
//! source, and winit's window takes only files. The backend gives the one
//! view a class of its own at run time, a subclass of winit's that adds the
//! `NSDraggingDestination` and `NSDraggingSource` methods and remembers the
//! last `mouseDragged:` event, and registers the view for the client
//! formats. Files still go to winit's window, as before: the view is not
//! registered for them. Detaching gives the view its class back.
//!
//! Target: AppKit calls the view on the main thread; the calls become
//! [`TargetEvent`]s, and the answer is a copy when the window said it takes
//! a drop there ([`Backend::set_accepting`]) and the source allows a copy.
//!
//! Source: once the pointer has left the window with the button held,
//! `beginDraggingSessionWithItems:event:source:` starts a session from the
//! last drag event, with one pasteboard item laid out as Qt lays out its
//! drag (each format, then `com.trolltech.qt.MimeTypeName`). The session
//! runs on the main thread's run loop: the frames, and the on-air timers
//! they drive, go on. AppKit then has the pointer, so the window no longer
//! hears it; back over the window the drag is the window's own
//! ([`TargetEvent::Enter`] with `own`), as on Windows.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::CString;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool, ClassBuilder, ProtocolObject, Sel};
use objc2::{msg_send, sel, AnyThread, MainThreadMarker, Message};
use objc2_app_kit::{
    NSDragOperation, NSDraggingContext, NSDraggingInfo, NSDraggingItem, NSDraggingSession, NSEvent,
    NSImage, NSPasteboard, NSPasteboardItem, NSView, NSWindow,
};
use objc2_foundation::{NSArray, NSData, NSPoint, NSRect, NSSize, NSString};

use crate::qt_mac;
use crate::{DragData, Position, SourceEnd, TargetEvent, Waker, CLIENT_FORMATS};

/// The start of the name of the backend's view classes.
const CLASS_PREFIX: &str = "CasparDnd_";

#[derive(Default)]
struct Shared {
    events: Mutex<Vec<TargetEvent>>,
    accepting: AtomicBool,
    dragging: AtomicBool,
    end: Mutex<Option<SourceEnd>>,
    /// The drag this window started was let go over this window.
    dropped_on_own: AtomicBool,
    /// The drag over the window carries a client format (or is its own).
    takes: AtomicBool,
}

impl Shared {
    fn push(&self, waker: &Waker, e: TargetEvent) {
        self.events
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(e);
        waker();
    }
}

/// What the view's methods need, kept by the view's address.
struct ViewState {
    shared: Arc<Shared>,
    waker: Waker,
    /// winit's class, given back on detach.
    original: &'static AnyClass,
    /// The last `mouseDragged:`, which a drag session starts from.
    last_drag: Option<Retained<NSEvent>>,
}

thread_local! {
    // Only ever touched on the main thread: AppKit calls the view there,
    // and attach/detach check for it.
    static VIEWS: RefCell<HashMap<usize, ViewState>> = RefCell::new(HashMap::new());
}

pub struct Backend {
    view: usize,
    shared: Arc<Shared>,
}

impl Backend {
    pub fn attach(
        window: raw_window_handle::RawWindowHandle,
        _display: Option<raw_window_handle::RawDisplayHandle>,
        waker: Waker,
    ) -> Option<Self> {
        let raw_window_handle::RawWindowHandle::AppKit(h) = window else {
            return None;
        };
        let Some(_mtm) = MainThreadMarker::new() else {
            log::warn!("Drag and drop with other programs is off: not on the main thread");
            return None;
        };
        // SAFETY: raw-window-handle's AppKit handle is a live `NSView`
        // (winit's), used here on the main thread while the window lives.
        let view: &NSView = unsafe { h.ns_view.cast::<NSView>().as_ref() };
        let object: &AnyObject = view.as_ref();
        let current = object.class();
        let original = if class_name(current).starts_with(CLASS_PREFIX) {
            current.superclass()?
        } else {
            current
        };
        let ours = subclass_of(original)?;
        if !std::ptr::eq(current, ours) {
            // SAFETY: `ours` is a subclass of the view's class that adds
            // methods and no instance variables, so the object's layout is
            // the same (what key-value observing does to observed objects).
            unsafe { AnyObject::set_class(object, ours) };
        }
        let types: Vec<Retained<NSString>> = qt_mac::registered_types()
            .iter()
            .map(|t| NSString::from_str(t))
            .collect();
        view.registerForDraggedTypes(&NSArray::from_retained_slice(&types));
        let shared = Arc::new(Shared::default());
        shared.accepting.store(true, Ordering::Relaxed);
        let key = view as *const NSView as usize;
        VIEWS.with(|v| {
            v.borrow_mut().insert(
                key,
                ViewState {
                    shared: shared.clone(),
                    waker,
                    original,
                    last_drag: None,
                },
            )
        });
        log::debug!(
            "Drag and drop with other programs: Cocoa drag destination and source on {}",
            class_name(original)
        );
        Some(Self { view: key, shared })
    }

    pub fn take_events(&mut self) -> Vec<TargetEvent> {
        std::mem::take(&mut *self.shared.events.lock().unwrap_or_else(|e| e.into_inner()))
    }

    pub fn set_scale(&mut self, _scale: f32) {}

    pub fn set_accepting(&mut self, accept: bool) {
        self.shared.accepting.store(accept, Ordering::Relaxed);
    }

    pub fn start_drag(&mut self, data: DragData) -> bool {
        let Some(mtm) = MainThreadMarker::new() else {
            return false;
        };
        if self.shared.dragging.swap(true, Ordering::AcqRel) {
            return false;
        }
        self.shared.dropped_on_own.store(false, Ordering::Relaxed);
        let started =
            catch_unwind(AssertUnwindSafe(|| self.begin_session(mtm, &data))).unwrap_or(false);
        if !started {
            self.shared.dragging.store(false, Ordering::Release);
        }
        started
    }

    fn begin_session(&self, mtm: MainThreadMarker, data: &DragData) -> bool {
        let Some(event) =
            VIEWS.with(|v| v.borrow().get(&self.view).and_then(|s| s.last_drag.clone()))
        else {
            log::debug!("Drag left the window, but no drag event to start from");
            return false;
        };
        // SAFETY: attach made `view` the address of a live `NSView`, and the
        // window (with its view) outlives the backend.
        let view: &NSView = unsafe { &*(self.view as *const NSView) };
        let item = NSPasteboardItem::new();
        for (uti, bytes) in qt_mac::pasteboard_item(data) {
            item.setData_forType(&NSData::with_bytes(&bytes), &NSString::from_str(&uti));
        }
        let dragging = NSDraggingItem::initWithPasteboardWriter(
            NSDraggingItem::alloc(),
            ProtocolObject::from_ref(&*item),
        );
        // No picture: the window draws its drag inside itself only, as on
        // X11 and Windows (`dnd/no-drag-picture-outside`).
        let image = NSImage::initWithSize(NSImage::alloc(), NSSize::new(1.0, 1.0));
        let at = view.convertPoint_fromView(event.locationInWindow(), None);
        // SAFETY: `contents` is an `NSImage`, which the method takes.
        unsafe {
            dragging.setDraggingFrame_contents(
                NSRect::new(at, NSSize::new(1.0, 1.0)),
                Some(image.as_ref()),
            )
        };
        let items = NSArray::from_retained_slice(&[dragging]);
        let _ = mtm;
        log::debug!(
            "Drag left the window: offered to other programs as {}",
            data.mime_types().join(", ")
        );
        // SAFETY: the view's class is ours, which answers the
        // `NSDraggingSource` methods; `event` is a mouse-dragged event of
        // this view's window with the button still down.
        let session: Retained<NSDraggingSession> = unsafe {
            msg_send![view, beginDraggingSessionWithItems: &*items, event: &*event, source: view]
        };
        session.setAnimatesToStartingPositionsOnCancelOrFail(true);
        true
    }

    /// The window hears the button go up during a drag out (the drag session has the pointer).
    pub fn hears_release(&self) -> bool {
        false
    }

    pub fn dragging(&self) -> bool {
        self.shared.dragging.load(Ordering::Acquire)
    }

    /// The window under the mouse (`windowNumberAtPoint`, the top one at
    /// that spot) is this view's: another program's window on top of ours
    /// answers no.
    pub fn pointer_over_own_window(&self) -> Option<bool> {
        let mtm = MainThreadMarker::new()?;
        // SAFETY: as in `begin_session`: the view outlives the backend.
        let view: &NSView = unsafe { &*(self.view as *const NSView) };
        let ours = view.window()?.windowNumber();
        let at = NSEvent::mouseLocation();
        let under = NSWindow::windowNumberAtPoint_belowWindowWithWindowNumber(at, 0, mtm);
        Some(under == ours)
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
        if MainThreadMarker::new().is_none() {
            // The view keeps the backend's class; its methods find no state
            // and answer as if nothing were registered.
            return;
        }
        let Some(state) = VIEWS.with(|v| v.borrow_mut().remove(&self.view)) else {
            return;
        };
        // SAFETY: as in `begin_session`: the view outlives the backend.
        let view: &NSView = unsafe { &*(self.view as *const NSView) };
        view.unregisterDraggedTypes();
        let object: &AnyObject = view.as_ref();
        if class_name(object.class()).starts_with(CLASS_PREFIX) {
            // SAFETY: winit's class, which ours derives from without
            // instance variables of its own.
            unsafe { AnyObject::set_class(object, state.original) };
        }
    }
}

fn class_name(class: &AnyClass) -> String {
    class.name().to_string_lossy().into_owned()
}

/// The backend's subclass of `original`, made once.
fn subclass_of(original: &'static AnyClass) -> Option<&'static AnyClass> {
    let name = CString::new(format!("{CLASS_PREFIX}{}", class_name(original))).ok()?;
    if let Some(class) = AnyClass::get(&name) {
        return Some(class);
    }
    let mut builder = ClassBuilder::new(&name, original)?;
    // SAFETY: each function has the argument and return types AppKit calls
    // the selector with (`NSDraggingDestination`, `NSDraggingSource`,
    // `NSResponder`).
    unsafe {
        builder.add_method(
            sel!(draggingEntered:),
            dragging_entered as extern "C-unwind" fn(_, _, _) -> _,
        );
        builder.add_method(
            sel!(draggingUpdated:),
            dragging_updated as extern "C-unwind" fn(_, _, _) -> _,
        );
        builder.add_method(
            sel!(draggingExited:),
            dragging_exited as extern "C-unwind" fn(_, _, _),
        );
        builder.add_method(
            sel!(prepareForDragOperation:),
            prepare_for_drag_operation as extern "C-unwind" fn(_, _, _) -> _,
        );
        builder.add_method(
            sel!(performDragOperation:),
            perform_drag_operation as extern "C-unwind" fn(_, _, _) -> _,
        );
        builder.add_method(
            sel!(concludeDragOperation:),
            conclude_drag_operation as extern "C-unwind" fn(_, _, _),
        );
        builder.add_method(
            sel!(wantsPeriodicDraggingUpdates),
            wants_periodic_dragging_updates as extern "C-unwind" fn(_, _) -> _,
        );
        builder.add_method(
            sel!(draggingSession:sourceOperationMaskForDraggingContext:),
            source_operation_mask as extern "C-unwind" fn(_, _, _, _) -> _,
        );
        builder.add_method(
            sel!(draggingSession:endedAtPoint:operation:),
            session_ended as extern "C-unwind" fn(_, _, _, _, _),
        );
        builder.add_method(
            sel!(mouseDragged:),
            mouse_dragged as extern "C-unwind" fn(_, _, _),
        );
    }
    Some(builder.register())
}

type Info = ProtocolObject<dyn NSDraggingInfo>;

/// The view's state, cloned out so that nothing holds the map while the
/// window's waker runs.
fn state(this: &AnyObject) -> Option<(Arc<Shared>, Waker)> {
    let key = this as *const AnyObject as usize;
    VIEWS.with(|v| {
        v.borrow()
            .get(&key)
            .map(|s| (s.shared.clone(), s.waker.clone()))
    })
}

fn as_view(this: &AnyObject) -> &NSView {
    // SAFETY: these methods are only on the backend's subclasses of winit's
    // `NSView` subclass.
    unsafe { &*(this as *const AnyObject as *const NSView) }
}

/// Where the drag is, in physical pixels from the view's top-left corner
/// (winit's view is flipped; any other view is measured from the top too,
/// as `QNSView` is).
fn position(this: &AnyObject, sender: &Info) -> Position {
    let view = as_view(this);
    let p = view.convertPoint_fromView(sender.draggingLocation(), None);
    let y = if view.isFlipped() {
        p.y
    } else {
        view.bounds().size.height - p.y
    };
    let scale = view.window().map_or(1.0, |w| w.backingScaleFactor());
    Position {
        x: (p.x * scale) as f32,
        y: (y * scale) as f32,
    }
}

/// A copy where the window takes the drop and the source allows it
/// (`qt_mac_mapDropAction`; the client offers and takes only copies).
fn answer(shared: &Shared, sender: &Info) -> NSDragOperation {
    if shared.takes.load(Ordering::Relaxed) && shared.accepting.load(Ordering::Relaxed) {
        sender.draggingSourceOperationMask() & NSDragOperation::Copy
    } else {
        NSDragOperation::None
    }
}

/// The client formats on the pasteboard, as the source listed them.
fn formats_on(pasteboard: &NSPasteboard) -> Vec<String> {
    let types = pasteboard.types().map(|t| t.to_vec()).unwrap_or_default();
    let mut formats = Vec::new();
    for uti in types {
        if let Some(mime) = qt_mac::mime_for_uti(&uti.to_string()) {
            if CLIENT_FORMATS.contains(&mime.as_str()) && !formats.contains(&mime) {
                formats.push(mime);
            }
        }
    }
    formats
}

/// The client formats' bytes from the pasteboard
/// (`QMacPasteboard::retrieveData` through `QMacMimeAny`: the first item
/// that has the type).
pub(crate) fn read_pasteboard(pasteboard: &NSPasteboard) -> DragData {
    let mut data = DragData::default();
    for mime in formats_on(pasteboard) {
        let Some(uti) = qt_mac::uti_for_mime(&mime) else {
            continue;
        };
        if let Some(bytes) = pasteboard.dataForType(&NSString::from_str(&uti)) {
            data.set(&mime, bytes.to_vec());
        }
    }
    data
}

/// Puts `data` on `pasteboard` as one item laid out like a Qt drag.
pub(crate) fn write_pasteboard(pasteboard: &NSPasteboard, data: &DragData) -> bool {
    let item = NSPasteboardItem::new();
    for (uti, bytes) in qt_mac::pasteboard_item(data) {
        item.setData_forType(&NSData::with_bytes(&bytes), &NSString::from_str(&uti));
    }
    pasteboard.clearContents();
    let writer: Retained<ProtocolObject<dyn objc2_app_kit::NSPasteboardWriting>> =
        ProtocolObject::from_retained(item);
    pasteboard.writeObjects(&NSArray::from_retained_slice(&[writer]))
}

/// The general pasteboard's types, as AppKit lists them.
pub fn general_types() -> Vec<String> {
    NSPasteboard::generalPasteboard()
        .types()
        .map(|t| t.to_vec().iter().map(|s| s.to_string()).collect())
        .unwrap_or_default()
}

/// [`write_pasteboard`] on the general pasteboard.
pub fn write_general(data: &DragData) -> bool {
    write_pasteboard(&NSPasteboard::generalPasteboard(), data)
}

/// [`read_pasteboard`] from the general pasteboard.
pub fn read_general() -> DragData {
    read_pasteboard(&NSPasteboard::generalPasteboard())
}

/// Drag tracing for the macOS CI job (`CASPAR_DND_TRACE=1`), on stderr with
/// a millisecond clock the Qt peer shares.
fn trace(what: impl FnOnce() -> String) {
    if std::env::var_os("CASPAR_DND_TRACE").is_some() {
        let ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis());
        eprintln!("trace {ms} {}", what());
    }
}

fn guarded<R>(default: R, f: impl FnOnce() -> R) -> R {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or(default)
}

fn enter_or_update(this: &AnyObject, sender: &Info, enter: bool) -> NSDragOperation {
    let Some((shared, waker)) = state(this) else {
        return NSDragOperation::None;
    };
    let at = position(this, sender);
    if enter {
        let own = shared.dragging.load(Ordering::Acquire);
        let formats = if own {
            Vec::new()
        } else {
            formats_on(&sender.draggingPasteboard())
        };
        shared
            .takes
            .store(own || !formats.is_empty(), Ordering::Relaxed);
        shared.push(&waker, TargetEvent::Enter { formats, own });
    }
    shared.push(&waker, TargetEvent::Over(at));
    let op = answer(&shared, sender);
    trace(|| {
        format!(
            "rust {} mask={:?} takes={} accepting={} -> {op:?}",
            if enter { "entered" } else { "updated" },
            sender.draggingSourceOperationMask(),
            shared.takes.load(Ordering::Relaxed),
            shared.accepting.load(Ordering::Relaxed),
        )
    });
    op
}

extern "C-unwind" fn dragging_entered(this: &AnyObject, _: Sel, sender: &Info) -> NSDragOperation {
    guarded(NSDragOperation::None, || {
        enter_or_update(this, sender, true)
    })
}

extern "C-unwind" fn dragging_updated(this: &AnyObject, _: Sel, sender: &Info) -> NSDragOperation {
    guarded(NSDragOperation::None, || {
        enter_or_update(this, sender, false)
    })
}

extern "C-unwind" fn dragging_exited(this: &AnyObject, _: Sel, _sender: Option<&Info>) {
    guarded((), || {
        trace(|| "rust exited".to_string());
        if let Some((shared, waker)) = state(this) {
            shared.takes.store(false, Ordering::Relaxed);
            shared.push(&waker, TargetEvent::Leave);
        }
    })
}

extern "C-unwind" fn prepare_for_drag_operation(this: &AnyObject, _: Sel, _sender: &Info) -> Bool {
    guarded(Bool::NO, || {
        trace(|| format!("rust prepare {}", state(this).is_some()));
        Bool::new(state(this).is_some())
    })
}

extern "C-unwind" fn perform_drag_operation(this: &AnyObject, _: Sel, sender: &Info) -> Bool {
    guarded(Bool::NO, || {
        let Some((shared, waker)) = state(this) else {
            return Bool::NO;
        };
        let at = position(this, sender);
        shared.takes.store(false, Ordering::Relaxed);
        if shared.dragging.load(Ordering::Acquire) {
            shared.dropped_on_own.store(true, Ordering::Release);
            shared.push(
                &waker,
                TargetEvent::Drop {
                    at,
                    data: DragData::default(),
                    own: true,
                },
            );
            return Bool::YES;
        }
        let data = read_pasteboard(&sender.draggingPasteboard());
        let takes = !data.formats.is_empty();
        trace(|| {
            format!(
                "rust perform mask={:?} -> {takes}",
                sender.draggingSourceOperationMask()
            )
        });
        shared.push(
            &waker,
            TargetEvent::Drop {
                at,
                data,
                own: false,
            },
        );
        Bool::new(takes)
    })
}

extern "C-unwind" fn conclude_drag_operation(_this: &AnyObject, _: Sel, _sender: Option<&Info>) {
    trace(|| "rust conclude".to_string());
}

/// Qt's answer: updates only when the pointer or a modifier moves.
extern "C-unwind" fn wants_periodic_dragging_updates(_this: &AnyObject, _: Sel) -> Bool {
    Bool::NO
}

extern "C-unwind" fn source_operation_mask(
    _this: &AnyObject,
    _: Sel,
    _session: &NSDraggingSession,
    _context: NSDraggingContext,
) -> NSDragOperation {
    // `drag->exec(Qt::CopyAction)`.
    NSDragOperation::Copy
}

extern "C-unwind" fn session_ended(
    this: &AnyObject,
    _: Sel,
    _session: &NSDraggingSession,
    _at: NSPoint,
    operation: NSDragOperation,
) {
    guarded((), || {
        let Some((shared, waker)) = state(this) else {
            return;
        };
        let end = if shared.dropped_on_own.swap(false, Ordering::AcqRel) {
            SourceEnd::OverOwnWindow
        } else if operation == NSDragOperation::None {
            SourceEnd::Cancelled
        } else {
            SourceEnd::Dropped
        };
        log::debug!("Drag to other programs ended: {end:?}");
        *shared.end.lock().unwrap_or_else(|e| e.into_inner()) = Some(end);
        shared.dragging.store(false, Ordering::Release);
        waker();
    })
}

extern "C-unwind" fn mouse_dragged(this: &AnyObject, _: Sel, event: &NSEvent) {
    let key = this as *const AnyObject as usize;
    let original = guarded(None, || {
        VIEWS.with(|v| {
            v.borrow_mut().get_mut(&key).map(|s| {
                s.last_drag = Some(event.retain());
                s.original
            })
        })
    });
    let superclass = original.or_else(|| this.class().superclass());
    if let Some(superclass) = superclass {
        // SAFETY: winit's view answers `mouseDragged:` with an `NSEvent`.
        let _: () = unsafe { msg_send![super(this, superclass), mouseDragged: event] };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The client's pasteboard layout survives a real `NSPasteboard`.
    #[test]
    fn pasteboard_round_trip() {
        let pasteboard = NSPasteboard::pasteboardWithUniqueName();
        let mut data = DragData::new(crate::RUNDOWN_ITEM, "<items><item/></items>");
        data.set(crate::RUNDOWN_CLONE, "1");
        assert!(write_pasteboard(&pasteboard, &data));
        let types: Vec<String> = pasteboard
            .types()
            .unwrap()
            .to_vec()
            .iter()
            .map(|t| t.to_string())
            .collect();
        for (uti, _) in qt_mac::pasteboard_item(&data) {
            assert!(types.contains(&uti), "{uti} missing from {types:?}");
        }
        assert_eq!(read_pasteboard(&pasteboard), data);
        // SAFETY: the unique pasteboard is this test's alone.
        let _: () = unsafe { msg_send![&*pasteboard, releaseGlobally] };
    }
}

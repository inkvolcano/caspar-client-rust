//! Windows: OLE drag and drop, as Qt's windows plugin does it
//! (`QWindowsOleDropTarget`, `QWindowsDrag`, `QLastResortMimes`).
//!
//! Formats: each MIME type is the clipboard format `RegisterClipboardFormat`
//! gives for its name, and the data is the bytes as they are in an
//! `HGLOBAL` (`QLastResortMimes::convertFromMime`/`convertToMime`; Qt reads
//! `GlobalSize` bytes, which can be rounded up, so text is read up to its
//! first trailing zero). Files are `CF_HDROP`.
//!
//! Target: winit registers an `IDropTarget` that knows only files. It is
//! revoked and this one registered on the same window; it hands files on
//! too. Its calls come on the window's thread, from its message loop.
//!
//! Source: `DoDragDrop` runs its own modal loop until the button goes up.
//! Run on the window's thread it would stop the frames, and with them the
//! on-air timers the frames drive, for as long as the operator holds the
//! button (Qt's `QDrag::exec` runs a nested event loop instead, so its
//! timers go on). So it runs on a thread of its own, joined to the window
//! thread's input (`AttachThreadInput`) so that it can take the mouse
//! capture and hear the pointer, as it would on the window's thread. The
//! window keeps running meanwhile, but no longer hears the pointer: when the
//! drag comes back over the window, the drop target reports it as the
//! window's own drag ([`TargetEvent::Enter`] with `own`), and the window
//! drops it itself. The drag source also asks the button's state from the
//! device (`GetAsyncKeyState`), so a drag ends when the button goes up
//! whichever thread hears it.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use windows::core::{implement, BOOL, HRESULT, PCWSTR};
use windows::Win32::Foundation::{
    DRAGDROP_E_INVALIDHWND, DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, DRAGDROP_S_USEDEFAULTCURSORS,
    DV_E_FORMATETC, E_NOTIMPL, HGLOBAL, HWND, OLE_E_ADVISENOTSUPPORTED, POINT, POINTL, S_OK,
};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::System::Com::{
    IAdviseSink, IDataObject, IDataObject_Impl, IEnumFORMATETC, IEnumSTATDATA, DATADIR_GET,
    DVASPECT_CONTENT, FORMATETC, STGMEDIUM, STGMEDIUM_0, TYMED_HGLOBAL,
};
use windows::Win32::System::DataExchange::RegisterClipboardFormatW;
use windows::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
};
use windows::Win32::System::Ole::{
    DoDragDrop, IDropSource, IDropSource_Impl, IDropTarget, IDropTarget_Impl, OleInitialize,
    OleUninitialize, RegisterDragDrop, ReleaseStgMedium, RevokeDragDrop, CF_HDROP, DROPEFFECT,
    DROPEFFECT_COPY, DROPEFFECT_NONE,
};
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_ESCAPE, VK_LBUTTON, VK_RBUTTON,
};
use windows::Win32::UI::Shell::{DragQueryFileW, SHCreateStdEnumFmtEtc, HDROP};
use windows::Win32::UI::WindowsAndMessaging::{
    GetAncestor, GetCursorPos, GetSystemMetrics, GetWindowThreadProcessId, WindowFromPoint,
    GA_ROOT, SM_SWAPBUTTON,
};

use crate::{DragData, Position, SourceEnd, TargetEvent, Waker, CLIENT_FORMATS};

#[derive(Default)]
struct Shared {
    events: Mutex<Vec<TargetEvent>>,
    accepting: AtomicBool,
    dragging: AtomicBool,
    /// The drag this window started is over this window.
    over_own: AtomicBool,
    end: Mutex<Option<SourceEnd>>,
    /// Drops since the drag began, to tell a drop on this window apart.
    own_drops: AtomicU32,
}

pub struct Backend {
    hwnd: isize,
    shared: Arc<Shared>,
    waker: Waker,
}

impl Backend {
    pub fn attach(
        window: raw_window_handle::RawWindowHandle,
        _display: Option<raw_window_handle::RawDisplayHandle>,
        waker: Waker,
    ) -> Option<Self> {
        let raw_window_handle::RawWindowHandle::Win32(h) = window else {
            return None;
        };
        let hwnd = HWND(h.hwnd.get() as *mut core::ffi::c_void);
        // SAFETY: called on the window's thread (eframe hands the handle out
        // there). OLE may already be set up by winit (S_FALSE); the count it
        // adds is never taken back, as winit's is not: the window lives as
        // long as the process.
        let _ = unsafe { OleInitialize(None) };
        let shared = Arc::new(Shared::default());
        shared.accepting.store(true, Ordering::Relaxed);
        let target: IDropTarget = DropTarget {
            hwnd: hwnd.0 as isize,
            shared: shared.clone(),
            waker: waker.clone(),
            files: Mutex::new(Vec::new()),
            takes: AtomicBool::new(false),
        }
        .into();
        // SAFETY: `hwnd` is the live window from eframe; revoking a window
        // with no target registered only fails.
        let _ = unsafe { RevokeDragDrop(hwnd) };
        // SAFETY: as above; OLE keeps its own reference to `target`.
        if let Err(e) = unsafe { RegisterDragDrop(hwnd, &target) } {
            if e.code() != DRAGDROP_E_INVALIDHWND {
                log::warn!(
                    "Drag and drop with other programs is off: RegisterDragDrop failed ({e})"
                );
            }
            return None;
        }
        log::debug!(
            "Drag and drop with other programs: OLE drop target on window {:#x}",
            hwnd.0 as isize
        );
        Some(Self {
            hwnd: hwnd.0 as isize,
            shared,
            waker,
        })
    }

    pub fn take_events(&mut self) -> Vec<TargetEvent> {
        std::mem::take(&mut *self.shared.events.lock().unwrap_or_else(|e| e.into_inner()))
    }

    pub fn set_scale(&mut self, _scale: f32) {}

    pub fn set_accepting(&mut self, accept: bool) {
        self.shared.accepting.store(accept, Ordering::Relaxed);
    }

    pub fn start_drag(&mut self, data: DragData) -> bool {
        if self.shared.dragging.swap(true, Ordering::AcqRel) {
            return false;
        }
        self.shared.over_own.store(false, Ordering::Relaxed);
        self.shared.own_drops.store(0, Ordering::Relaxed);
        let shared = self.shared.clone();
        let waker = self.waker.clone();
        let hwnd = self.hwnd;
        log::debug!(
            "Drag left the window: offered to other programs as {}",
            data.mime_types().join(", ")
        );
        let spawned = std::thread::Builder::new()
            .name("caspar-dnd-drag".into())
            .spawn(move || {
                let end = drag(data, &shared, hwnd);
                log::debug!("Drag to other programs ended: {end:?}");
                *shared.end.lock().unwrap_or_else(|e| e.into_inner()) = Some(end);
                shared.dragging.store(false, Ordering::Release);
                waker();
            });
        if spawned.is_err() {
            self.shared.dragging.store(false, Ordering::Release);
            return false;
        }
        true
    }

    pub fn dragging(&self) -> bool {
        self.shared.dragging.load(Ordering::Acquire)
    }

    /// The window hears the button go up during a drag out (DoDragDrop has
    /// the capture).
    pub fn hears_release(&self) -> bool {
        false
    }

    /// `WindowFromPoint` at the cursor, up to its top-level window: ours
    /// only if no other program's window covers the spot.
    pub fn pointer_over_own_window(&self) -> Option<bool> {
        let mut p = POINT::default();
        // SAFETY: `p` is a local POINT written for the length of the call.
        unsafe { GetCursorPos(&mut p) }.ok()?;
        // SAFETY: the three calls take a point and window handles by value;
        // a stale or null handle makes them return null, not fault.
        let (under, own) = unsafe {
            let under = WindowFromPoint(p);
            (
                GetAncestor(under, GA_ROOT),
                GetAncestor(HWND(self.hwnd as *mut core::ffi::c_void), GA_ROOT),
            )
        };
        Some(!under.is_invalid() && under == own)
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
        // SAFETY: the window handle was live at attach; if the window is
        // gone this only fails.
        let _ = unsafe { RevokeDragDrop(HWND(self.hwnd as *mut core::ffi::c_void)) };
    }
}

/// The clipboard format for a MIME type (`QWindowsMimeConverter::registerMimeType`).
fn format_of(mime: &str) -> u16 {
    let wide: Vec<u16> = mime.encode_utf16().chain(Some(0)).collect();
    // SAFETY: `wide` is a NUL-terminated UTF-16 string alive for the call.
    let cf = unsafe { RegisterClipboardFormatW(PCWSTR(wide.as_ptr())) };
    cf as u16
}

fn formatetc(cf: u16) -> FORMATETC {
    FORMATETC {
        cfFormat: cf,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    }
}

/// Runs the drag on this (new) thread until it ends.
fn drag(data: DragData, shared: &Arc<Shared>, hwnd: isize) -> SourceEnd {
    // SAFETY: this thread's own OLE initialisation, undone below.
    if unsafe { OleInitialize(None) }.is_err() {
        return SourceEnd::Cancelled;
    }
    // SAFETY: plain calls on the live window and this thread; the input is
    // detached again below on every path.
    let (me, window_thread) = unsafe {
        (
            GetCurrentThreadId(),
            GetWindowThreadProcessId(HWND(hwnd as *mut core::ffi::c_void), None),
        )
    };
    // SAFETY: as above.
    let attached =
        window_thread != 0 && unsafe { AttachThreadInput(me, window_thread, true) }.as_bool();
    let formats = data
        .formats
        .iter()
        .map(|(mime, bytes)| (format_of(mime), bytes.clone()))
        .collect();
    let object: IDataObject = DataObject { formats }.into();
    let source: IDropSource = DropSource.into();
    let mut effect = DROPEFFECT_NONE;
    // SAFETY: both interfaces live for the call; `effect` is a valid out
    // pointer.
    let hr = unsafe { DoDragDrop(&object, &source, DROPEFFECT_COPY, &mut effect) };
    if attached {
        // SAFETY: undoes the attach above.
        let _ = unsafe { AttachThreadInput(me, window_thread, false) };
    }
    drop(object);
    drop(source);
    // SAFETY: pairs with the OleInitialize above, after every OLE object of
    // this thread is released.
    unsafe { OleUninitialize() };
    if hr == DRAGDROP_S_DROP {
        if shared.own_drops.load(Ordering::Acquire) > 0 {
            SourceEnd::OverOwnWindow
        } else if effect == DROPEFFECT_NONE {
            SourceEnd::Cancelled
        } else {
            SourceEnd::Dropped
        }
    } else {
        SourceEnd::Cancelled
    }
}

/// The drag source: the button's and Escape's state, read from the device
/// (this thread has no input of its own).
#[implement(IDropSource)]
struct DropSource;

fn key_down(vk: i32) -> bool {
    // SAFETY: no pointers; any virtual key code is valid.
    let state = unsafe { GetAsyncKeyState(vk) };
    state < 0
}

/// The physical button that is the primary one: the right one when the
/// buttons are swapped in Windows, as Qt's `queryMouseButtons` reads it
/// (`QWindowsOleDropSource::QueryContinueDrag`).
fn primary_button() -> i32 {
    // SAFETY: no pointers; SM_SWAPBUTTON is a valid metric.
    let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
    i32::from(if swapped { VK_RBUTTON.0 } else { VK_LBUTTON.0 })
}

impl IDropSource_Impl for DropSource_Impl {
    fn QueryContinueDrag(&self, escape: BOOL, _keys: MODIFIERKEYS_FLAGS) -> HRESULT {
        if escape.as_bool() || key_down(i32::from(VK_ESCAPE.0)) {
            DRAGDROP_S_CANCEL
        } else if !key_down(primary_button()) {
            DRAGDROP_S_DROP
        } else {
            S_OK
        }
    }

    fn GiveFeedback(&self, _effect: DROPEFFECT) -> HRESULT {
        DRAGDROP_S_USEDEFAULTCURSORS
    }
}

/// What the drag carries, in Qt's formats.
#[implement(IDataObject)]
struct DataObject {
    formats: Vec<(u16, Vec<u8>)>,
}

impl DataObject_Impl {
    fn find(&self, f: *const FORMATETC) -> Option<&Vec<u8>> {
        // SAFETY: OLE passes a valid FORMATETC (null is checked).
        let f = unsafe { f.as_ref() }?;
        if f.tymed & TYMED_HGLOBAL.0 as u32 == 0 {
            return None;
        }
        self.formats
            .iter()
            .find(|(cf, _)| *cf == f.cfFormat)
            .map(|(_, d)| d)
    }
}

impl IDataObject_Impl for DataObject_Impl {
    fn GetData(&self, f: *const FORMATETC) -> windows::core::Result<STGMEDIUM> {
        let bytes = self
            .find(f)
            .ok_or_else(|| windows::core::Error::from(DV_E_FORMATETC))?;
        // `setData` in qwindowsmime.cpp: exactly the bytes.
        // SAFETY: a fresh allocation of the data's size (at least 1 byte).
        let global = unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1)) }?;
        // SAFETY: `global` is the allocation above, locked for the copy.
        let out = unsafe { GlobalLock(global) } as *mut u8;
        if out.is_null() {
            return Err(windows::core::Error::from_thread());
        }
        // SAFETY: `out` points to at least `bytes.len()` writable bytes.
        unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), out, bytes.len()) };
        // SAFETY: unlocks the lock taken above; the result only reports the
        // lock count.
        let _ = unsafe { GlobalUnlock(global) };
        Ok(STGMEDIUM {
            tymed: TYMED_HGLOBAL.0 as u32,
            u: STGMEDIUM_0 { hGlobal: global },
            pUnkForRelease: std::mem::ManuallyDrop::new(None),
        })
    }

    fn GetDataHere(&self, _f: *const FORMATETC, _m: *mut STGMEDIUM) -> windows::core::Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn QueryGetData(&self, f: *const FORMATETC) -> HRESULT {
        if self.find(f).is_some() {
            S_OK
        } else {
            DV_E_FORMATETC
        }
    }

    fn GetCanonicalFormatEtc(&self, _in: *const FORMATETC, out: *mut FORMATETC) -> HRESULT {
        // SAFETY: OLE passes a writable FORMATETC (null is checked).
        if let Some(out) = unsafe { out.as_mut() } {
            out.ptd = std::ptr::null_mut();
        }
        windows::Win32::Foundation::DATA_S_SAMEFORMATETC
    }

    fn SetData(
        &self,
        _f: *const FORMATETC,
        _m: *const STGMEDIUM,
        _release: BOOL,
    ) -> windows::core::Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn EnumFormatEtc(&self, direction: u32) -> windows::core::Result<IEnumFORMATETC> {
        if direction != DATADIR_GET.0 as u32 {
            return Err(E_NOTIMPL.into());
        }
        let list: Vec<FORMATETC> = self.formats.iter().map(|(cf, _)| formatetc(*cf)).collect();
        // SAFETY: the slice is valid for the call; the shell copies it.
        unsafe { SHCreateStdEnumFmtEtc(&list) }
    }

    fn DAdvise(
        &self,
        _f: *const FORMATETC,
        _advf: u32,
        _sink: windows::core::Ref<IAdviseSink>,
    ) -> windows::core::Result<u32> {
        Err(OLE_E_ADVISENOTSUPPORTED.into())
    }

    fn DUnadvise(&self, _connection: u32) -> windows::core::Result<()> {
        Err(OLE_E_ADVISENOTSUPPORTED.into())
    }

    fn EnumDAdvise(&self) -> windows::core::Result<IEnumSTATDATA> {
        Err(OLE_E_ADVISENOTSUPPORTED.into())
    }
}

/// The window's drop target (`QWindowsOleDropTarget`).
#[implement(IDropTarget)]
struct DropTarget {
    hwnd: isize,
    shared: Arc<Shared>,
    waker: Waker,
    files: Mutex<Vec<std::path::PathBuf>>,
    /// Whether the drag over the window offers anything it takes, as
    /// `DragEnter` found: `DragOver` answers with it on every move.
    takes: AtomicBool,
}

/// Whether `object` offers format `cf` as an `HGLOBAL`.
fn offers(object: &IDataObject, cf: u16) -> bool {
    let f = formatetc(cf);
    // SAFETY: `f` is a valid FORMATETC for the call.
    let answer = unsafe { object.QueryGetData(&f) };
    answer == S_OK
}

/// The bytes of format `cf` (`getData` in qwindowsmime.cpp).
fn read(object: &IDataObject, cf: u16) -> Option<Vec<u8>> {
    let f = formatetc(cf);
    // SAFETY: `f` is valid; the medium returned is ours to release.
    let mut medium = unsafe { object.GetData(&f) }.ok()?;
    let mut out = None;
    if medium.tymed == TYMED_HGLOBAL.0 as u32 {
        // SAFETY: the medium is an HGLOBAL (checked above).
        let global: HGLOBAL = unsafe { medium.u.hGlobal };
        // SAFETY: `global` is the medium's live handle; it is read only while
        // locked, for `GlobalSize` bytes.
        unsafe {
            let size = GlobalSize(global);
            let p = GlobalLock(global) as *const u8;
            if !p.is_null() {
                out = Some(std::slice::from_raw_parts(p, size).to_vec());
                let _ = GlobalUnlock(global);
            }
        }
    }
    // SAFETY: releases the medium GetData handed over, once.
    unsafe { ReleaseStgMedium(&mut medium) };
    out
}

/// The files of a `CF_HDROP`.
fn read_files(object: &IDataObject) -> Vec<std::path::PathBuf> {
    let f = formatetc(CF_HDROP.0);
    // SAFETY: `f` is valid; the medium returned is ours to release.
    let Ok(mut medium) = (unsafe { object.GetData(&f) }) else {
        return Vec::new();
    };
    let mut files = Vec::new();
    if medium.tymed == TYMED_HGLOBAL.0 as u32 {
        // SAFETY: the medium is an HGLOBAL holding a DROPFILES; the handle
        // stays live until released below.
        let drop = HDROP(unsafe { medium.u.hGlobal }.0);
        // SAFETY: 0xFFFFFFFF asks for the count.
        let count = unsafe { DragQueryFileW(drop, u32::MAX, None) };
        for i in 0..count {
            // SAFETY: a null buffer asks for the length.
            let len = unsafe { DragQueryFileW(drop, i, None) } as usize;
            let mut buf = vec![0u16; len + 1];
            // SAFETY: `buf` holds `len + 1` UTF-16 units, as the call is told.
            let got = unsafe { DragQueryFileW(drop, i, Some(&mut buf)) } as usize;
            files.push(std::path::PathBuf::from(String::from_utf16_lossy(
                &buf[..got.min(len)],
            )));
        }
    }
    // SAFETY: releases the medium GetData handed over, once.
    unsafe { ReleaseStgMedium(&mut medium) };
    files
}

impl DropTarget_Impl {
    fn push(&self, e: TargetEvent) {
        self.shared
            .events
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(e);
        (self.waker)();
    }

    fn at(&self, pt: &POINTL) -> Position {
        let mut p = POINT { x: pt.x, y: pt.y };
        // SAFETY: the window is live while it is registered; `p` is a valid
        // in/out point.
        let _ = unsafe { ScreenToClient(HWND(self.hwnd as *mut core::ffi::c_void), &mut p) };
        Position {
            x: p.x as f32,
            y: p.y as f32,
        }
    }

    fn own(&self) -> bool {
        self.shared.dragging.load(Ordering::Acquire)
    }

    fn answer(&self, takes: bool, effect: *mut DROPEFFECT) {
        // SAFETY: OLE passes a valid in/out effect (null is checked).
        if let Some(effect) = unsafe { effect.as_mut() } {
            *effect = if takes && self.shared.accepting.load(Ordering::Relaxed) {
                *effect & DROPEFFECT_COPY
            } else {
                DROPEFFECT_NONE
            };
        }
    }
}

impl IDropTarget_Impl for DropTarget_Impl {
    fn DragEnter(
        &self,
        object: windows::core::Ref<IDataObject>,
        _keys: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        let Some(object) = object.as_ref() else {
            self.answer(false, effect);
            return Ok(());
        };
        if self.own() {
            // The window's own drag, back over it: it still holds what it
            // dragged and only needs to hear the pointer.
            self.shared.over_own.store(true, Ordering::Release);
            self.push(TargetEvent::Enter {
                formats: Vec::new(),
                own: true,
            });
            self.push(TargetEvent::Over(self.at(pt)));
            self.takes.store(true, Ordering::Relaxed);
            self.answer(true, effect);
            return Ok(());
        }
        let mut formats: Vec<String> = CLIENT_FORMATS
            .iter()
            .filter(|m| offers(object, format_of(m)))
            .map(|m| m.to_string())
            .collect();
        let files = if offers(object, CF_HDROP.0) {
            formats.push(crate::URI_LIST.to_string());
            read_files(object)
        } else {
            Vec::new()
        };
        let takes = !formats.is_empty();
        self.push(TargetEvent::Enter {
            formats,
            own: false,
        });
        if !files.is_empty() {
            self.push(TargetEvent::Files(files.clone()));
        }
        *self.files.lock().unwrap_or_else(|e| e.into_inner()) = files;
        self.push(TargetEvent::Over(self.at(pt)));
        self.takes.store(takes, Ordering::Relaxed);
        self.answer(takes, effect);
        Ok(())
    }

    fn DragOver(
        &self,
        _keys: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        self.push(TargetEvent::Over(self.at(pt)));
        self.answer(self.takes.load(Ordering::Relaxed), effect);
        Ok(())
    }

    fn DragLeave(&self) -> windows::core::Result<()> {
        if self.own() {
            self.shared.over_own.store(false, Ordering::Release);
        }
        self.files.lock().unwrap_or_else(|e| e.into_inner()).clear();
        self.push(TargetEvent::Leave);
        Ok(())
    }

    fn Drop(
        &self,
        object: windows::core::Ref<IDataObject>,
        _keys: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        if self.own() {
            self.shared.own_drops.fetch_add(1, Ordering::AcqRel);
            self.push(TargetEvent::Drop {
                at: self.at(pt),
                data: DragData::default(),
                own: true,
            });
            self.answer(true, effect);
            return Ok(());
        }
        let mut data = DragData::default();
        if let Some(object) = object.as_ref() {
            for mime in CLIENT_FORMATS {
                if let Some(bytes) = read(object, format_of(mime)) {
                    data.set(mime, bytes);
                }
            }
        }
        let takes = !data.formats.is_empty()
            || !self
                .files
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .is_empty();
        self.files.lock().unwrap_or_else(|e| e.into_inner()).clear();
        self.push(TargetEvent::Drop {
            at: self.at(pt),
            data,
            own: false,
        });
        self.answer(takes, effect);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn events(shared: &Shared) -> Vec<TargetEvent> {
        std::mem::take(&mut *shared.events.lock().unwrap())
    }

    /// The data object and the drop target talk to each other through COM
    /// as they do to Qt: the formats Qt registers, the bytes as they are.
    #[test]
    fn ole_round_trip() {
        // SAFETY: this test thread's own OLE, never undone (the process ends).
        let _ = unsafe { OleInitialize(None) };
        let mut data = DragData::new(crate::RUNDOWN_ITEM, "<items><item/></items>");
        data.set(crate::RUNDOWN_CLONE, "1");
        let object: IDataObject = DataObject {
            formats: data
                .formats
                .iter()
                .map(|(m, d)| (format_of(m), d.clone()))
                .collect(),
        }
        .into();
        // The same name is the same format, in every program.
        assert_eq!(
            format_of(crate::RUNDOWN_ITEM),
            format_of(crate::RUNDOWN_ITEM)
        );
        assert!(offers(&object, format_of(crate::RUNDOWN_ITEM)));
        assert!(!offers(&object, format_of(crate::LIBRARY_ITEM)));
        let bytes = read(&object, format_of(crate::RUNDOWN_ITEM)).unwrap();
        assert_eq!(crate::trim_nul(&bytes), b"<items><item/></items>");

        let shared = Arc::new(Shared::default());
        shared.accepting.store(true, Ordering::Relaxed);
        let target: IDropTarget = DropTarget {
            hwnd: 0,
            shared: shared.clone(),
            waker: Arc::new(|| {}),
            files: Mutex::new(Vec::new()),
            takes: AtomicBool::new(false),
        }
        .into();
        let pt = POINTL { x: 10, y: 20 };
        let mut effect = DROPEFFECT_COPY;
        // SAFETY: valid interfaces and out pointer for each call.
        unsafe {
            target
                .DragEnter(&object, MODIFIERKEYS_FLAGS(0), pt, &mut effect)
                .unwrap();
        }
        assert_eq!(effect, DROPEFFECT_COPY);
        let seen = events(&shared);
        assert_eq!(
            seen[0],
            TargetEvent::Enter {
                formats: vec![crate::RUNDOWN_ITEM.into(), crate::RUNDOWN_CLONE.into()],
                own: false
            }
        );
        let mut effect = DROPEFFECT_COPY;
        // SAFETY: as above.
        unsafe {
            target
                .Drop(&object, MODIFIERKEYS_FLAGS(0), pt, &mut effect)
                .unwrap();
        }
        match &events(&shared)[..] {
            [TargetEvent::Drop {
                data: got,
                own: false,
                ..
            }] => {
                assert_eq!(
                    got.text(crate::RUNDOWN_ITEM).as_deref(),
                    Some("<items><item/></items>")
                );
                assert!(got.has(crate::RUNDOWN_CLONE));
            }
            other => panic!("{other:?}"),
        }

        // Something the client does not take is refused.
        let other: IDataObject = DataObject {
            formats: vec![(format_of("text/x-other"), b"x".to_vec())],
        }
        .into();
        let mut effect = DROPEFFECT_COPY;
        // SAFETY: as above.
        unsafe {
            target
                .DragEnter(&other, MODIFIERKEYS_FLAGS(0), pt, &mut effect)
                .unwrap();
        }
        assert_eq!(effect, DROPEFFECT_NONE);
        // ... on every move too, not only on entering.
        let mut effect = DROPEFFECT_COPY;
        // SAFETY: as above.
        unsafe {
            target
                .DragOver(MODIFIERKEYS_FLAGS(0), pt, &mut effect)
                .unwrap();
        }
        assert_eq!(effect, DROPEFFECT_NONE);
    }
}

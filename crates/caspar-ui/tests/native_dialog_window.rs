//! Dialogs in real system windows (EL-2), in a real eframe window:
//!
//! 1. A modal dialog: its window is owned by the main window (X11
//!    `WM_TRANSIENT_FOR` + dialog type as Qt's xcb plugin sets them; Windows
//!    `GW_OWNER`), the main window is blocked (Windows: `IsWindowEnabled`
//!    false), and the main window's passes keep running behind it, as
//!    playout does behind a Qt `exec()`.
//! 2. The dialog closes: the main window takes input again.
//! 3. A modal dialog whose contents panic every pass (caught, as the client
//!    catches a frame's panic): the main window must not stay blocked.
//!
//! Linux: needs `DISPLAY` (CI runs it under Xvfb); skipped without one.
//! Windows and macOS: runs when `CASPAR_NATIVE_DIALOG_TEST=1` (the
//! native-dialogs workflow; Windows needs Mesa's opengl32.dll beside the
//! test binary on GPU-less runners), skipped otherwise.
//!
//! Not a libtest harness: winit wants its event loop on the main thread.
//! It answers `--list` like one, so test runners that list first work.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use caspar_common::os_window::{OsWindow, FIRST_WINDOW_FRAME};
use eframe::egui::{self, ViewportId};
use eframe::viewport_owner;
use eframe::winit::window::Window;

/// When each phase starts, from the first frame in which a dialog gets a
/// window of its own (the frames before that can take a second on a CI
/// runner).
const OPEN: Duration = Duration::from_millis(300);
const CHECK_OPEN: Duration = Duration::from_millis(800);
const NESTED: Duration = Duration::from_millis(1000);
const CHECK_NESTED: Duration = Duration::from_millis(1300);
const NESTED_CLOSE: Duration = Duration::from_millis(1500);
const CLOSE: Duration = Duration::from_millis(1800);
const CHECK_CLOSED: Duration = Duration::from_millis(2100);
const PANIC_OPEN: Duration = Duration::from_millis(2300);
const CHECK_PANIC: Duration = Duration::from_millis(2800);
const QUIT: Duration = Duration::from_millis(3000);

const TITLE: &str = "Auto-Loop Delay";
const PANIC_TITLE: &str = "Broken Dialog";
const NESTED_TITLE: &str = "Remove Server";

#[derive(Clone, Debug, Default)]
struct Outcome {
    passes_while_open: u32,
    owner_checked: Option<Result<(), String>>,
    blocked_while_open: Option<Result<(), String>>,
    nested: Option<Result<(), String>>,
    enabled_after_close: Option<Result<(), String>>,
    enabled_after_panic: Option<Result<(), String>>,
}

struct Probe {
    started: Option<Instant>,
    /// How long the phases waited for a check (see `Probe::phase_time`).
    held: Duration,
    out: Arc<Mutex<Outcome>>,
}

fn root_window() -> Option<Arc<Window>> {
    viewport_owner::window(ViewportId::ROOT)
}

/// The main window is blocked: by the client, and on Windows by the OS.
fn check_blocked(want: bool) -> Result<(), String> {
    let blocked = caspar_ui::native_dialogs::blocked().contains(&ViewportId::ROOT);
    if blocked != want {
        return Err(format!(
            "the client has the main window blocked={blocked}, want {want}"
        ));
    }
    let root = root_window().ok_or("no main window")?;
    match os::input_enabled(&root) {
        Some(enabled) if enabled == want => Err(format!(
            "the OS has the main window enabled={enabled}, want {}",
            !want
        )),
        _ => Ok(()),
    }
}

impl Probe {
    /// Where the phases are. A phase does not end before its check was made,
    /// however long the system takes to open a window (30 seconds at most).
    fn phase_time(&mut self) -> Duration {
        let elapsed = self.started.get_or_insert_with(Instant::now).elapsed();
        let mut at = elapsed.saturating_sub(self.held);
        let out = self.out.lock().unwrap();
        for (end, checked) in [
            (NESTED, out.owner_checked.is_some()),
            (NESTED_CLOSE, out.nested.is_some()),
            (PANIC_OPEN, out.enabled_after_close.is_some()),
            (QUIT, out.enabled_after_panic.is_some()),
        ] {
            if at >= end && !checked && elapsed < Duration::from_secs(30) {
                at = end - Duration::from_millis(1);
                self.held = elapsed - at;
                break;
            }
        }
        at
    }
}

impl eframe::App for Probe {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        caspar_ui::native_dialogs::install();
        let ctx = ui.ctx().clone();
        if self.started.is_none()
            && ctx.cumulative_frame_nr_for(ViewportId::ROOT) < FIRST_WINDOW_FRAME
        {
            ctx.request_repaint();
            return;
        }
        let at = self.phase_time();
        // A playout timer: the main window asks for a pass every 10 ms.
        ctx.request_repaint_after(Duration::from_millis(10));
        ui.label("main window");
        let mut out = self.out.lock().unwrap();
        let mut panicked = false;
        if (OPEN..CLOSE).contains(&at) {
            out.passes_while_open += 1;
            let r = OsWindow::new(TITLE)
                .modal(true)
                .resizable(false)
                .default_size([260.0, 110.0])
                .show(&ctx, |ui| {
                    ui.label("dialog");
                    // A message box from inside the dialog (Remove server
                    // from Settings): shown in the dialog's own viewport.
                    if (NESTED..NESTED_CLOSE).contains(&at) {
                        let r = OsWindow::new(NESTED_TITLE)
                            .modal(true)
                            .show(ui.ctx(), |ui| {
                                ui.label("nested");
                            });
                        assert!(r.native, "the nested box has a window of its own");
                    }
                });
            assert!(r.native, "the dialog has a system window of its own");
        } else if at >= PANIC_OPEN && at < QUIT {
            // The client catches a frame's panic (`crash::catch` in
            // CasparApp::ui) and tells `sync` about it.
            let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                OsWindow::new(PANIC_TITLE)
                    .modal(true)
                    .show(&ctx, |_| panic!("a dialog that cannot draw"))
            }));
            panicked = caught.is_err();
            assert!(panicked, "the broken dialog panics");
        }
        caspar_ui::native_dialogs::sync(&ctx, panicked);

        if at >= CHECK_OPEN && at < CLOSE && out.owner_checked.is_none() {
            let dialog = OsWindow::new(TITLE).viewport_id();
            if let (Some(d), Some(root)) = (viewport_owner::window(dialog), root_window()) {
                out.owner_checked =
                    Some(if viewport_owner::owner(dialog) == Some(ViewportId::ROOT) {
                        os::check_owner(&d, &root)
                    } else {
                        Err("eframe has no owner for the dialog".into())
                    });
                out.blocked_while_open = Some(check_blocked(true));
            }
        }
        if at >= CHECK_NESTED && at < NESTED_CLOSE && out.nested.is_none() {
            let outer = OsWindow::new(TITLE).viewport_id();
            let inner = OsWindow::new(NESTED_TITLE).viewport_id();
            if let (Some(o), Some(i)) =
                (viewport_owner::window(outer), viewport_owner::window(inner))
            {
                let blocked = caspar_ui::native_dialogs::blocked();
                out.nested = Some(if viewport_owner::owner(inner) != Some(outer) {
                    Err("the nested box is not owned by the dialog that opened it".into())
                } else if !blocked.contains(&ViewportId::ROOT) || !blocked.contains(&outer) {
                    Err(format!(
                        "main window and dialog should be blocked, blocked: {blocked:?}"
                    ))
                } else if blocked.contains(&inner) {
                    Err("the nested box itself is blocked".into())
                } else {
                    os::check_owner(&i, &o)
                });
            }
        }
        if at >= CHECK_CLOSED && at < PANIC_OPEN && out.enabled_after_close.is_none() {
            out.enabled_after_close = Some(check_blocked(false));
        }
        if at >= CHECK_PANIC && out.enabled_after_panic.is_none() {
            out.enabled_after_panic = Some(check_blocked(false));
        }
        if at >= QUIT || at > Duration::from_secs(30) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

// difference: ui/panicking-dialog-releases-main-window
// difference: ui/wayland-dialogs-have-no-parent
fn main() {
    if std::env::args().any(|a| a == "--list") {
        // libtest's terse list, for runners that list a binary first.
        println!("native_dialog_window: test");
        return;
    }
    if let Some(why) = os::skip() {
        println!("native_dialog_window: skipped ({why})");
        return;
    }
    // Keep the panic of phase 3 quiet; anything else still prints.
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if !info.to_string().contains("a dialog that cannot draw") {
            default_hook(info);
        }
    }));
    let out = Arc::new(Mutex::new(Outcome::default()));
    let probe = Probe {
        started: None,
        held: Duration::ZERO,
        out: out.clone(),
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("main")
            .with_inner_size([400.0, 300.0]),
        // Under Xvfb wgpu finds no surface; glow draws there. Elsewhere
        // keep eframe's default (on macOS glow opens no second window).
        renderer: if cfg!(all(unix, not(target_os = "macos"))) {
            eframe::Renderer::Glow
        } else {
            eframe::Renderer::default()
        },
        ..Default::default()
    };
    eframe::run_native(
        "native-dialog-window",
        options,
        Box::new(move |_| Ok(Box::new(probe))),
    )
    .expect("the window runs");
    let out = out.lock().unwrap().clone();
    println!(
        "main-window passes with the modal dialog open: {}",
        out.passes_while_open
    );
    let step = |name: &str, r: Option<Result<(), String>>| match r {
        Some(Ok(())) => println!("ok: {name}"),
        Some(Err(e)) => panic!("{name}: {e}"),
        None => panic!("{name}: never checked"),
    };
    step(
        "the dialog window is owned by the main window",
        out.owner_checked,
    );
    step(
        "the main window is blocked while the modal is open",
        out.blocked_while_open,
    );
    step(
        "a box opened from the dialog is owned by it and blocks it",
        out.nested,
    );
    step(
        "the main window takes input after the dialog closes",
        out.enabled_after_close,
    );
    step(
        "a dialog that panics every pass does not keep the main window blocked",
        out.enabled_after_panic,
    );
    // A 10 ms timer over 1.5 s: well under 150 still shows the passes went on.
    assert!(
        out.passes_while_open >= 20,
        "main-window passes stopped behind the dialog: {}",
        out.passes_while_open
    );
    println!("native_dialog_window: ok");
}

#[cfg(all(unix, not(target_os = "macos")))]
mod os {
    use eframe::winit::raw_window_handle::{HasWindowHandle as _, RawWindowHandle};
    use eframe::winit::window::Window;
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _};

    pub fn skip() -> Option<&'static str> {
        // Pin X11 even where a Wayland compositor runs too.
        std::env::remove_var("WAYLAND_DISPLAY");
        std::env::var_os("DISPLAY")
            .is_none()
            .then_some("no DISPLAY")
    }

    fn xid(window: &Window) -> Option<u32> {
        match window.window_handle().ok()?.as_raw() {
            RawWindowHandle::Xlib(h) => u32::try_from(h.window).ok(),
            RawWindowHandle::Xcb(h) => Some(h.window.get()),
            _ => None,
        }
    }

    /// X11 has no disabled windows; the client's own block is checked.
    pub fn input_enabled(_window: &Window) -> Option<bool> {
        None
    }

    pub fn check_owner(dialog: &Window, owner: &Window) -> Result<(), String> {
        let (dialog, owner) = (
            xid(dialog).ok_or("the dialog is not an X window")?,
            xid(owner).ok_or("the main window is not an X window")?,
        );
        let (conn, _) = x11rb::connect(None).map_err(|e| e.to_string())?;
        let transient = conn
            .get_property(
                false,
                dialog,
                AtomEnum::WM_TRANSIENT_FOR,
                AtomEnum::WINDOW,
                0,
                1,
            )
            .map_err(|e| e.to_string())?
            .reply()
            .map_err(|e| e.to_string())?;
        let got: Vec<u32> = transient.value32().into_iter().flatten().collect();
        if got != vec![owner] {
            return Err(format!("WM_TRANSIENT_FOR is {got:?}, want [{owner}]"));
        }
        let atom = |name: &str| {
            conn.intern_atom(false, name.as_bytes())
                .ok()
                .and_then(|c| c.reply().ok())
                .map(|r| r.atom)
                .ok_or_else(|| format!("no atom {name}"))
        };
        let types = conn
            .get_property(
                false,
                dialog,
                atom("_NET_WM_WINDOW_TYPE")?,
                AtomEnum::ATOM,
                0,
                4,
            )
            .map_err(|e| e.to_string())?
            .reply()
            .map_err(|e| e.to_string())?;
        let got: Vec<u32> = types.value32().into_iter().flatten().collect();
        if got != vec![atom("_NET_WM_WINDOW_TYPE_DIALOG")?] {
            return Err(format!(
                "_NET_WM_WINDOW_TYPE is {got:?}, want the dialog type"
            ));
        }
        Ok(())
    }
}

#[cfg(windows)]
mod os {
    use eframe::winit::raw_window_handle::{HasWindowHandle as _, RawWindowHandle};
    use eframe::winit::window::Window;
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindow, GW_OWNER};

    pub fn skip() -> Option<&'static str> {
        (std::env::var_os("CASPAR_NATIVE_DIALOG_TEST").is_none())
            .then_some("set CASPAR_NATIVE_DIALOG_TEST=1 to run")
    }

    fn hwnd(window: &Window) -> Option<HWND> {
        match window.window_handle().ok()?.as_raw() {
            RawWindowHandle::Win32(h) => Some(h.hwnd.get() as HWND),
            _ => None,
        }
    }

    pub fn input_enabled(window: &Window) -> Option<bool> {
        let hwnd = hwnd(window)?;
        // SAFETY: a live window's handle, by value.
        Some(unsafe { IsWindowEnabled(hwnd) } != 0)
    }

    pub fn check_owner(dialog: &Window, owner: &Window) -> Result<(), String> {
        let (dialog, owner) = (
            hwnd(dialog).ok_or("the dialog has no HWND")?,
            hwnd(owner).ok_or("the main window has no HWND")?,
        );
        // SAFETY: a live window's handle and a command, by value.
        let got = unsafe { GetWindow(dialog, GW_OWNER) };
        if got != owner {
            return Err(format!("the dialog's owner is {got:?}, want {owner:?}"));
        }
        Ok(())
    }
}

#[cfg(target_os = "macos")]
mod os {
    use eframe::winit::window::Window;

    pub fn skip() -> Option<&'static str> {
        (std::env::var_os("CASPAR_NATIVE_DIALOG_TEST").is_none())
            .then_some("set CASPAR_NATIVE_DIALOG_TEST=1 to run")
    }

    /// macOS has no disabled windows; the client's own block is checked.
    pub fn input_enabled(_window: &Window) -> Option<bool> {
        None
    }

    /// Qt dialogs are ordinary windows on macOS: no owner to check (the
    /// modal one only gets `NSModalPanelWindowLevel`).
    pub fn check_owner(_dialog: &Window, _owner: &Window) -> Result<(), String> {
        Ok(())
    }
}

//! A modal dialog in a real system window (EL-2), on a real X server: the
//! dialog window is owned by the main window (`WM_TRANSIENT_FOR`, dialog
//! type, modal state, as Qt's xcb plugin sets them), and the main window's
//! passes keep running behind it, as playout does behind a Qt `exec()`.
//!
//! Needs `DISPLAY` (CI runs it under Xvfb); prints "skipped" without one.
//! Not a libtest harness: winit wants its event loop on the main thread.

#[cfg(all(unix, not(target_os = "macos")))]
fn main() {
    imp::main();
}

#[cfg(not(all(unix, not(target_os = "macos"))))]
fn main() {
    println!("native_dialog_window: X11 only, skipped");
}

#[cfg(all(unix, not(target_os = "macos")))]
mod imp {
    use std::time::{Duration, Instant};

    use caspar_common::os_window::OsWindow;
    use eframe::egui;
    use eframe::viewport_owner;
    use eframe::winit::raw_window_handle::{HasWindowHandle as _, RawWindowHandle};
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _};

    /// Passes with the dialog open, the hint check, the block seen.
    type Outcome = (u32, Option<Result<(), String>>, bool);

    /// How long the dialog stays open while the main window's passes are
    /// counted.
    const OPEN_FOR: Duration = Duration::from_millis(1500);

    #[derive(Default)]
    struct Probe {
        started: Option<Instant>,
        dialog_since: Option<Instant>,
        passes_while_open: u32,
        dialog_passes: u32,
        checked: Option<Result<(), String>>,
        blocked_seen: bool,
    }

    fn xid(window: &eframe::winit::window::Window) -> Option<u32> {
        match window.window_handle().ok()?.as_raw() {
            RawWindowHandle::Xlib(h) => u32::try_from(h.window).ok(),
            RawWindowHandle::Xcb(h) => Some(h.window.get()),
            _ => None,
        }
    }

    fn check_hints(dialog: u32, owner: u32) -> Result<(), String> {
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

    impl eframe::App for Probe {
        fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
            caspar_ui::native_dialogs::install();
            let ctx = ui.ctx().clone();
            let started = *self.started.get_or_insert_with(Instant::now);
            // A playout timer: the main window asks for a pass every 10 ms.
            ctx.request_repaint_after(Duration::from_millis(10));
            ui.label("main window");
            if started.elapsed() > Duration::from_millis(300) {
                let since = *self.dialog_since.get_or_insert_with(Instant::now);
                self.passes_while_open += 1;
                let r = OsWindow::new("Auto-Loop Delay")
                    .modal(true)
                    .resizable(false)
                    .default_size([260.0, 110.0])
                    .show(&ctx, |ui| {
                        ui.label("dialog");
                    });
                assert!(r.native, "the dialog has a system window of its own");
                self.dialog_passes += 1;
                let changes = caspar_ui::native_dialogs::sync(&ctx);
                self.blocked_seen |= changes.disable.contains(&egui::ViewportId::ROOT);
                if self.checked.is_none() {
                    let dialog = OsWindow::new("Auto-Loop Delay").viewport_id();
                    if let (Some(d), Some(root)) = (
                        viewport_owner::window(dialog),
                        viewport_owner::window(egui::ViewportId::ROOT),
                    ) {
                        if viewport_owner::owner(dialog) != Some(egui::ViewportId::ROOT) {
                            self.checked = Some(Err("eframe has no owner for the dialog".into()));
                        } else if let (Some(d), Some(root)) = (xid(&d), xid(&root)) {
                            // The hints are set when the window first exists.
                            self.checked = Some(check_hints(d, root));
                        }
                    }
                }
                if since.elapsed() > OPEN_FOR {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            } else {
                caspar_ui::native_dialogs::sync(&ctx);
            }
            if started.elapsed() > Duration::from_secs(20) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    pub fn main() {
        if std::env::var_os("DISPLAY").is_none() {
            println!("native_dialog_window: no DISPLAY, skipped");
            return;
        }
        // Pin X11 even where WAYLAND_DISPLAY is set.
        std::env::remove_var("WAYLAND_DISPLAY");
        let result = std::sync::Arc::new(std::sync::Mutex::new(None));
        let out = result.clone();
        struct Report(std::sync::Arc<std::sync::Mutex<Option<Outcome>>>, Probe);
        impl eframe::App for Report {
            fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
                self.1.ui(ui, frame);
                *self.0.lock().unwrap() = Some((
                    self.1.passes_while_open,
                    self.1.checked.clone(),
                    self.1.blocked_seen,
                ));
            }
        }
        let options = eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_title("main")
                .with_inner_size([400.0, 300.0]),
            ..Default::default()
        };
        eframe::run_native(
            "native-dialog-window",
            options,
            Box::new(move |_| Ok(Box::new(Report(out, Probe::default())))),
        )
        .expect("the window runs");
        let (passes, checked, blocked) = result.lock().unwrap().clone().expect("the window drew");
        println!("main-window passes with the modal dialog open: {passes}");
        checked
            .expect("the dialog's window was found")
            .expect("the dialog window carries Qt's dialog hints");
        assert!(
            blocked,
            "the main window was blocked while the modal dialog was open"
        );
        // 10 ms timer over 1.5 s; well under that on a slow CI box still
        // shows the passes did not stop.
        assert!(
            passes >= 20,
            "main-window passes stopped behind the dialog: {passes}"
        );
        println!("native_dialog_window: ok");
    }
}

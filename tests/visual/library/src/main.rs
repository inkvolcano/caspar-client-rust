//! Renders the Library and Action panels from the visual-parity fixture, one
//! PNG per state, for `tests/visual/library/run.sh` (item 183). The C++ side
//! is `tests/visual/library/cpp/harness.cpp`; both take the same arguments:
//!
//! ```text
//! FIXTURE=tests/visual/library/fixture.sql \
//!   cargo run -p caspar-visual-library -- \
//!   <db> <theme> <out-dir> <width> <height> <name>:<state>...
//! ```
//!
//! States: `tools audio images templates videos data presets` (that tool box
//! page open), `filter` (Videos, "clip" applied), `device` (Videos, only
//! Backup in the device filter), `selected` (Videos, 2nd row selected),
//! `action-empty`, `action-tiles` (the Action panel, empty / with the
//! original's thirteen commented-out "123456789" tiles).
//!
//! The Library is drawn inside a one-tab `egui_dock` area with the shell's
//! dock style, theme colours and tab-bar menu, as `hosted::Library` puts it
//! in the window; the Action panel is drawn bare, as `HostedAction::below`
//! does.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use caspar_db::Database;
use caspar_panel_action::{ActionList, ActionPanel};
use caspar_panel_library::{DbViewModel, LibraryPanel, Modifiers, Page};
use caspar_ui::theme::{self, Theme};
use eframe::egui;
use egui_dock::{DockArea, DockState, TabViewer};

struct Shot {
    name: String,
    state: String,
}

struct Viewer<'a> {
    library: &'a mut LibraryPanel<DbViewModel>,
}

impl TabViewer for Viewer<'_> {
    type Tab = &'static str;

    fn id(&mut self, tab: &mut Self::Tab) -> egui::Id {
        egui::Id::unique(*tab)
    }

    fn title(&mut self, tab: &mut Self::Tab) -> egui::WidgetText {
        (*tab).into()
    }

    fn ui(&mut self, ui: &mut egui::Ui, _tab: &mut Self::Tab) {
        // As `hosted::Library::ui` draws it in the window.
        self.library.set_own_header(false);
        self.library.ui(ui);
        caspar_ui::dock::tab_bar_corner(ui, ui.scope_id().with("library-menu"), |ui| {
            self.library.menu_button(ui);
        });
    }

    fn is_closeable(&self, _tab: &Self::Tab) -> bool {
        false
    }
}

struct App {
    theme: Theme,
    library: LibraryPanel<DbViewModel>,
    action: ActionPanel<ActionList>,
    dock: DockState<&'static str>,
    shots: Vec<Shot>,
    out: PathBuf,
    next: usize,
    frames: u32,
    waiting: bool,
    done: Arc<AtomicBool>,
}

fn page(state: &str) -> Page {
    match state {
        "tools" => Page::Tools,
        "audio" => Page::Audio,
        "images" => Page::Still,
        "templates" => Page::Template,
        "data" => Page::Data,
        "presets" => Page::Preset,
        _ => Page::Movie,
    }
}

impl App {
    /// Delivers what the panel fired back to it, as the shell's bus does
    /// (`caspar_panel_library::bridge::pump`), until it settles.
    fn pump(&mut self) {
        for _ in 0..16 {
            let events = self.library.view_model_mut().take_events();
            if events.is_empty() {
                break;
            }
            for event in &events {
                self.library.handle(event);
            }
        }
    }

    /// Puts the panels in the state a shot wants, from the start state (no
    /// filter, "All" devices, nothing selected).
    fn set_state(&mut self, state: &str) {
        if state.starts_with("action") {
            self.action.model.labels = if state == "action-tiles" {
                vec!["123456789".to_string(); 13]
            } else {
                Vec::new()
            };
            return;
        }
        if !self.library.filter_text().is_empty() {
            self.library.set_filter_text("");
            self.library.filter_library();
        }
        if !self.library.device_filter().items()[0].1 {
            self.library.press_device(0);
        }
        self.library.set_page(page(state));
        match state {
            "filter" => {
                self.library.set_filter_text("clip");
                self.library.filter_library();
            }
            "device" => {
                let index = self
                    .library
                    .device_filter()
                    .items()
                    .iter()
                    .position(|(text, _)| text == "Backup")
                    .expect("Backup in the device filter");
                self.library.press_device(index);
            }
            "selected" => {
                // After the refresh, which clears the selection, as the
                // harness selects after its events have settled.
                self.pump();
                self.library.click(Page::Movie, 1, Modifiers::default());
            }
            _ => {}
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let Some((name, state)) = self
            .shots
            .get(self.next)
            .map(|s| (s.name.clone(), s.state.clone()))
        else {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        };
        let is_action = state.starts_with("action");
        if self.frames == 0 {
            self.set_state(&state);
        }
        self.pump();

        let palette = self.theme.effective_palette();
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::color(palette.window)))
            .show(ui, |ui| {
                if is_action {
                    self.action.ui(ui);
                } else {
                    let style = palette.dock_style(ui.style());
                    let mut viewer = Viewer {
                        library: &mut self.library,
                    };
                    DockArea::new(&mut self.dock)
                        .style(style)
                        .show_close_buttons(false)
                        .show_add_buttons(false)
                        .show_leaf_close_all_buttons(false)
                        .show_leaf_collapse_buttons(false)
                        .draggable_tabs(false)
                        .show_inside(ui, &mut viewer);
                }
            });

        // Let layout settle for a few frames, then ask for the screenshot
        // and wait for it to be written.
        self.frames += 1;
        if self.waiting && self.done.load(Ordering::SeqCst) {
            self.done.store(false, Ordering::SeqCst);
            self.next += 1;
            self.frames = 0;
            self.waiting = false;
        } else if self.frames == 8 && !self.waiting {
            self.waiting = true;
            let path = self.out.join(format!("{name}.png"));
            let done = self.done.clone();
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(
                egui::ScreenshotCallback::new(move |image| {
                    let rgba: Vec<u8> = image.pixels().iter().flat_map(|c| c.to_array()).collect();
                    image::RgbaImage::from_raw(image.width() as u32, image.height() as u32, rgba)
                        .expect("screenshot size")
                        .save(&path)
                        .expect("write screenshot");
                    println!("{}", path.display());
                    done.store(true, Ordering::SeqCst);
                }),
            ));
        }
        ctx.request_repaint();
    }
}

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 6 {
        eprintln!(
            "usage: visual_library <db> <theme> <out-dir> <width> <height> <name>:<state>..."
        );
        std::process::exit(2);
    }
    let theme = Theme::from_config(&args[1]);
    let out = PathBuf::from(&args[2]);
    let width: f32 = args[3].parse().expect("width");
    let height: f32 = args[4].parse().expect("height");
    let shots = args[5..]
        .iter()
        .map(|s| {
            let (name, state) = s.split_once(':').expect("<name>:<state>");
            Shot {
                name: name.to_string(),
                state: state.to_string(),
            }
        })
        .collect();

    let db = Database::open(&args[0]).expect("open database");
    db.initialize().expect("initialize database");
    if let Ok(path) = std::env::var("FIXTURE") {
        let sql = std::fs::read_to_string(&path).expect("read fixture");
        db.with_connection(|c| c.execute_batch(&sql))
            .expect("apply fixture");
    }
    let db = Arc::new(db);

    let mut library = LibraryPanel::new(DbViewModel::new(db.clone()));
    for device in db.get_devices() {
        library.on_device_added(&device.address);
    }
    library.load_library();
    library.set_style(caspar_ui::host::library_style::library_style(theme, ""));
    let action_theme = caspar_panel_action::Theme::from_name(theme.name()).unwrap_or_default();
    let action = ActionPanel::new(ActionList::new(action_theme));

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([width, height])
            .with_resizable(false)
            .with_title("visual_library"),
        // glow, as the visual parity pictures expect: with wgpu also
        // enabled, eframe would default to wgpu (docs/software-rendering.md).
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        "visual_library",
        options,
        Box::new(move |cc| {
            cc.egui_ctx.set_fonts(theme::fonts());
            theme::apply(&cc.egui_ctx, theme, 12.0);
            caspar_ui::install_image_loaders(&cc.egui_ctx);
            Ok(Box::new(App {
                theme,
                library,
                action,
                dock: DockState::new(vec!["Library"]),
                shots,
                out,
                next: 0,
                frames: 0,
                waiting: false,
                done: Arc::new(AtomicBool::new(false)),
            }))
        }),
    )
}

//! The real window without a screen: [`caspar_ui::CasparApp`] on a fresh
//! database in a temporary home, drawn frame by frame as eframe would, with
//! the textures egui asks the renderer to create and free kept count of.

use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::time::Duration;

use caspar_core::client::DatabaseSource;
use caspar_rundown_io::FileDialog;
use caspar_ui::host::rundown_file::FileDialogs;
use caspar_ui::menu::Command;
use caspar_ui::{CasparApp, Options};
use eframe::egui::{
    self, Context, Event, Key, Modifiers, Pos2, RawInput, Rect, TextureId, Vec2, ViewportId,
};

const SIZE: Vec2 = Vec2::new(1460.0, 950.0);

/// File > Open and Save As answered from a queue (empty: Cancel).
#[derive(Default)]
struct Answers(std::sync::Arc<std::sync::Mutex<VecDeque<String>>>);

impl FileDialogs for Answers {
    fn open(&mut self, _: &FileDialog) -> std::task::Poll<String> {
        std::task::Poll::Ready(self.0.lock().unwrap().pop_front().unwrap_or_default())
    }
    fn save(&mut self, _: &FileDialog) -> std::task::Poll<String> {
        std::task::Poll::Ready(self.0.lock().unwrap().pop_front().unwrap_or_default())
    }
}

/// The window, its database and home folder, and what it has drawn.
pub struct Window {
    screen: Screen,
    app: CasparApp,
    frame: eframe::Frame,
    answers: std::sync::Arc<std::sync::Mutex<VecDeque<String>>>,
    home: tempfile::TempDir,
}

impl Window {
    /// The client as `main` starts it, on a new database under a temporary
    /// `HOME` (set for the whole process: call this before anything reads
    /// it, and once per test binary).
    pub fn open() -> Self {
        Self::open_with_servers(&[])
    }

    /// [`Window::open`] with these servers (name, local port) in Settings,
    /// so the client connects to them as it starts.
    pub fn open_with_servers(servers: &[(&str, u16)]) -> Self {
        let home = tempfile::tempdir().expect("a temporary home");
        std::env::set_var("HOME", home.path());
        std::env::set_var("USERPROFILE", home.path());
        // Windows takes the home folder from the profile, not %USERPROFILE%.
        std::env::set_var("CASPAR_TEST_HOME", home.path());
        for var in ["DISPLAY", "WAYLAND_DISPLAY", "WAYLAND_SOCKET"] {
            std::env::remove_var(var);
        }
        let database = home.path().join("Database.s3db");
        {
            let db = caspar_db::Database::open(&database).expect("a database");
            db.initialize().expect("the database initializes");
            // A new database on Windows starts with the server "Localhost".
            for seeded in db.get_devices() {
                db.delete_device(seeded.id);
            }
            for (name, port) in servers {
                db.insert_device(&server_row(name, *port))
                    .expect("the server row");
            }
            // What's New would open by itself ten seconds in, part way
            // through a run, and stay open: as if "Don't show on startup"
            // had been ticked. tests/dialogs.rs opens and closes it.
            db.update_configuration(&caspar_db::ConfigurationModel::new(
                0,
                "HideWhatsNew",
                "true",
            ));
            // The daily server release check makes its first request to
            // GitHub a minute in, through the shared HTTP client: the
            // likely source of a one-off step seen in CI (a thread and a
            // descriptor that came and went, about 50 KB kept; what kept
            // it was not found). It is not something opened and closed.
            db.update_configuration(&caspar_db::ConfigurationModel::new(
                0,
                "ServerReleaseCheck",
                "false",
            ));
        }
        let ctx = Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = CasparApp::new(
            &cc,
            Options {
                database: Some(DatabaseSource::File(database)),
                ..Default::default()
            },
        );
        let answers = std::sync::Arc::default();
        app.set_file_dialogs(Box::new(Answers(std::sync::Arc::clone(&answers))));
        let mut window = Window {
            screen: Screen::with_context(ctx),
            app,
            frame: eframe::Frame::_new_kittest(),
            answers,
            home,
        };
        // The system fonts arrive from a background thread (a few MB): wait
        // for them, or they land in whatever a test measures next.
        let until = std::time::Instant::now() + Duration::from_secs(20);
        while !caspar_ui::emoji_font::settled() && std::time::Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
        }
        // Queued menu commands run once the window has been up half a second.
        window.frames(3);
        std::thread::sleep(Duration::from_millis(550));
        window.frames(3);
        window
    }

    /// The temporary home folder.
    pub fn home(&self) -> &Path {
        self.home.path()
    }

    /// The window.
    pub fn app(&mut self) -> &mut CasparApp {
        &mut self.app
    }

    /// The egui context.
    pub fn ctx(&self) -> &Context {
        &self.screen.ctx
    }

    /// The textures egui keeps on the renderer.
    pub fn textures(&self) -> usize {
        self.screen.textures()
    }

    /// The next File > Open or Save As dialog answers `path`.
    pub fn answer_file_dialog(&self, path: &Path) {
        self.answers
            .lock()
            .unwrap()
            .push_back(path.to_string_lossy().replace('\\', "/"));
    }

    /// Picks `command` from the menu and draws a frame to run it.
    pub fn command(&mut self, command: Command) {
        self.app.queue_command(command);
        self.frames(1);
    }

    /// Presses and releases `key` with `modifiers`, in one frame.
    pub fn key(&mut self, key: Key, modifiers: Modifiers) {
        let events = vec![
            Event::Key {
                key,
                physical_key: Some(key),
                pressed: true,
                repeat: false,
                modifiers,
            },
            Event::Key {
                key,
                physical_key: Some(key),
                pressed: false,
                repeat: false,
                modifiers,
            },
        ];
        self.frame_with(events);
    }

    /// Draws `n` frames with no input.
    pub fn frames(&mut self, n: usize) {
        for _ in 0..n {
            self.frame_with(Vec::new());
        }
    }

    /// One frame with these input events.
    pub fn frame_with(&mut self, events: Vec<Event>) {
        let app = &mut self.app;
        let frame = &mut self.frame;
        self.screen.run(events, |ui| {
            eframe::App::logic(app, ui.ctx(), frame);
            eframe::App::ui(app, ui, frame);
        });
    }

    /// The texts the last frame painted (visible ones), in paint order.
    pub fn texts(&self) -> &[(String, Rect)] {
        &self.screen.texts
    }

    /// Clicks the last-painted (topmost) text that reads `label`, as a
    /// mouse press and release on its centre. False when none is painted.
    pub fn click_text(&mut self, label: &str) -> bool {
        let Some(rect) = self
            .screen
            .texts
            .iter()
            .rev()
            .find(|(text, _)| text == label)
            .map(|(_, rect)| *rect)
        else {
            return false;
        };
        self.click(rect.center());
        true
    }

    /// Clicks the close box in the title bar of the egui window titled
    /// `title` (an `egui::Window` with `.open(..)` and no id of its own).
    /// False when there is no such window.
    pub fn close_window(&mut self, title: &str) -> bool {
        let Some(rect) = self
            .screen
            .ctx
            // `Window::new(title)`'s area id.
            .memory(|m| m.area_rect(egui::Id::unique(Some(std::borrow::Cow::Borrowed(title)))))
        else {
            return false;
        };
        let Some(title_rect) = self
            .screen
            .texts
            .iter()
            .rev()
            .find(|(text, r)| text == title && rect.contains(r.center()))
            .map(|(_, r)| *r)
        else {
            return false;
        };
        // The close box is square, the title bar's height, at its right end
        // inside the window's frame.
        let y = title_rect.center().y;
        let side = title_rect.height();
        let x = rect.right()
            - self
                .screen
                .ctx
                .global_style()
                .spacing
                .window_margin
                .rightf()
            - side / 2.0;
        self.click(Pos2::new(x, y));
        true
    }

    /// Whether the last frame painted `text`.
    pub fn shows(&self, text: &str) -> bool {
        self.screen.texts.iter().any(|(t, _)| t == text)
    }

    /// A left click at `pos`: move there, press, release, over three frames.
    pub fn click(&mut self, pos: Pos2) {
        self.frame_with(vec![Event::PointerMoved(pos)]);
        let button = |pressed| Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.frame_with(vec![button(true)]);
        self.frame_with(vec![button(false)]);
        self.frame_with(vec![Event::PointerGone]);
    }

    /// A rundown file in the home folder, written once.
    pub fn write_file(&self, name: &str, contents: &str) -> PathBuf {
        let path = self.home.path().join(name);
        std::fs::write(&path, contents).expect("a rundown file");
        path
    }
}

/// A Settings > Servers row for a server on this machine.
fn server_row(name: &str, port: u16) -> caspar_db::DeviceModel {
    caspar_db::DeviceModel::new(
        0,
        name,
        "127.0.0.1",
        i32::from(port),
        "",
        "",
        "",
        "",
        "No",
        0,
        "",
        0,
        0,
    )
}

/// An egui context drawn frame by frame without a window, keeping count of
/// the textures it asks the renderer to hold, and of the texts it painted.
pub struct Screen {
    ctx: Context,
    textures: HashSet<TextureId>,
    texts: Vec<(String, Rect)>,
    frames: u64,
}

impl Default for Screen {
    fn default() -> Self {
        Self::with_context(Context::default())
    }
}

impl Screen {
    fn with_context(ctx: Context) -> Self {
        Screen {
            ctx,
            textures: HashSet::new(),
            texts: Vec::new(),
            frames: 0,
        }
    }

    /// The textures egui keeps on the renderer.
    pub fn textures(&self) -> usize {
        self.textures.len()
    }

    /// The egui context.
    pub fn ctx(&self) -> &Context {
        &self.ctx
    }

    /// One frame of `draw` with these input events, then tessellated as
    /// eframe does (where the galley and font caches fill).
    pub fn run(&mut self, events: Vec<Event>, draw: impl FnMut(&mut egui::Ui)) {
        self.frames += 1;
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
            events,
            focused: true,
            time: Some(self.frames as f64 / 60.0),
            ..Default::default()
        };
        let info = input.viewports.entry(ViewportId::ROOT).or_default();
        info.native_pixels_per_point = Some(1.0);
        info.monitor_size = Some(Vec2::new(1920.0, 1080.0));
        info.inner_rect = Some(Rect::from_min_size(Pos2::ZERO, SIZE));
        info.focused = Some(true);
        let mut output = self.ctx.run_ui(input, draw);
        // What the renderer is told to keep and to drop.
        self.textures
            .extend(output.textures_delta.set.keys().copied());
        for id in &output.textures_delta.free {
            self.textures.remove(id);
        }
        output.textures_delta.clear();
        self.texts.clear();
        for clipped in &output.shapes {
            collect_texts(&clipped.shape, clipped.clip_rect, &mut self.texts);
        }
        let _ = self.ctx.tessellate(output.shapes, output.pixels_per_point);
    }
}

fn collect_texts(shape: &egui::Shape, clip: Rect, out: &mut Vec<(String, Rect)>) {
    match shape {
        egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| collect_texts(s, clip, out)),
        egui::Shape::Text(t) => {
            let text = t.galley.text().trim().to_string();
            let rect = t.galley.rect.translate(t.pos.to_vec2());
            if !text.is_empty() && clip.intersects(rect) {
                out.push((text, rect.intersect(clip)));
            }
        }
        _ => {}
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        self.app.shut_down();
    }
}

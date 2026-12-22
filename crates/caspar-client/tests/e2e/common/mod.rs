//! The operator: the real client window (`caspar_ui::CasparApp`, started the
//! way `main` starts it, on a database with one server) driven through
//! egui_kittest by keys, mouse and the AccessKit tree, as a person at the
//! desk would. The server is a [`FakeServer`] on a local socket, so a test
//! asserts on the AMCP bytes the window sends, and screenshots come from a
//! CPU renderer ([`SoftRenderer`]) so they need no GPU and look the same on
//! every machine with the same operating system.

pub mod fake_server;
pub mod soft_render;

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use caspar_core::client::DatabaseSource;
use caspar_rundown_io::FileDialog;
use caspar_ui::host::rundown_file::FileDialogs;
use caspar_ui::{CasparApp, Options};
use eframe::egui::{self, accesskit::Role, Event, Key, Modifiers, PointerButton, Pos2, Rect};
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use image::RgbaImage;

pub use fake_server::{Clip, FakeServer};
pub use soft_render::SoftRenderer;

/// The window's size: MainWindow.ui's, as `caspar_ui::run` opens it.
const WINDOW: egui::Vec2 = egui::vec2(1460.0, 950.0);

/// How long any one thing the operator waits for may take on a loaded CI
/// machine.
const PATIENCE: Duration = Duration::from_secs(20);

/// The server's name in the database, as the rundown rows show it.
pub const SERVER: &str = "main";

/// The key the client's shortcuts call Ctrl: Ctrl on Windows and Linux, ⌘
/// on macOS (Qt's `Qt::CTRL`), as the keyboard reports it there.
pub fn ctrl() -> Modifiers {
    if cfg!(target_os = "macos") {
        Modifiers::MAC_CMD | Modifiers::COMMAND
    } else {
        Modifiers::CTRL | Modifiers::COMMAND
    }
}

/// The client keeps its home folder in `HOME`/`USERPROFILE`, which is the
/// process's: one window at a time.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// The answers the next Open and Save dialogs give, in order. Once
/// [`Operator::cancel_file_dialogs`] is on, a dialog with no answer waiting
/// is written down by its title and cancelled, as Esc does.
#[derive(Clone, Default)]
pub struct Dialogs(
    Arc<Mutex<VecDeque<String>>>,
    Arc<Mutex<Option<Vec<String>>>>,
);

impl Dialogs {
    fn next(&mut self, dialog: &FileDialog) -> String {
        if let Some(answer) = self.0.lock().unwrap().pop_front() {
            return answer;
        }
        if let Some(seen) = self.1.lock().unwrap().as_mut() {
            seen.push(dialog.title.to_string());
            return String::new();
        }
        panic!("a file dialog nobody expected: {}", dialog.title)
    }
}

impl FileDialogs for Dialogs {
    fn open(&mut self, dialog: &FileDialog) -> std::task::Poll<String> {
        std::task::Poll::Ready(self.next(dialog))
    }

    fn save(&mut self, dialog: &FileDialog) -> std::task::Poll<String> {
        std::task::Poll::Ready(self.next(dialog))
    }
}

/// How [`Operator::start_setup`] starts the client.
pub struct Setup<'a> {
    /// The server's media folder.
    pub clips: Vec<Clip>,
    /// Settings (`Key`, `Value`) in the database.
    pub settings: &'a [(&'a str, &'a str)],
    /// The server's name in the database; `None` for a database with no
    /// server.
    pub server: Option<&'a str>,
    /// Writes a rundown into the home folder (given) and returns its path,
    /// which the client opens at start.
    pub rundown: Option<fn(&Path) -> String>,
}

/// The person at the desk.
pub struct Operator {
    pub harness: Harness<'static, CasparApp>,
    pub server: FakeServer,
    dialogs: Dialogs,
    renderer: SoftRenderer,
    home: tempfile::TempDir,
    /// The window asked to close (ViewportCommand::Close) and the
    /// operating system's close request is on its way back.
    closing: bool,
    /// The window closed: it asked to, and did not cancel the request.
    pub quit: bool,
    /// The window is full screen (the last ViewportCommand::Fullscreen).
    pub fullscreen: bool,
    _one: MutexGuard<'static, ()>,
}

impl Operator {
    /// Starts the client on a fresh home folder with one server, `main`,
    /// whose media folder holds `clips`, and waits until the Library lists
    /// them.
    pub fn start(clips: Vec<Clip>) -> Operator {
        Operator::start_with(clips, &[])
    }

    /// [`start`](Self::start) with these settings (`Key`, `Value`) in the
    /// database, as Settings would have saved them.
    pub fn start_with(clips: Vec<Clip>, settings: &[(&str, &str)]) -> Operator {
        Operator::start_setup(Setup {
            clips,
            settings,
            server: Some(SERVER),
            rundown: None,
        })
    }

    /// Starts the client as [`Setup`] says: the server's name (or no
    /// server at all) and a rundown opened at start (`--rundown`). With a
    /// server it waits for the Library's listing, with a rundown for its
    /// rows.
    pub fn start_setup(setup: Setup<'_>) -> Operator {
        let Setup {
            clips,
            settings,
            server: server_name,
            rundown,
        } = setup;
        let one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        let home = tempfile::tempdir().unwrap();
        // `home_dir()` in caspar-core and Qt's QDir::homePath in
        // caspar-settings both read these.
        std::env::set_var("HOME", home.path());
        std::env::set_var("USERPROFILE", home.path());
        // Windows takes the home folder from the profile, not %USERPROFILE%.
        std::env::set_var("CASPAR_TEST_HOME", home.path());
        let videos = clips.iter().filter(|c| c.kind == "MOVIE").count();
        let server = FakeServer::start(clips);

        let database = home.path().join("Database.s3db");
        {
            let db = caspar_db::Database::open(&database).unwrap();
            db.initialize().unwrap();
            // Only the fake server: on Windows `initialize` seeds a
            // 'Localhost' device, which would reach a real local server.
            for device in db.get_devices() {
                db.delete_device(device.id);
            }
            if let Some(name) = server_name {
                db.insert_device(&caspar_db::DeviceModel::new(
                    0,
                    name,
                    "127.0.0.1",
                    i32::from(server.port()),
                    "",
                    "",
                    "",
                    "",
                    "No",
                    2,
                    "1080i5000,1080i5000",
                    0,
                    0,
                ))
                .unwrap();
            }
            // The desk ticked "Don't show on startup" long ago: no What's
            // New window ten seconds in.
            db.update_configuration(&caspar_db::ConfigurationModel::new(
                0,
                "HideWhatsNew",
                "true",
            ));
            for (name, value) in settings {
                db.update_configuration(&caspar_db::ConfigurationModel::new(0, *name, *value));
            }
        }

        let renderer = SoftRenderer::default();
        let home_path = home.path().to_path_buf();
        let operator_has_rundown = rundown.is_some();
        let dialogs = Dialogs::default();
        let answers = dialogs.clone();
        let harness = Harness::builder()
            .with_size(WINDOW)
            // The same shortcut texts (Ctrl, not ⌘) on every machine.
            .with_os(egui::os::OperatingSystem::Nix)
            .with_step_dt(0.02)
            // kittest's own check that every widget is named runs before
            // the window names its splitters (a11y::name_splitters); the
            // window's audits are caspar-ui's a11y tests (docs/accessibility.md).
            .with_accessibility_check(false)
            .renderer(renderer.clone())
            .build_eframe(move |cc| {
                let mut app = CasparApp::new(
                    cc,
                    Options {
                        database: Some(DatabaseSource::File(database)),
                        rundown: rundown.map(|path| path(home_path.as_path())),
                        // The snapshots are drawn with the bundled fonts
                        // whatever emoji font the machine has.
                        no_system_emoji: true,
                        ..Default::default()
                    },
                );
                app.set_file_dialogs(Box::new(answers));
                app
            });
        let mut operator = Operator {
            harness,
            server,
            dialogs,
            renderer,
            home,
            closing: false,
            quit: false,
            fullscreen: false,
            _one: one,
        };
        if server_name.is_some() {
            let videos = format!("Videos ({})", videos);
            operator.wait_for(&format!("the Library to list {videos}"), |op| {
                op.text_rect(&videos).is_some()
            });
        }
        if operator_has_rundown {
            operator.wait_for("the rundown's rows", |op| !op.rundown_rows().is_empty());
        }
        operator
    }

    /// The client's home folder for this run.
    pub fn home(&self) -> &Path {
        self.home.path()
    }

    /// From now on, file dialogs nobody answered with
    /// [`will_choose`](Self::will_choose) are cancelled and their titles kept
    /// for [`take_file_dialogs`](Self::take_file_dialogs).
    /// The window's other dialogs (`caspar_ui::picker`: Export Run Sheet,
    /// Settings' folders...) are cancelled the same way.
    pub fn cancel_file_dialogs(&self) {
        *self.dialogs.1.lock().unwrap() = Some(Vec::new());
        let seen = self.dialogs.1.clone();
        caspar_ui::picker::set_launcher(Box::new(move |request| {
            if let Some(titles) = seen.lock().unwrap().as_mut() {
                titles.push(request.title.clone());
            }
            let (send, receive) = std::sync::mpsc::channel();
            let _ = send.send(None);
            receive
        }));
    }

    /// The titles of the file dialogs cancelled since the last call.
    pub fn take_file_dialogs(&self) -> Vec<String> {
        self.dialogs
            .1
            .lock()
            .unwrap()
            .as_mut()
            .map(std::mem::take)
            .unwrap_or_default()
    }

    /// Answers the next file dialog with `path`.
    pub fn will_choose(&self, path: &Path) {
        self.dialogs
            .0
            .lock()
            .unwrap()
            .push_back(path.to_string_lossy().replace('\\', "/"));
    }

    /// One frame of the window, then a short real pause, so the client's
    /// timers and its server connection (on their own threads) move on.
    pub fn frame(&mut self) {
        let asked = self.closing;
        if asked {
            // What the operating system does with ViewportCommand::Close:
            // it asks the window again (close_requested), which may cancel.
            self.harness
                .input_mut()
                .viewports
                .entry(egui::ViewportId::ROOT)
                .or_default()
                .events
                .push(egui::ViewportEvent::Close);
        }
        self.harness.step();
        let commands: Vec<egui::ViewportCommand> = self
            .harness
            .output()
            .viewport_output
            .values()
            .flat_map(|v| v.commands.iter().cloned())
            .collect();
        let close = commands.contains(&egui::ViewportCommand::Close);
        for command in &commands {
            if let egui::ViewportCommand::Fullscreen(on) = command {
                self.fullscreen = *on;
            }
        }
        let cancel = commands.contains(&egui::ViewportCommand::CancelClose);
        if asked {
            self.closing = false;
            if !cancel {
                self.quit = true;
            }
        } else if close && !self.quit {
            self.closing = true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }

    /// Frames for `time`, as the window draws while the operator waits.
    pub fn frames_for(&mut self, time: Duration) {
        let end = Instant::now() + time;
        while Instant::now() < end {
            self.frame();
        }
    }

    /// Clicks the rundown's `n`th row (top to bottom, as shown) with
    /// `modifiers`.
    pub fn click_row(&mut self, n: usize, modifiers: Modifiers) {
        let at = self
            .harness
            .query_all_by_role(Role::TreeItem)
            .nth(n)
            .unwrap_or_else(|| panic!("no rundown row {n}: {:?}", self.rundown_rows()))
            .rect()
            .center();
        self.click_at(at, modifiers);
    }

    /// `n` frames.
    pub fn frames(&mut self, n: usize) {
        for _ in 0..n {
            self.frame();
        }
    }

    /// Draws frames until `done` holds; fails the test naming `what` if it
    /// does not within [`PATIENCE`].
    pub fn wait_for(&mut self, what: &str, mut done: impl FnMut(&mut Operator) -> bool) {
        let deadline = Instant::now() + PATIENCE;
        loop {
            self.frame();
            if done(self) {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "timed out waiting for {what}; the server got {:?}; the window shows:\n{:#?}",
                self.server.lines(),
                self.harness.root()
            );
        }
    }

    /// Waits until the server has received `lines` (in that order, nothing
    /// but polling between them is allowed after `mark`) and returns
    /// everything the operator's actions sent after `mark`.
    pub fn expect_amcp(&mut self, mark: usize, lines: &[&str]) -> Vec<String> {
        let mut sent;
        let want: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
        let deadline = Instant::now() + PATIENCE;
        loop {
            self.frame();
            sent = self.server.since(mark);
            if sent.len() >= want.len() {
                break;
            }
            if Instant::now() > deadline {
                break;
            }
        }
        assert_eq!(sent, want, "AMCP sent to the server");
        sent
    }

    /// Lets the window settle and checks nothing more reached the server
    /// after `mark` than `lines`.
    pub fn expect_no_more_amcp(&mut self, mark: usize, lines: &[&str]) {
        self.frames(30);
        let sent = self.server.since(mark);
        assert_eq!(sent, lines, "AMCP sent to the server");
    }

    /// Presses and lets go of `key` with `modifiers`, a frame each.
    pub fn press(&mut self, modifiers: Modifiers, key: Key) {
        self.key(modifiers, key, true);
        self.key(modifiers, key, false);
    }

    /// One key event with a frame after it.
    pub fn key(&mut self, modifiers: Modifiers, key: Key, pressed: bool) {
        self.harness.event(Event::ModifiersChanged(modifiers));
        self.harness.event(Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers,
        });
        self.frame();
    }

    /// Every piece of text the last frame painted where it can be seen,
    /// with where (in points): what the operator reads on screen. Rows the
    /// AccessKit tree does not name (the Library's) are found this way.
    pub fn texts(&self) -> Vec<(String, Rect)> {
        let mut texts = Vec::new();
        for clipped in &self.harness.output().shapes {
            collect_texts(&clipped.shape, clipped.clip_rect, &mut texts);
        }
        texts
    }

    /// Where the text `text` is painted, if it is.
    pub fn text_rect(&self, text: &str) -> Option<Rect> {
        self.texts()
            .into_iter()
            .find(|(t, _)| t == text)
            .map(|(_, rect)| rect)
    }

    /// Where the node labelled `label` is on screen.
    pub fn rect_of(&self, label: &str) -> Rect {
        self.harness.get_by_label(label).rect()
    }

    /// Clicks the node labelled `label`.
    pub fn click(&mut self, label: &str) {
        let at = self.rect_of(label).center();
        self.click_at(at, Modifiers::NONE);
    }

    /// Clicks at `at` with the primary button.
    pub fn click_at(&mut self, at: Pos2, modifiers: Modifiers) {
        self.harness.event(Event::ModifiersChanged(modifiers));
        self.harness.event(Event::PointerMoved(at));
        self.frame();
        for pressed in [true, false] {
            self.harness.event(Event::PointerButton {
                pos: at,
                button: PointerButton::Primary,
                pressed,
                modifiers,
            });
            self.frame();
        }
        self.harness.event(Event::ModifiersChanged(Modifiers::NONE));
        self.frame();
    }

    /// Picks `entry` ("Save As...") from the main menu `menu` ("File") with
    /// the mouse.
    pub fn menu(&mut self, menu: &str, entry: &str) {
        self.click(menu);
        let wanted = format!(" {entry} ");
        let find = |op: &Operator| {
            // Menu entries carry QMenu's roles (a11y::menu_role).
            op.harness
                .query_all_by_role(Role::MenuItem)
                .chain(op.harness.query_all_by_role(Role::MenuItemCheckBox))
                .chain(op.harness.query_all_by_role(Role::Button))
                .find(|n| {
                    let label = n.accesskit_node().label().unwrap_or_default();
                    format!(" {} ", label.trim()).contains(&wanted)
                })
                .map(|n| n.rect())
        };
        self.wait_for(&format!("{menu} > {entry}"), |op| find(op).is_some());
        let at = find(self).unwrap().center();
        self.click_at(at, Modifiers::NONE);
        self.frames(3);
    }

    /// Drags with the mouse from `from` to `to`, moving in small steps as a
    /// hand does, so egui sees a drag start and the target sees it hover.
    pub fn drag(&mut self, from: Pos2, to: Pos2) {
        self.harness.event(Event::PointerMoved(from));
        self.frame();
        self.harness.event(Event::PointerButton {
            pos: from,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        });
        self.frame();
        const STEPS: usize = 12;
        for step in 1..=STEPS {
            let at = from + (to - from) * (step as f32 / STEPS as f32);
            self.harness.event(Event::PointerMoved(at));
            self.frame();
        }
        self.frames(2);
        self.harness.event(Event::PointerButton {
            pos: to,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        });
        self.frames(3);
    }

    /// The `n`th (from 0, top to bottom in the tree) node with `role` and
    /// `label`: the Inspector has two fields called Duration, say.
    fn nth<'a>(&'a self, role: Role, label: &'a str, n: usize) -> egui_kittest::Node<'a> {
        self.harness
            .query_all_by_role_and_label(role, label)
            .nth(n)
            .unwrap_or_else(|| panic!("no {role:?} {label:?} number {n} in the window"))
    }

    /// Types `text` over what the text field `label` holds and presses
    /// Enter, as `editingFinished` wants. The field is reached through
    /// AccessKit (as a screen reader would), so a field scrolled out of a
    /// small panel can still be typed in.
    pub fn type_into(&mut self, label: &str, text: &str) {
        self.nth(Role::TextInput, label, 0).focus();
        self.frame();
        self.press(ctrl(), Key::A);
        self.harness.event(Event::Text(text.to_string()));
        self.frame();
        self.press(Modifiers::NONE, Key::Enter);
        self.frames(2);
    }

    /// Sets the `n`th spin box called `label` to `value` (AccessKit's
    /// SetValue, what a screen reader's "set value" does).
    pub fn set_number(&mut self, label: &str, n: usize, value: f64) {
        self.nth(Role::SpinButton, label, n)
            .set_value_accesskit(value);
        self.frames(2);
    }

    /// The value the `n`th node with `role` and `label` shows.
    pub fn value_of(&self, role: Role, label: &str, n: usize) -> String {
        self.nth(role, label, n).value().unwrap_or_default()
    }

    /// Ticks or clears the check box `label` (AccessKit's Click).
    pub fn toggle(&mut self, label: &str) {
        self.nth(Role::CheckBox, label, 0).click_accesskit();
        self.frames(2);
    }

    /// Whether the check box `label` is ticked.
    pub fn is_ticked(&self, label: &str) -> bool {
        self.nth(Role::CheckBox, label, 0)
            .accesskit_node()
            .toggled()
            .is_some_and(|t| t == egui::accesskit::Toggled::True)
    }

    /// The rundown row whose screen-reader name starts with `name`.
    pub fn row_rect(&self, name: &str) -> Rect {
        self.harness
            .query_all_by_role(Role::TreeItem)
            .find(|row| {
                row.accesskit_node()
                    .label()
                    .is_some_and(|l| l.starts_with(name))
            })
            .unwrap_or_else(|| panic!("no rundown row {name:?}: {:?}", self.rundown_rows()))
            .rect()
    }

    /// Clicks the rundown row named `name`, with `modifiers` (Ctrl, Shift).
    pub fn select_row(&mut self, name: &str, modifiers: Modifiers) {
        let at = self.row_rect(name).center();
        self.click_at(at, modifiers);
    }

    /// The Rundown panel's tree, where rows are and drops land.
    pub fn rundown_area(&self) -> Rect {
        self.harness
            .get_by_role_and_label(Role::Tree, "Rundown")
            .rect()
    }

    /// The rundown's rows, top to the bottom of the last one: what a
    /// picture of the rundown holds (the empty space under them changes
    /// with the panels around it).
    pub fn rows_area(&self) -> Rect {
        let mut area = self.rundown_area();
        area.max.y = self
            .harness
            .query_all_by_role(Role::TreeItem)
            .map(|row| row.rect().max.y)
            .fold(area.min.y, f32::max);
        area
    }

    /// A point in the empty part of the rundown, below its last row: a drop
    /// there adds at the end.
    pub fn rundown_end(&self) -> Pos2 {
        let area = self.rundown_area();
        let bottom = self
            .harness
            .query_all_by_role(Role::TreeItem)
            .map(|row| row.rect().max.y)
            .fold(area.min.y, f32::max);
        Pos2::new(area.center().x, (bottom + 60.0).min(area.max.y - 10.0))
    }

    /// Opens the Library page whose title starts with `page` ("Videos",
    /// "Images") and drags `clip` from it to `to`.
    pub fn drag_clip(&mut self, page: &str, clip: &str, to: Pos2) {
        if self.text_rect(clip).is_none() {
            let title = self
                .texts()
                .into_iter()
                .find(|(t, _)| t.starts_with(&format!("{page} (")))
                .unwrap_or_else(|| panic!("no Library page {page}"))
                .1;
            self.click_at(title.center(), Modifiers::NONE);
        }
        let from = self
            .text_rect(clip)
            .unwrap_or_else(|| panic!("{clip} is not in the Library's {page}"))
            .center();
        self.drag(from, to);
    }

    /// The labels of the rows the Rundown panel's tree shows, top to bottom.
    pub fn rundown_rows(&self) -> Vec<String> {
        // The rows are the tree's items; egui puts them beside the tree's
        // own node rather than under it. No other panel has tree items.
        self.harness
            .query_all_by_role(Role::TreeItem)
            .map(|row| row.accesskit_node().label().unwrap_or_default())
            .collect()
    }

    /// Renders the window and checks the part inside `area` (in points)
    /// against `tests/e2e/snapshots/<name>.png`. With `UPDATE_SNAPSHOTS=1`,
    /// or when there is no picture yet, it is written instead (and a missing
    /// picture fails the test, so a new one is looked at before it is
    /// committed).
    pub fn snapshot(&mut self, name: &str, area: Rect) {
        let image = self
            .renderer
            .render(&self.harness.ctx, self.harness.output());
        let ppp = self.harness.ctx.pixels_per_point();
        let x = (area.min.x * ppp).max(0.0) as u32;
        let y = (area.min.y * ppp).max(0.0) as u32;
        let w = ((area.width() * ppp) as u32).min(image.width() - x);
        let h = ((area.height() * ppp) as u32).min(image.height() - y);
        let actual = image::imageops::crop_imm(&image, x, y, w, h).to_image();
        check_snapshot(name, &actual);
    }
}

fn collect_texts(shape: &egui::Shape, clip: Rect, texts: &mut Vec<(String, Rect)>) {
    match shape {
        egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| collect_texts(s, clip, texts)),
        egui::Shape::Text(t) => {
            let text = t.galley.text().trim().to_string();
            let rect = t.galley.rect.translate(t.pos.to_vec2()).intersect(clip);
            if !text.is_empty() && rect.is_positive() {
                texts.push((text, rect));
            }
        }
        _ => {}
    }
}

fn snapshot_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/e2e/snapshots")
}

/// How far a pixel may be off (per channel, of 255) before it counts as
/// different: float rounding differs a little between CPUs.
const PIXEL_TOLERANCE: u8 = 24;
/// How many different pixels a picture may have, per thousand.
const DIFFERENT_PER_MILLE: u64 = 2;

/// The committed picture's file. Text is drawn as Qt draws it on each system,
/// so each has its own: Semibold on whole pixels on Windows
/// (`theme::body_weight`, `theme::whole_pixel_advances`), unhinted on macOS
/// (`theme::FONT_HINTING`), `{name}.png` elsewhere. With those three set by
/// hand a Linux machine draws the other systems' pictures too.
fn snapshot_file(name: &str) -> String {
    if cfg!(windows) {
        format!("{name}.windows.png")
    } else if cfg!(target_os = "macos") {
        format!("{name}.macos.png")
    } else {
        format!("{name}.png")
    }
}

fn check_snapshot(name: &str, actual: &RgbaImage) {
    let path = snapshot_dir().join(snapshot_file(name));
    let update = std::env::var_os("UPDATE_SNAPSHOTS").is_some();
    if update || !path.exists() {
        std::fs::create_dir_all(snapshot_dir()).unwrap();
        actual.save(&path).unwrap();
        assert!(
            update,
            "no snapshot {name} yet: wrote {}; look at it and commit it",
            path.display()
        );
        return;
    }
    let expected = image::open(&path).unwrap().to_rgba8();
    let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join("e2e-snapshots");
    std::fs::create_dir_all(&out).unwrap();
    let new = out.join(format!("{name}.new.png"));
    if expected.dimensions() != actual.dimensions() {
        actual.save(&new).unwrap();
        panic!(
            "snapshot {name} is {:?}, the window now draws {:?}: see {}",
            expected.dimensions(),
            actual.dimensions(),
            new.display()
        );
    }
    let mut diff = RgbaImage::new(actual.width(), actual.height());
    let mut different = 0u64;
    for ((a, e), d) in actual
        .pixels()
        .zip(expected.pixels())
        .zip(diff.pixels_mut())
    {
        let off =
            a.0.iter()
                .zip(e.0)
                .any(|(a, e)| a.abs_diff(e) > PIXEL_TOLERANCE);
        if off {
            different += 1;
            d.0 = [255, 0, 255, 255];
        } else {
            d.0 = [e.0[0] / 3, e.0[1] / 3, e.0[2] / 3, 255];
        }
    }
    let total = u64::from(actual.width()) * u64::from(actual.height());
    if different * 1000 > total * DIFFERENT_PER_MILLE {
        actual.save(&new).unwrap();
        let diff_path = out.join(format!("{name}.diff.png"));
        diff.save(&diff_path).unwrap();
        panic!(
            "snapshot {name}: {different} of {total} pixels differ; the window now draws {} \
             (differences in {}). Run with UPDATE_SNAPSHOTS=1 if the change is right.",
            new.display(),
            diff_path.display()
        );
    }
}

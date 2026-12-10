//! Every click with every modifier on the rundown, in the real window,
//! against the original (work item 394).
//!
//! `oracle/rundown_mouse/build.sh` opens `oracle/rundown_mouse/rundown.xml`
//! in the original's own `RundownTreeWidget` and clicks it through Qt's input
//! path, case by case from `oracle/rundown_mouse/cases.txt` (left, right and
//! middle button; no modifier, Ctrl, Shift, Ctrl+Shift; rows, a group, a
//! row inside a group, its indentation, the space under the rows; single
//! and double clicks; longer sequences). After each step it writes the
//! selection (in the order it was made), the current row, whether the tree
//! has the keyboard focus, which groups are open, what the Inspector was
//! last sent and whether the context menu opened, to
//! `tests/golden/rundown_mouse.golden`.
//!
//! This test opens the same rundown in [`CasparApp`], clicks the same points
//! (found from the rows' AccessKit nodes), and must write the same. Set
//! `RUNDOWN_MOUSE_OUT=<file>` to keep what the Rust window wrote.

#![allow(
    clippy::disallowed_methods,
    reason = "the Inspector's 500 ms resend guard runs on the wall clock"
)]

use std::fmt::Write as _;
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::Duration;

use caspar_core::client::DatabaseSource;
use caspar_rundown_io::FileDialog;
use caspar_ui::host::rundown_file::FileDialogs;
use caspar_ui::{CasparApp, Options};
use eframe::egui::{
    self, accesskit, Context, Event, Modifiers, PointerButton, Pos2, RawInput, Rect, Vec2,
    ViewportId,
};

const SIZE: Vec2 = Vec2::new(1460.0, 1300.0);
const GOLDEN: &str = include_str!("golden/rundown_mouse.golden");
const CASES: &str = include_str!("../../../oracle/rundown_mouse/cases.txt");
const RUNDOWN: &str = include_str!("../../../oracle/rundown_mouse/rundown.xml");
/// The rows inside a group: indented by the tree's 20 px.
const CHILDREN: [&str; 2] = ["G1", "G2"];

/// File > Open and Save As: Cancel.
struct Cancel;

impl FileDialogs for Cancel {
    fn open(&mut self, _: &FileDialog) -> std::task::Poll<String> {
        std::task::Poll::Ready(String::new())
    }
    fn save(&mut self, _: &FileDialog) -> std::task::Poll<String> {
        std::task::Poll::Ready(String::new())
    }
}

fn home() -> &'static tempfile::TempDir {
    static HOME: OnceLock<tempfile::TempDir> = OnceLock::new();
    HOME.get_or_init(|| {
        let home = tempfile::tempdir().expect("a temporary home");
        std::env::set_var("HOME", home.path());
        std::env::set_var("USERPROFILE", home.path());
        // Windows takes the home folder from the profile, not %USERPROFILE%.
        std::env::set_var("CASPAR_TEST_HOME", home.path());
        for var in ["DISPLAY", "WAYLAND_DISPLAY", "WAYLAND_SOCKET"] {
            std::env::remove_var(var);
        }
        home
    })
}

fn one_at_a_time() -> MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// A rundown row as AccessKit has it: its label and where it is drawn.
#[derive(Clone, Debug)]
struct Row {
    label: String,
    rect: Rect,
}

struct Window {
    ctx: Context,
    app: CasparApp,
    frame: eframe::Frame,
    time: f64,
    rows: Vec<Row>,
    _turn: MutexGuard<'static, ()>,
}

impl Window {
    fn open() -> Self {
        let turn = one_at_a_time();
        let home = home().path().to_path_buf();
        let database = home.join("Database.s3db");
        {
            let db = caspar_db::Database::open(&database).expect("a database");
            db.initialize().expect("the database initializes");
            db.update_configuration(&caspar_db::ConfigurationModel::new(
                0,
                "HideWhatsNew",
                "true",
            ));
        }
        let path = home.join("rundown.xml");
        std::fs::write(&path, RUNDOWN).expect("the rundown file");
        let ctx = Context::default();
        ctx.enable_accesskit();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = CasparApp::new(
            &cc,
            Options {
                database: Some(DatabaseSource::File(database)),
                rundown: Some(path.to_string_lossy().replace('\\', "/")),
                ..Default::default()
            },
        );
        app.set_file_dialogs(Box::new(Cancel));
        let mut window = Window {
            ctx,
            app,
            frame: eframe::Frame::_new_kittest(),
            time: 0.0,
            rows: Vec::new(),
            _turn: turn,
        };
        window.frames(3);
        std::thread::sleep(Duration::from_millis(550));
        window.frames(3);
        window
    }

    fn frames(&mut self, n: usize) {
        for _ in 0..n {
            self.frame_with(Vec::new());
        }
    }

    fn frame_with(&mut self, events: Vec<Event>) {
        self.time += 1.0 / 60.0;
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
            events,
            focused: true,
            time: Some(self.time),
            ..Default::default()
        };
        let info = input.viewports.entry(ViewportId::ROOT).or_default();
        info.native_pixels_per_point = Some(1.0);
        info.monitor_size = Some(Vec2::new(2560.0, 1440.0));
        info.inner_rect = Some(Rect::from_min_size(Pos2::ZERO, SIZE));
        info.focused = Some(true);
        let app = &mut self.app;
        let frame = &mut self.frame;
        let mut output = self.ctx.run_ui(input, |ui| {
            eframe::App::logic(app, ui.ctx(), frame);
            eframe::App::ui(app, ui, frame);
        });
        output.textures_delta.clear();
        if let Some(update) = output.platform_output.accesskit_update.take() {
            self.read_tree(&update);
        }
    }

    /// The rundown rows and whether the tree has the focus, from the
    /// AccessKit tree the frame made.
    fn read_tree(&mut self, update: &accesskit::TreeUpdate) {
        self.rows.clear();
        let mut tree = None;
        for (id, node) in &update.nodes {
            match node.role() {
                accesskit::Role::TreeItem => {
                    let (Some(label), Some(b)) = (node.label(), node.bounds()) else {
                        continue;
                    };
                    let label = label.split(',').next().unwrap_or_default().to_string();
                    let rect = Rect::from_min_max(
                        Pos2::new(b.x0 as f32, b.y0 as f32),
                        Pos2::new(b.x1 as f32, b.y1 as f32),
                    );
                    self.rows.push(Row { label, rect });
                }
                accesskit::Role::Tree if node.label() == Some("Rundown") => tree = Some(*id),
                _ => {}
            }
        }
        self.rows
            .sort_by(|a, b| a.rect.top().total_cmp(&b.rect.top()));
        let _ = tree;
    }

    /// Whether the rundown tree in front has the keyboard focus (its one
    /// Tab stop, `("rundown-tree", tab)`).
    fn tree_focused(&mut self) -> bool {
        let tab = self.app.hosted().rundown.model.active_tab().expect("a tab");
        let tree = egui::Id::NULL.with(("rundown-tree", tab.0));
        self.ctx.memory(|m| m.focused()) == Some(tree)
    }

    /// Starts a case: the rundown as the file has it, nothing selected,
    /// the keyboard focus elsewhere, the Inspector sent nothing yet.
    fn reset(&mut self) {
        // As the original leaves a rundown it opened: the first row current
        // and selected, no anchor.
        let model = &mut self.app.hosted().rundown.model;
        model.forget_mouse();
        model.edit(|r| {
            let first = r.tree().children(None).first().copied();
            r.select(first, &first.into_iter().collect::<Vec<_>>());
            let ids = r.tree().all();
            for id in ids {
                if r.tree().is_group(id) {
                    let open = r.tree().item(id).label == "G";
                    r.set_expanded(id, open);
                }
            }
        });
        self.ctx.memory_mut(|m| {
            if let Some(id) = m.focused() {
                m.surrender_focus(id);
            }
        });
        egui::Popup::close_all(&self.ctx);
        self.frames(2);
        self.app.hosted().inspector.forget_rundown_selection();
        self.frames(2);
    }

    fn row(&self, label: &str) -> Option<&Row> {
        self.rows.iter().find(|r| r.label == label)
    }

    /// Where a case's target is: as the oracle picks it.
    fn point(&self, target: &str) -> Option<Pos2> {
        if target == "empty" {
            let bottom = self
                .rows
                .iter()
                .map(|r| r.rect.bottom())
                .fold(0.0, f32::max);
            let left = self.rows.first()?.rect.left();
            return Some(Pos2::new(left + 60.0, bottom + 20.0));
        }
        let (label, at) = target.split_once('@').unwrap_or((target, ""));
        let row = self.row(label)?;
        let indent = if CHILDREN.contains(&label) { 20.0 } else { 0.0 };
        let y = row.rect.center().y;
        Some(match at {
            "indent" => Pos2::new(row.rect.left() + 4.0, y),
            "right" => Pos2::new(row.rect.right() - 10.0, y),
            _ => Pos2::new(row.rect.left() + indent + 60.0, y),
        })
    }

    fn step(&mut self, line: &str) -> Result<bool, String> {
        let f: Vec<&str> = line.split_whitespace().collect();
        let [kind, button, mods, target] = f[..] else {
            return Err("bad step".into());
        };
        let button = match button {
            "left" => PointerButton::Primary,
            "right" => PointerButton::Secondary,
            "middle" => PointerButton::Middle,
            _ => return Err("bad button".into()),
        };
        let mut m = Modifiers::NONE;
        if mods.contains("ctrl") {
            m |= Modifiers::CTRL | Modifiers::COMMAND;
        }
        if mods.contains("shift") {
            m |= Modifiers::SHIFT;
        }
        let pos = self
            .point(target)
            .ok_or_else(|| format!("no row {target}"))?;
        // Apart from the last step by more than a double click's time.
        self.time += 1.0;
        self.frame_with(vec![Event::PointerMoved(pos), Event::ModifiersChanged(m)]);
        let clicks = if kind == "dclick" { 2 } else { 1 };
        let mut menu = false;
        for _ in 0..clicks {
            for pressed in [true, false] {
                self.frame_with(vec![Event::PointerButton {
                    pos,
                    button,
                    pressed,
                    modifiers: m,
                }]);
                menu |= egui::Popup::is_any_open(&self.ctx);
            }
        }
        self.frame_with(vec![Event::ModifiersChanged(Modifiers::NONE)]);
        menu |= egui::Popup::is_any_open(&self.ctx);
        egui::Popup::close_all(&self.ctx);
        self.frame_with(vec![Event::PointerMoved(pos + Vec2::new(1.0, 0.0))]);
        self.frames(1);
        Ok(menu)
    }

    fn state(&mut self, menu: bool) -> String {
        let label = |r: &caspar_rundown::Rundown<caspar_commands::Command>, id| {
            r.tree().item(id).label.clone()
        };
        let focused = self.tree_focused();
        let shown = self.app.hosted().inspector.last_rundown_selection();
        let r = self.app.hosted().rundown.model.rundown();
        let selected: Vec<String> = r
            .selected_in_pick_order()
            .into_iter()
            .map(|id| label(r, id))
            .collect();
        let current = r.current().map_or("-".to_string(), |id| label(r, id));
        let mut expanded = Vec::new();
        for &id in r.tree().children(None) {
            if r.tree().is_group(id) {
                expanded.push(format!(
                    "{}:{}",
                    label(r, id),
                    u8::from(r.tree().node(id).expanded)
                ));
            }
        }
        let inspector = match shown {
            Some((raw, count)) => {
                let id = r.tree().all().into_iter().find(|id| id.raw() == raw);
                format!("{}/{count}", id.map_or("?".into(), |id| label(r, id)))
            }
            None => "-".to_string(),
        };
        format!(
            "selected={} current={current} focus={} expanded={} inspector={inspector} menu={}",
            if selected.is_empty() {
                "-".to_string()
            } else {
                selected.join(",")
            },
            if focused { "tree" } else { "other" },
            expanded.join(","),
            u8::from(menu),
        )
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        self.app.shut_down();
    }
}

#[test]
fn every_click_matches_the_original() {
    let mut w = Window::open();
    let mut out = String::new();
    for line in CASES.lines() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with("=== ") {
            w.reset();
            writeln!(out, "{line}").unwrap();
            let state = w.state(false);
            writeln!(out, "{state}").unwrap();
            continue;
        }
        writeln!(out, "> {line}").unwrap();
        match w.step(line) {
            Ok(menu) => {
                let state = w.state(menu);
                writeln!(out, "{state}").unwrap();
            }
            Err(problem) => writeln!(out, "{problem}").unwrap(),
        }
    }
    if let Ok(path) = std::env::var("RUNDOWN_MOUSE_OUT") {
        std::fs::write(path, &out).expect("RUNDOWN_MOUSE_OUT");
    }
    let mut failures = Vec::new();
    let mut case = "";
    for (want, got) in GOLDEN.lines().zip(out.lines()) {
        if want.starts_with("=== ") {
            case = want;
        }
        if want != got {
            failures.push(format!("{case}\n  C++:  {want}\n  Rust: {got}"));
        }
    }
    assert_eq!(GOLDEN.lines().count(), out.lines().count(), "line count");
    assert!(
        failures.is_empty(),
        "{} lines differ from the original:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

//! Arrange the panels, quit, start again: the same layout (item 235).
//!
//! Everything here goes through the real window ([`CasparApp`] on a database
//! file, driven with pointer events and menu commands) rather than through
//! `caspar-settings` or the layout code alone: a panel collapsed from its ≡
//! menu, a panel dragged taller on its dock separator, View > Simple Mode and
//! a named layout applied in Settings must all be in the database when the
//! window closes, written as the C++ client writes them, and must give the
//! same dock when the window is opened again on that database.
//!
//! The same database then opens in the C++ client: tools/layout-carryover
//! (docs/parity/layout-carryover.md) dumps both clients' layouts and compares
//! them. `LAYOUT_CARRYOVER_OUT=<dir>` makes these tests leave their
//! databases there for it.

#![allow(
    clippy::disallowed_methods,
    reason = "tests and examples may wait for threads, servers and clocks"
)]

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use caspar_core::client::DatabaseSource;
use caspar_ui::dock::Tab;
use caspar_ui::menu::Command;
use caspar_ui::{CasparApp, Options};
use eframe::egui::{Pos2, Rect, Vec2};
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;

/// MainWindow.ui's size (`caspar_ui::window::DEFAULT_SIZE`).
const SIZE: Vec2 = Vec2::new(1460.0, 950.0);

/// One window at a time: the client keeps a few process-wide settings
/// (meter clip, colours), and `HOME` is the process's.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// A database the C++ client could open, in a temporary home.
struct Venue {
    home: tempfile::TempDir,
}

impl Venue {
    fn new() -> Self {
        let home = tempfile::tempdir().expect("a temporary home");
        std::env::set_var("HOME", home.path());
        std::env::set_var("USERPROFILE", home.path());
        // Windows takes the home folder from the profile, not %USERPROFILE%.
        std::env::set_var("CASPAR_TEST_HOME", home.path());
        for var in ["DISPLAY", "WAYLAND_DISPLAY", "WAYLAND_SOCKET"] {
            std::env::remove_var(var);
        }
        let venue = Venue { home };
        let db = caspar_db::Database::open(venue.database()).expect("a database");
        db.initialize().expect("the database initializes");
        // What's New would open over the panels ten seconds in.
        db.update_configuration(&caspar_db::ConfigurationModel::new(
            0,
            "HideWhatsNew",
            "true",
        ));
        venue
    }

    fn database(&self) -> PathBuf {
        self.home.path().join("Database.s3db")
    }

    fn config(&self, name: &str) -> String {
        let db = caspar_db::Database::open(self.database()).expect("the database");
        db.get_configuration_by_name(name).value
    }

    fn set(&self, name: &str, value: &str) {
        let db = caspar_db::Database::open(self.database()).expect("the database");
        db.update_configuration(&caspar_db::ConfigurationModel::new(0, name, value));
    }

    fn all_config(&self) -> Vec<(String, String)> {
        let db = caspar_db::Database::open(self.database()).expect("the database");
        let mut rows: Vec<(String, String)> = db.get_all_configurations().into_iter().collect();
        rows.sort();
        rows
    }

    /// Leaves the database for tools/layout-carryover when asked to.
    fn keep(&self, name: &str) {
        if let Ok(dir) = std::env::var("LAYOUT_CARRYOVER_OUT") {
            std::fs::create_dir_all(&dir).expect("the output folder");
            std::fs::copy(
                self.database(),
                Path::new(&dir).join(format!("{name}.s3db")),
            )
            .expect("the database copied");
        }
    }

    fn open(&self) -> Window {
        let database = self.database();
        let mut harness = Harness::builder()
            .with_size(SIZE)
            .with_max_steps(8)
            // Accessibility has its own audits (the accessibility audits own that).
            .with_accessibility_check(false)
            .build_eframe(move |cc| {
                CasparApp::new(
                    cc,
                    Options {
                        database: Some(DatabaseSource::File(database)),
                        ..Default::default()
                    },
                )
            });
        harness.run_steps(3);
        // Queued menu commands run once the window has been up half a second.
        std::thread::sleep(Duration::from_millis(550));
        harness.run_steps(3);
        Window { harness }
    }
}

struct Window {
    harness: Harness<'static, CasparApp>,
}

/// What the dock shows: each tab with its place, rounded to whole points.
type Places = Vec<(String, [i32; 4])>;

fn tab_name(tab: &Tab) -> String {
    match tab {
        Tab::Panel(id) => id.clone(),
        Tab::Rundown => "<rundown>".into(),
        Tab::SimpleMode => "<simple mode>".into(),
    }
}

/// The same dock, to within a point: the Server Status sizes to what it
/// drew, which can round one point apart from one start to the next. In a
/// column with a panel that sizes to what it drew (`dock::sizes_to_content`:
/// Server Status, Activity) the heights are settled from frame to frame,
/// not stored, and can land a box spacing or two apart depending on how
/// the column got there: there the panels' tops and heights may differ by
/// up to 8 points (the panels, their order and columns must still match).
#[track_caller]
fn assert_same(a: &Places, b: &Places) {
    let settling: Vec<i32> = a
        .iter()
        .chain(b)
        .filter(|(id, _)| caspar_ui::dock::sizes_to_content(id))
        .map(|(_, r)| r[0])
        .collect();
    let same = a.len() == b.len()
        && a.iter().zip(b).all(|((ia, ra), (ib, rb))| {
            let slack = if settling.contains(&ra[0]) { 8 } else { 1 };
            ia == ib
                && (ra[0] - rb[0]).abs() <= 1
                && (ra[2] - rb[2]).abs() <= 1
                && (ra[1] - rb[1]).abs() <= slack
                && (ra[3] - rb[3]).abs() <= slack
        });
    assert!(same, "the dock differs:\n{a:?}\n{b:?}");
}

impl Window {
    fn app(&mut self) -> &mut CasparApp {
        self.harness.state_mut()
    }

    fn frames(&mut self, n: usize) {
        self.harness.run_steps(n);
    }

    /// The dock once it has settled: panels that size to what they drew
    /// (Server Status, Activity) take a few frames to lay their column out.
    fn places(&mut self) -> Places {
        let mut last = self.places_now();
        for _ in 0..20 {
            let now = self.places_now();
            if now == last {
                return now;
            }
            last = now;
        }
        last
    }

    fn places_now(&mut self) -> Places {
        self.frames(10);
        let mut places: Places = self
            .app()
            .panel_places()
            .into_iter()
            .map(|(tab, r)| {
                (
                    tab_name(&tab),
                    [
                        r.min.x.round() as i32,
                        r.min.y.round() as i32,
                        r.width().round() as i32,
                        r.height().round() as i32,
                    ],
                )
            })
            .collect();
        places.sort_by_key(|(_, r)| (r[0], r[1]));
        places
    }

    fn rect_of(&mut self, id: &str) -> Rect {
        self.app()
            .panel_places()
            .into_iter()
            .find(|(tab, _)| matches!(tab, Tab::Panel(p) if p == id))
            .map(|(_, r)| r)
            .unwrap_or_else(|| panic!("{id} is not in the dock"))
    }

    fn command(&mut self, command: Command) {
        self.app().queue_command(command);
        self.frames(3);
    }

    /// The panel's ≡ menu, then the entry.
    fn panel_menu(&mut self, id: &str, entry: &str) {
        let panel = self.rect_of(id);
        let menu = self
            .harness
            .query_all_by_label("\u{2261}")
            .chain(self.harness.query_all_by_label("Menu"))
            .filter_map(|n| {
                let r = n.accesskit_node().bounding_box()?;
                let centre = Pos2::new(((r.x0 + r.x1) / 2.0) as f32, ((r.y0 + r.y1) / 2.0) as f32);
                panel.contains(centre).then_some(centre)
            })
            .next()
            .unwrap_or_else(|| panic!("{id} has no \u{2261} menu"));
        // A button with the entry's name outside the menu (the Status Bar's
        // own Expand, right under a collapsed panel) is there before the
        // menu opens.
        let before: Vec<String> = self
            .harness
            .query_all_by_label(entry)
            .map(|n| format!("{:?}", n.accesskit_node().bounding_box()))
            .collect();
        self.click_at(menu);
        self.frames(2);
        // The entry of the menu just opened: the one nearest its button.
        let distance = |n: &egui_kittest::Node<'_>| {
            n.accesskit_node().bounding_box().map_or(f64::MAX, |r| {
                (r.x0 - f64::from(menu.x)).abs() + (r.y0 - f64::from(menu.y)).abs()
            })
        };
        self.harness
            .query_all_by_label(entry)
            .filter(|n| !before.contains(&format!("{:?}", n.accesskit_node().bounding_box())))
            .min_by(|a, b| distance(a).total_cmp(&distance(b)))
            .unwrap_or_else(|| panic!("{id}'s menu has no {entry}"))
            .click();
        self.frames(3);
    }

    fn click_at(&mut self, at: Pos2) {
        self.harness.hover_at(at);
        self.frames(1);
        self.harness.drag_at(at);
        self.frames(1);
        self.harness.drop_at(at);
        self.frames(1);
    }

    /// Drags the dock separator under `id` down by `by` points.
    fn drag_bottom_edge(&mut self, id: &str, by: f32) {
        let panel = self.rect_of(id);
        // The PanelResizeHandle is the column's next item: after the 4 px
        // layout spacing, 6 px high. Grabbed in its middle, not in the gap
        // (where a panel whose content reaches its bottom edge is nearer).
        let handle =
            panel.max.y + caspar_ui::dock::COLUMN_SPACING + caspar_ui::dock::RESIZE_HANDLE / 2.0;
        self.drag(Pos2::new(panel.center().x, handle), Vec2::new(0.0, by));
    }

    /// Drags the dock separator right of `id` by `by` points.
    fn drag_right_edge(&mut self, id: &str, by: f32) {
        let panel = self.rect_of(id);
        self.drag(
            Pos2::new(panel.max.x + 1.0, panel.center().y),
            Vec2::new(by, 0.0),
        );
    }

    fn drag(&mut self, from: Pos2, by: Vec2) {
        self.harness.hover_at(from);
        self.frames(1);
        self.harness.drag_at(from);
        self.frames(1);

        for step in 1..=8 {
            self.harness.hover_at(from + by * step as f32 / 8.0);
            self.frames(1);
        }
        self.harness.drop_at(from + by);
        self.frames(3);
    }

    /// File > Exit as the client quits: everything stored, the database
    /// closed.
    fn quit(mut self) {
        self.app().shut_down();
        drop(self);
    }
}

#[test]
fn an_untouched_layout_comes_back_the_same() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let venue = Venue::new();
    let mut window = venue.open();
    let first = window.places();
    window.quit();
    let mut window = venue.open();
    assert_same(&window.places(), &first);
    window.quit();
    venue.keep("untouched");
}

/// Moving and resizing the window is not stored, in either client: both
/// open at MainWindow.ui's size (fitted to the screen), and only Settings >
/// Start in fullscreen survives a restart.
#[test]
fn a_session_that_only_resizes_the_window_stores_nothing() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let venue = Venue::new();
    let mut window = venue.open();
    let first = window.places();
    window.quit();
    let before = venue.all_config();
    let mut window = venue.open();
    window.harness.set_size(Vec2::new(1200.0, 800.0));
    window.frames(4);
    window.harness.set_size(SIZE);
    window.quit();
    assert_eq!(venue.all_config(), before);
    let mut window = venue.open();
    assert_same(&window.places(), &first);
    window.quit();
}

#[test]
fn panels_collapsed_from_their_menus_come_back_collapsed() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let venue = Venue::new();
    let mut window = venue.open();
    let open = window.places();
    window.panel_menu("Library", "Collapse");
    window.panel_menu("Clock", "Collapse");
    let collapsed = window.places();
    assert_ne!(collapsed, open, "collapsing changes the dock at once");
    window.quit();
    assert_eq!(venue.config("PanelCollapsed_Library"), "true");
    assert_eq!(venue.config("PanelCollapsed_Clock"), "true");
    let mut window = venue.open();
    assert_same(&window.places(), &collapsed);
    // Expanded again: PanelHelper::setPanelCollapsed writes "" back.
    window.panel_menu("Library", "Expand");
    window.quit();
    assert_eq!(venue.config("PanelCollapsed_Library"), "");
    venue.keep("collapsed");
}

#[test]
fn a_panel_dragged_taller_comes_back_at_that_height() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let venue = Venue::new();
    assert_eq!(venue.config("PanelSizeMode_Preview"), "resizable");
    // Preview placed in Settings > Layout on an earlier day, in a column
    // that fits the screen: in one that does not, both clients shrink every
    // stored height by the column's share when the layout is built
    // (`fitPanelHeight`), so a dragged height comes back smaller, the same
    // in each (tools/layout-carryover checks that case against the C++).
    venue.set("LayoutPanel1", "AudioLevels,Preview,Library");
    let mut window = venue.open();
    let before = window.rect_of("Preview").height();
    window.drag_bottom_edge("Preview", 60.0);
    let after = window.rect_of("Preview").height();
    assert!(after > before + 40.0, "Preview {before} -> {after}");
    let dragged = window.places();
    // Stored as `PanelResizeHandle` stores it: the panel's own height when
    // the drag began (the dock cell less its tab bar and margins,
    // `dock::Chrome`) plus how far the separator moved.
    let over = window.app().dock_chrome().over("Preview");
    let resized = window.rect_of("Preview").height();
    window.harness.set_size(SIZE + Vec2::new(0.0, 60.0));
    window.frames(6);
    window.harness.set_size(SIZE);
    window.frames(6);
    // The column was laid out again for the new window height and kept
    // the dragged height, as the handle's setFixedHeight does.
    assert!(
        (window.rect_of("Preview").height() - resized).abs() <= 1.0,
        "Preview {resized} -> {} after a window resize",
        window.rect_of("Preview").height()
    );
    window.quit();
    let stored = venue.config("PreviewPanelHeight");
    let height: f32 = stored.parse().expect("a height was stored");
    assert!(
        (height - (after - over)).abs() <= 1.0,
        "stored {stored} for a {after} cell ({over} of it the dock's)"
    );
    // Built again from what was stored, as `rebuildLayout` builds it: in a
    // column that fits the screen (1080 here) `fitPanelHeight` leaves it as
    // stored, so the dock comes back as it was left.
    let config: caspar_ui::config::Config = venue.all_config().into_iter().collect();
    let layout = caspar_ui::layout::build(&config, &caspar_ui::panels::Panels::new(&config), 1080);
    let slot = layout
        .slots()
        .into_iter()
        .find(|s| s.id == "Preview")
        .expect("Preview placed")
        .clone();
    assert_eq!(slot.height.map(|h| h.to_string()), Some(stored));
    let mut window = venue.open();
    assert_same(&window.places(), &dragged);
    window.quit();
    venue.keep("dragged");
}

#[test]
fn simple_mode_comes_back_on() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let venue = Venue::new();
    let mut window = venue.open();
    window.command(Command::SimpleMode);
    let simple = window.places();
    assert!(simple.iter().any(|(t, _)| t == "<simple mode>"));
    window.quit();
    assert_eq!(venue.config("SimpleMode"), "true");
    let mut window = venue.open();
    assert_same(&window.places(), &simple);
    window.command(Command::SimpleMode);
    window.quit();
    assert_eq!(venue.config("SimpleMode"), "false");
}

/// A named layout with four side columns, applied in Settings > Layout.
#[test]
fn a_layout_preset_applied_in_settings_comes_back() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let venue = Venue::new();
    {
        let db = caspar_db::Database::open(venue.database()).expect("the database");
        db.save_layout_preset("Four columns", "panel", FOUR_COLUMNS);
    }
    let mut window = venue.open();
    let start = window.places();
    window.command(Command::Settings);
    for section in ["Panels", "Layout"] {
        let found = window
            .harness
            .query_all_by_label(section)
            .next()
            .map(|node| {
                node.click();
            });
        if found.is_some() {
            window.frames(3);
        }
    }
    // The only saved layout is the one shown (LayoutPresetBar::refresh).
    window.harness.get_by_label("Apply").click();
    window.frames(3);
    window.harness.get_by_label("OK").click();
    window.frames(6);
    let four = window.places();
    assert_ne!(four, start);
    // The layout collapsed the Clock. Collapsing and expanding another panel
    // from its menu leaves it so.
    let clock = window.rect_of("Clock").height();
    window.panel_menu("Library", "Collapse");
    window.panel_menu("Library", "Expand");
    window.frames(6);
    assert!(
        (window.rect_of("Clock").height() - clock).abs() <= 1.0,
        "Clock {clock} -> {}",
        window.rect_of("Clock").height()
    );
    window.quit();
    assert_eq!(
        venue.config("LayoutColumnOrder"),
        "panel1,panel2,mainwindow,panel3,panel4"
    );
    let mut window = venue.open();
    assert_same(&window.places(), &four);
    window.quit();
    venue.keep("four-columns");
}

/// Only the separator directly under a panel stands in for its
/// `PanelResizeHandle`: the one above it, or a click anywhere else, stores
/// nothing for it.
#[test]
fn only_the_separator_under_a_panel_stores_its_height() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let venue = Venue::new();
    venue.set("LayoutPanel1", "AudioLevels,Preview,Library");
    let mut window = venue.open();
    let before = window.rect_of("Preview").height();
    // Under the Audio Levels, which has no handle, there is nothing to
    // drag (the C++ column has only its 4 px spacing there): Preview keeps
    // its height.
    let audio = window.rect_of("AudioLevels");
    window.drag_bottom_edge("AudioLevels", 40.0);
    assert!(
        (window.rect_of("Preview").height() - before).abs() <= 1.0
            && (window.rect_of("AudioLevels").height() - audio.height()).abs() <= 1.0,
        "Audio Levels {audio:?} -> {:?}, Preview {before} -> {:?}",
        window.rect_of("AudioLevels"),
        window.rect_of("Preview")
    );
    // A click in the Library's body.
    let library = window.rect_of("Library").center();
    window.click_at(library);
    window.quit();
    assert_eq!(venue.config("PreviewPanelHeight"), "");
    assert_eq!(venue.config("LibraryPanelHeight"), "");
}

/// Collapsing a panel lays out only its column again, as the C++ panel's
/// own setFixedHeight does: a side column widened in this session stays
/// that wide.
#[test]
fn collapsing_a_panel_keeps_the_column_widths_of_this_session() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let venue = Venue::new();
    let mut window = venue.open();
    let narrow = window.rect_of("Library").width();
    window.drag_right_edge("Library", 60.0);
    let wide = window.rect_of("Library").width();
    assert!(wide > narrow + 40.0, "Library {narrow} -> {wide}");
    let clock = window.rect_of("Clock").height();
    window.panel_menu("Clock", "Collapse");
    window.frames(6);
    assert!(window.rect_of("Clock").height() < clock - 20.0);
    assert!(
        (window.rect_of("Library").width() - wide).abs() <= 1.0,
        "Library {wide} -> {} after collapsing the Clock",
        window.rect_of("Library").width()
    );
    window.quit();
}

/// `LayoutPreset::serialise` of a four-column arrangement.
const FOUR_COLUMNS: &str = r#"{"LayoutColumnOrder":"panel1,panel2,mainwindow,panel3,panel4","LayoutPanel1":"AudioLevels,Preview","LayoutPanel2":"Library,StatusBar","LayoutPanel3":"Inspector","LayoutPanel4":"ServerStatus,Activity,Clock","PanelCollapsed_Clock":"true","PanelSizeMode_Preview":"resizable","PreviewPanelHeight":"320","ShowEmptyPanels":"false"}"#;

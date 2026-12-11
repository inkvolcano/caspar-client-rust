//! What the Library keeps across a refresh, against the original (work item
//! 427).
//!
//! `oracle/library_refresh/harness.cpp` runs the original `LibraryWidget`
//! through `oracle/library_refresh/script.txt` (operator moves, then the
//! `*Changed` events `LibraryManager` fires when a server's lists come back)
//! and writes `tests/golden/library_refresh.golden`. This test replays the
//! same script on the panel in a headless egui frame and writes the same
//! transcript. What the original does, and the panel must too:
//!
//! * a rebuilt list loses its selection and current row (`clear()`); a list
//!   whose event did not fire keeps both, and Tools is never rebuilt, so its
//!   collapsed categories stay;
//! * the scroll position stays where it was, by row: the same row index is
//!   first in view (so when rows are added above, the view shows one row
//!   earlier), clamped when the list got shorter;
//! * the search text, the open page and the keyboard focus stay;
//! * the very first frame after the event already shows the new rows at the
//!   kept position, with no frame in between (the original's
//!   `setUpdatesEnabled(false)` around the insert): no flicker.
//!
//! The harness drives Qt with calls, not real clicks, so where focus lands
//! after a page switch or a search is a harness artefact; focus is compared
//! after refresh steps only, as "a list" or "elsewhere".

use egui::{Pos2, Rect, Vec2};

use crate::events::LibraryEvent;
use crate::mock::MockViewModel;
use crate::panel::{LibraryPanel, Modifiers, ScrollHint};
use crate::rows::Page;
use crate::view::{row_height, tree_focus_id};
use crate::view_model::{DeviceModel, LibraryModel, PresetModel};

const SCRIPT: &str = include_str!("../../../oracle/library_refresh/script.txt");
const GOLDEN: &str = include_str!("../tests/golden/library_refresh.golden");

/// The harness's lists, in its order, with the original's widget names.
const LISTS: [(&str, Page, &str); 7] = [
    ("tools", Page::Tools, "treeWidgetTool"),
    ("audio", Page::Audio, "treeWidgetAudio"),
    ("images", Page::Still, "treeWidgetImage"),
    ("templates", Page::Template, "treeWidgetTemplate"),
    ("videos", Page::Movie, "treeWidgetVideo"),
    ("data", Page::Data, "treeWidgetData"),
    ("presets", Page::Preset, "treeWidgetPreset"),
];

/// Rows in view in the harness's 290x640 widget: its Videos list shows rows
/// 279-300 of 301 when scrolled to the end.
const ROWS_IN_VIEW: f32 = 22.0;

fn page_of(name: &str) -> Page {
    LISTS
        .iter()
        .find(|(n, _, _)| *n == name)
        .unwrap_or_else(|| panic!("no list {name}"))
        .1
}

fn type_name(id: &str) -> &'static str {
    match id {
        "1" => "AUDIO",
        "2" => "DATA",
        "3" => "MOVIE",
        "4" => "STILL",
        "5" => "TEMPLATE",
        other => panic!("type {other}"),
    }
}

struct Run {
    ctx: egui::Context,
    panel: LibraryPanel<MockViewModel>,
    height: f32,
    row_height: f32,
    next_id: i32,
}

impl Run {
    fn new() -> Run {
        let mut vm = MockViewModel::new();
        vm.devices = vec![DeviceModel {
            name: "Server".into(),
            address: "127.0.0.9".into(),
            shadow: "No".into(),
            ..DeviceModel::default()
        }];
        let mut run = Run {
            ctx: egui::Context::default(),
            panel: LibraryPanel::new(vm),
            height: 640.0,
            row_height: 0.0,
            next_id: 1,
        };
        for i in 0..300 {
            run.add(&format!("CLIP{i:03}"), "MOVIE");
        }
        for i in 0..60 {
            run.add(&format!("IMAGE{i:02}"), "STILL");
        }
        for i in 0..40 {
            run.add(&format!("TEMPLATE{i:02}"), "TEMPLATE");
        }
        for i in 0..12 {
            run.add(&format!("DATA{i:02}"), "DATA");
        }
        for i in 0..8 {
            let id = run.id();
            run.panel.view_model_mut().presets.push(PresetModel::new(
                id,
                format!("PRESET{i}"),
                "<items/>",
            ));
        }
        run.panel.load_library();
        MockViewModel::deliver(&mut run.panel);

        let mut rh = 0.0;
        let mut out = run.ctx.run_ui(egui::RawInput::default(), |ui| {
            rh = row_height(ui, Page::Movie);
        });
        out.textures_delta.clear();
        run.row_height = rh;

        // Size the window so a media list shows exactly as many rows as the
        // harness's: the scroll range then ends on the same row.
        run.panel.set_page(Page::Movie);
        run.frame();
        run.frame();
        let viewport = run.panel.tree_views[Page::Movie.index()].0;
        run.height += ROWS_IN_VIEW * rh - viewport;
        run.frame();
        let viewport = run.panel.tree_views[Page::Movie.index()].0;
        assert!(
            (viewport - ROWS_IN_VIEW * rh).abs() < 0.01,
            "{viewport} for {} rows of {rh}",
            ROWS_IN_VIEW
        );
        run.panel.set_page(Page::Tools);
        run.frame();
        run
    }

    fn id(&mut self) -> i32 {
        self.next_id += 1;
        self.next_id - 1
    }

    fn add(&mut self, name: &str, kind: &str) {
        let id = self.id();
        self.panel.view_model_mut().library.push(LibraryModel::new(
            id,
            name,
            name,
            "Server",
            kind,
            0,
            "00:00:10:00",
        ));
    }

    fn frame(&mut self) {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(
                Pos2::ZERO,
                Vec2::new(290.0, self.height),
            )),
            ..Default::default()
        };
        let panel = &mut self.panel;
        let mut out = self.ctx.run_ui(input, |ui| panel.ui(ui));
        out.textures_delta.clear();
    }

    /// One frame with pointer `events` at `time` seconds.
    fn frame_at(&mut self, events: Vec<egui::Event>, time: f64) {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(
                Pos2::ZERO,
                Vec2::new(290.0, self.height),
            )),
            events,
            time: Some(time),
            ..Default::default()
        };
        let panel = &mut self.panel;
        let mut out = self.ctx.run_ui(input, |ui| panel.ui(ui));
        out.textures_delta.clear();
    }

    /// Where visible row `at` of the open page is on screen.
    fn row_pos(&self, page: Page, at: usize) -> Pos2 {
        let offset = self.panel.tree_views[page.index()].1;
        let rect = self.panel.tree_rect;
        Pos2::new(
            rect.left() + 60.0,
            rect.top() + at as f32 * self.row_height - offset + self.row_height / 2.0,
        )
    }

    fn row(&self, page: Page, name: &str) -> usize {
        self.panel
            .tree(page)
            .rows
            .iter()
            .position(|r| r.cols[0] == name)
            .unwrap_or_else(|| panic!("no row {name} in {page:?}"))
    }

    /// The first visible row index in view, and its name.
    fn top(&self, page: Page) -> (usize, String) {
        let offset = self.panel.tree_views[page.index()].1;
        let at = (offset / self.row_height + 0.01).floor() as usize;
        let visible = self.panel.tree(page).visible();
        let name = visible
            .get(at)
            .map(|&r| self.panel.tree(page).rows[r].cols[0].clone())
            .unwrap_or_else(|| "-".into());
        (at, name)
    }

    fn dump(&self, label: &str, out: &mut String) {
        use std::fmt::Write as _;
        let open = self.panel.page();
        let name = LISTS.iter().find(|l| l.1 == open).unwrap().0;
        writeln!(out, "== {label}").unwrap();
        writeln!(out, "page|{name}").unwrap();
        writeln!(out, "filter|{}", self.panel.filter_text()).unwrap();
        let focused = self.ctx.memory(|m| m.focused());
        let focus = LISTS
            .iter()
            .find(|(_, p, _)| focused == Some(tree_focus_id(*p)))
            .map_or("elsewhere", |l| l.2);
        writeln!(out, "focus|{focus}").unwrap();
        for (name, page, _) in LISTS {
            let tree = self.panel.tree(page);
            let rows = (0..tree.rows.len())
                .filter(|&r| tree.is_top_level(r))
                .count();
            let current = tree
                .current()
                .map_or("-".to_string(), |c| tree.rows[c].cols[0].clone());
            let mut selected: Vec<_> = tree
                .selected_rows()
                .iter()
                .map(|r| r.cols[0].clone())
                .collect();
            selected.sort();
            let selected = if selected.is_empty() {
                "-".to_string()
            } else {
                selected.join(",")
            };
            let (at, top) = self.top(page);
            let top = if page == open {
                top
            } else {
                "hidden".to_string()
            };
            write!(
                out,
                "{name}|rows={rows}|current={current}|selected={selected}|top={top}|scroll={at}"
            )
            .unwrap();
            if page == Page::Tools {
                let collapsed: Vec<_> = (0..tree.rows.len())
                    .filter(|&r| tree.has_children(r) && !tree.is_expanded(r))
                    .map(|r| tree.rows[r].cols[0].clone())
                    .collect();
                let collapsed = if collapsed.is_empty() {
                    "-".to_string()
                } else {
                    collapsed.join(",")
                };
                write!(out, "|collapsed={collapsed}").unwrap();
            }
            writeln!(out).unwrap();
        }
    }

    fn step(&mut self, line: &str) {
        let f: Vec<&str> = line.split('|').collect();
        match f[0] {
            "page" => self.panel.set_page(page_of(f[1])),
            "click" | "ctrl-click" => {
                let page = page_of(f[1]);
                let row = self.row(page, f[2]);
                let command = f[0] == "ctrl-click";
                if page == Page::Tools && self.panel.tree(page).is_top_level(row) {
                    panic!("a click on a category toggles it");
                }
                self.panel.click(
                    page,
                    row,
                    Modifiers {
                        command,
                        shift: false,
                    },
                );
                // As the view does for a click on a row.
                self.ctx
                    .memory_mut(|m| m.request_focus(tree_focus_id(page)));
            }
            "top" => {
                let page = page_of(f[1]);
                let row = self.row(page, f[2]);
                self.panel.scroll_to(page, row, ScrollHint::PositionAtTop);
            }
            "bottom" => {
                let page = page_of(f[1]);
                let last = self.panel.tree(page).rows.len() - 1;
                self.panel.scroll_to(page, last, ScrollHint::EnsureVisible);
            }
            "collapse" => {
                let row = self.row(Page::Tools, f[1]);
                // A click on the category row (`toggleExpandItem`).
                self.panel.click(Page::Tools, row, Modifiers::default());
            }
            "filter" => {
                self.panel.set_filter_text(f[1]);
                self.panel.filter_library();
                MockViewModel::deliver(&mut self.panel);
            }
            "add" => self.add(f[1], type_name(f[2])),
            "remove" => self
                .panel
                .view_model_mut()
                .library
                .retain(|m| m.name != f[1]),
            "fire" => {
                for event in &f[1..] {
                    let event = match *event {
                        "media" => LibraryEvent::MediaChanged,
                        "template" => LibraryEvent::TemplateChanged,
                        "data" => LibraryEvent::DataChanged,
                        "preset" => LibraryEvent::PresetChanged,
                        other => panic!("event {other}"),
                    };
                    self.panel.handle(&event);
                }
                MockViewModel::deliver(&mut self.panel);
            }
            other => panic!("unknown step {other}"),
        }
    }
}

/// The C++ transcript with focus kept only where the test compares it.
fn comparable(transcript: &str) -> String {
    let mut out = String::new();
    let mut compare_focus = false;
    for line in transcript.lines() {
        if let Some(label) = line.strip_prefix("== ") {
            compare_focus = label.starts_with("fire|");
        }
        if let Some(focus) = line.strip_prefix("focus|") {
            let focus = if !compare_focus {
                "(not compared)"
            } else if focus.starts_with("treeWidget") {
                focus
            } else {
                "elsewhere"
            };
            out.push_str("focus|");
            out.push_str(focus);
            out.push('\n');
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

#[test]
fn refresh_keeps_what_the_original_keeps() {
    let mut run = Run::new();
    let mut out = String::new();
    run.dump("loaded", &mut out);
    for line in SCRIPT.lines() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let before = run.panel.page();
        let before_top = run.top(before);
        run.step(line);
        if line.starts_with("add|") || line.starts_with("remove|") {
            continue;
        }
        run.frame();
        if line.starts_with("fire|") {
            // No flicker: the first frame after the refresh already shows the
            // kept position (or the clamped end), never the top or a blank list.
            let (at, _) = run.top(before);
            let visible = run.panel.tree(before).visible().len();
            let viewport_rows = ROWS_IN_VIEW as usize;
            let expected = before_top.0.min(visible.saturating_sub(viewport_rows));
            assert_eq!(at, expected, "first frame after {line}");
            // And its rows were drawn from there (egui's range may start a
            // row early, for a row cut by the edge): no blank rows under the
            // last one when the list got shorter.
            let drawn = run.panel.drawn_rows[before.index()].clone();
            assert!(
                drawn.start <= expected && drawn.start + 1 >= expected,
                "rows {drawn:?} drawn in the first frame after {line}, kept row {expected}"
            );
            assert!(
                drawn.end >= (expected + viewport_rows).min(visible),
                "rows {drawn:?} drawn in the first frame after {line}: blank rows"
            );
        }
        run.frame();
        run.dump(line, &mut out);
    }

    let expected = comparable(GOLDEN);
    let actual = comparable(&out);
    if expected != actual {
        let first = expected
            .lines()
            .zip(actual.lines())
            .enumerate()
            .find(|(_, (e, a))| e != a);
        let dir = std::env::temp_dir();
        let _ = std::fs::write(dir.join("library_refresh.rust"), &out);
        panic!(
            "differs from the original (Rust transcript in {}): {first:?}",
            dir.join("library_refresh.rust").display()
        );
    }
}

/// A refresh in the middle of a drag: the payload is the rows' text taken at
/// drag start (as `QDrag` holds its own `QMimeData`), so a `*Changed` event
/// that rebuilds the list before the drop changes nothing about what lands.
#[test]
fn a_refresh_during_a_drag_keeps_the_dragged_clip() {
    let mut run = Run::new();
    let row = run.row(Page::Movie, "CLIP105");
    let payload = run.panel.start_drag(Page::Movie, row).expect("a drag");
    assert!(payload.data.contains("CLIP105"), "{}", payload.data);
    // As the view does when the drag starts.
    egui::DragAndDrop::set_payload(&run.ctx, payload.clone());

    run.add("AAA_NEW", "MOVIE");
    run.panel
        .view_model_mut()
        .library
        .retain(|m| m.name != "CLIP105");
    run.panel.handle(&LibraryEvent::MediaChanged);
    MockViewModel::deliver(&mut run.panel);
    run.frame();

    // The list moved under the drag (a row above, the dragged one gone).
    assert_eq!(run.panel.tree(Page::Movie).rows[row].cols[0], "CLIP104");
    // What the drop reads is still the clip that was picked up.
    let held =
        egui::DragAndDrop::payload::<crate::drag::LibraryDrag>(&run.ctx).expect("still dragging");
    assert_eq!(*held, payload);
}

fn button(pos: Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    }
}

/// The Videos list with CLIP100 first in view, and where CLIP105 is.
fn on_videos() -> (Run, Pos2) {
    let mut run = Run::new();
    run.panel.set_page(Page::Movie);
    let top = run.row(Page::Movie, "CLIP100");
    run.panel
        .scroll_to(Page::Movie, top, ScrollHint::PositionAtTop);
    run.frame_at(Vec::new(), 1.0);
    run.frame_at(Vec::new(), 1.05);
    let pos = run.row_pos(Page::Movie, run.row(Page::Movie, "CLIP105"));
    run.frame_at(vec![egui::Event::PointerMoved(pos)], 1.1);
    run.panel.view_model_mut().fired.clear();
    (run, pos)
}

/// A server list changed: a clip above the view, so every row moves one
/// down and CLIP104 is now under the pointer.
fn refresh(run: &mut Run) {
    run.add("AAA_NEW", "MOVIE");
    run.panel.handle(&LibraryEvent::MediaChanged);
}

fn added(run: &Run) -> Vec<String> {
    run.panel
        .view_model()
        .fired
        .iter()
        .filter_map(|e| match e {
            LibraryEvent::AddRundownItem(model) => Some(model.name.clone()),
            _ => None,
        })
        .collect()
}

/// A double click adds the clip under the pointer; when a refresh lands
/// between its two clicks the second is only a click on whatever row is
/// there now, as in Qt (`mouseDoubleClickEvent` compares the invalidated
/// `pressedIndex`): no clip is added, and certainly not the neighbour
/// (deep review of PR #402).
#[test]
fn a_double_click_across_a_refresh_adds_nothing() {
    let (mut run, pos) = on_videos();
    run.frame_at(vec![button(pos, true)], 1.2);
    run.frame_at(vec![button(pos, false)], 1.25);
    run.frame_at(vec![button(pos, true)], 1.3);
    run.frame_at(vec![button(pos, false)], 1.35);
    assert_eq!(added(&run), ["CLIP105"], "without a refresh");

    let (mut run, pos) = on_videos();
    run.frame_at(vec![button(pos, true)], 1.2);
    run.frame_at(vec![button(pos, false)], 1.25);
    refresh(&mut run);
    run.frame_at(vec![button(pos, true)], 1.3);
    run.frame_at(vec![button(pos, false)], 1.35);
    assert_eq!(added(&run), Vec::<String>::new());
    // The second press was a plain click on the row now under the pointer.
    let tree = run.panel.tree(Page::Movie);
    let current = tree.current().map(|c| tree.rows[c].cols[0].clone());
    assert_eq!(current.as_deref(), Some("CLIP104"));
}

/// A click whose press came before a refresh selects nothing: the press
/// selected the old row in Qt, `clear()` dropped it, and the release clicks
/// nothing because `pressedIndex` is gone.
#[test]
fn a_click_across_a_refresh_selects_nothing() {
    let (mut run, pos) = on_videos();
    run.frame_at(vec![button(pos, true)], 1.2);
    refresh(&mut run);
    run.frame_at(vec![button(pos, false)], 1.25);
    let tree = run.panel.tree(Page::Movie);
    assert_eq!(tree.current(), None);
    assert!(tree.selected_rows().is_empty());
    // Qt's press made the pressed clip current before the refresh, which
    // announced it to the Inspector; nothing for the clip now there.
    assert_eq!(selected_events(&run), ["CLIP105"]);
}

fn selected_events(run: &Run) -> Vec<String> {
    run.panel
        .view_model()
        .fired
        .iter()
        .filter_map(|e| match e {
            LibraryEvent::LibraryItemSelected(model) => Some(model.name.clone()),
            _ => None,
        })
        .collect()
}

/// Qt runs a double click at its second press: a refresh while the button
/// is down on the second click comes after it, so the clip pressed is added
/// (not the one that moved under the pointer, and not nothing).
#[test]
fn a_refresh_during_the_second_click_still_adds_the_pressed_clip() {
    let (mut run, pos) = on_videos();
    run.frame_at(vec![button(pos, true)], 1.2);
    run.frame_at(vec![button(pos, false)], 1.25);
    run.frame_at(vec![button(pos, true)], 1.3);
    refresh(&mut run);
    run.frame_at(vec![button(pos, false)], 1.35);
    assert_eq!(added(&run), ["CLIP105"]);
}

/// A right click whose press came before a refresh leaves nothing selected
/// and opens no menu (`customContextMenuRequested` finds no selection);
/// the row now under the pointer is not touched.
#[test]
fn a_right_click_across_a_refresh_selects_nothing() {
    let (mut run, pos) = on_videos();
    let secondary = |pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Secondary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    run.frame_at(vec![secondary(true)], 1.2);
    refresh(&mut run);
    run.frame_at(vec![secondary(false)], 1.25);
    let tree = run.panel.tree(Page::Movie);
    assert_eq!(tree.current(), None);
    assert!(tree.selected_rows().is_empty());
    assert!(run.panel.context_menu(Page::Movie).is_none());
    assert_eq!(selected_events(&run), ["CLIP105"]);
}

/// `scrollTo` clamps like QAbstractSlider: PositionAtTop in the last
/// screenful lands at the end in the same frame, and EnsureVisible on a
/// page never drawn uses the frame's own height (the row ends up at the
/// bottom, not one past it).
#[test]
fn scroll_to_is_clamped_and_works_on_a_page_never_drawn() {
    let mut run = Run::new();
    // Images (60 rows) has never been drawn.
    run.panel.set_page(Page::Still);
    let row = run.row(Page::Still, "IMAGE40");
    run.panel
        .scroll_to(Page::Still, row, ScrollHint::EnsureVisible);
    run.frame();
    assert_eq!(run.top(Page::Still).1, "IMAGE19");

    let row = run.row(Page::Still, "IMAGE55");
    run.panel
        .scroll_to(Page::Still, row, ScrollHint::PositionAtTop);
    run.frame();
    assert_eq!(run.top(Page::Still).1, "IMAGE38");
    let drawn = run.panel.drawn_rows[Page::Still.index()].clone();
    assert!(drawn.start >= 37 && drawn.end == 60, "{drawn:?}");
}

/// A drag whose press came before a refresh carries nothing: in Qt the
/// drag is built from the selection, which the refresh cleared. Never the
/// clip that moved under the pointer.
#[test]
fn a_drag_across_a_refresh_carries_nothing() {
    let drag = |refreshed: bool| {
        let (mut run, pos) = on_videos();
        run.frame_at(vec![button(pos, true)], 1.2);
        if refreshed {
            refresh(&mut run);
        }
        let mut t = 1.25;
        for dx in [4.0, 8.0, 16.0, 24.0] {
            run.frame_at(vec![egui::Event::PointerMoved(pos + Vec2::new(dx, 0.0))], t);
            t += 0.05;
        }
        let payload = egui::DragAndDrop::payload::<crate::drag::LibraryDrag>(&run.ctx)
            .map(|p| p.data.clone());
        (payload, selected_events(&run))
    };
    let (plain, _) = drag(false);
    let plain = plain.expect("a drag without a refresh");
    assert!(plain.contains("CLIP105"), "{plain}");
    let (payload, selected) = drag(true);
    assert_eq!(payload, None);
    // Qt's press made CLIP105 current before the refresh, whatever followed.
    assert_eq!(selected, ["CLIP105"]);
}

/// Both presses of a double click handled in one frame (the window was
/// busy): both are noted with this frame's rows, so the clip is added even
/// when an older press came before a refresh.
#[test]
fn a_double_click_in_one_frame_adds_the_clip() {
    let (mut run, pos) = on_videos();
    // An old press, then a refresh: that press no longer points at a row.
    run.frame_at(vec![button(pos, true)], 1.2);
    run.frame_at(vec![button(pos, false)], 1.25);
    refresh(&mut run);
    run.frame_at(Vec::new(), 5.0);
    run.panel.view_model_mut().fired.clear();
    run.frame_at(
        vec![
            button(pos, true),
            button(pos, false),
            button(pos, true),
            button(pos, false),
        ],
        6.0,
    );
    // CLIP104 moved under the pointer with the refresh, before both presses.
    assert_eq!(added(&run), ["CLIP104"]);
}

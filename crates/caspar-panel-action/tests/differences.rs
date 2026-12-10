//! Tests for the entries of this crate's DIFFERENCES.md that the golden
//! tests do not already cover (item 219).

use caspar_panel_action::layout::{layout, move_cursor, Move, Size};
use caspar_panel_action::{panel, ActionList, AddActionItemEvent, Theme};

// difference: panel-action/actionlist-handle-addactionitemevent-adds-tile-original
#[test]
fn add_action_item_event_adds_a_tile_at_the_end() {
    let mut list = ActionList::new(Theme::Flat);
    list.handle(&AddActionItemEvent::new("First"));
    list.handle(&AddActionItemEvent::new("Second"));
    assert_eq!(list.labels, vec!["First".to_string(), "Second".to_string()]);
    assert_eq!(list.theme, Theme::Flat);
}

// difference: panel-action/labels-measured-egui-s-fonts-layout
#[test]
fn labels_are_measured_with_egui_fonts() {
    // Qt's text sizes for the oracle's labels (Open Sans 8 pt under Qt).
    let mut qt: Vec<(String, Size)> = Vec::new();
    for theme in Theme::ALL {
        let path = format!(
            "{}/tests/golden/{}.golden",
            env!("CARGO_MANIFEST_DIR"),
            theme.name()
        );
        for line in std::fs::read_to_string(path).unwrap().lines() {
            if !line.starts_with("item ") {
                continue;
            }
            let text = line
                .split(" text=")
                .nth(1)
                .unwrap()
                .split(" text_size=")
                .next()
                .unwrap();
            let size = line
                .split("text_size=")
                .nth(1)
                .unwrap()
                .split(' ')
                .next()
                .unwrap();
            let (w, h) = size.split_once(',').unwrap();
            qt.push((
                text.replace("\\n", "\n"),
                Size::new(w.parse().unwrap(), h.parse().unwrap()),
            ));
        }
    }
    assert!(!qt.is_empty());
    let ctx = egui::Context::default();
    let mut differ = false;
    let mut output = ctx.run_ui(Default::default(), |ui| {
        for (text, want) in &qt {
            // The widest line, as with Qt: line breaks do not add width.
            let got = panel::text_size(ui, text);
            let slack = 2 + want.w * 4 / 100;
            assert!(
                (got.w - want.w).abs() <= slack,
                "{text:?}: egui {} px, Qt {} px",
                got.w,
                want.w
            );
            differ |= got.w != want.w;
        }
    });
    output.textures_delta.clear();
    // Close, not equal: the egui measure is the one the layout uses.
    assert!(differ);
}

// difference: panel-action/up-down-move-tile-row-above
#[test]
fn up_down_pick_the_nearest_centre_for_uneven_tiles() {
    let sizes = [
        Size::new(200, 66),
        Size::new(66, 66),
        Size::new(66, 66),
        Size::new(66, 66),
        Size::new(66, 66),
    ];
    let l = layout(&sizes, 300 + 17 + 1, 17);
    assert_eq!(l.rects[1].y, l.rects[0].y);
    assert!(l.rects[2].y > l.rects[0].y);
    // Centres: row 0 at 108 and 249, row 1 at 41, 115, 189.
    assert_eq!(move_cursor(&l.rects, Some(0), Move::Down), Some(3));
    assert_eq!(move_cursor(&l.rects, Some(1), Move::Down), Some(4));
    assert_eq!(move_cursor(&l.rects, Some(4), Move::Up), Some(1));
    assert_eq!(move_cursor(&l.rects, Some(2), Move::Up), Some(0));
}

// difference: panel-action/vertical-scroll-bar-egui-s-wrap
#[test]
fn wrap_points_keep_the_qt_scroll_bar_width_free() {
    assert_eq!(Theme::Flat.style().scrollbar_extent, 17);
    assert_eq!(Theme::Curve.style().scrollbar_extent, 12);
    assert_eq!(Theme::Light.style().scrollbar_extent, 12);
    let tiles = vec![Size::new(66, 66); 3];
    // Three tiles need 8 + 3 * 74 = 230 px plus the last column, plus the
    // scroll bar's room, even though no scroll bar shows for one row.
    for theme in Theme::ALL {
        let extent = theme.style().scrollbar_extent;
        let fits = layout(&tiles, 230 + extent + 1, extent);
        assert_eq!(fits.rects[2].y, fits.rects[0].y, "{}", theme.name());
        let wraps = layout(&tiles, 230 + extent, extent);
        assert!(wraps.rects[2].y > wraps.rects[0].y, "{}", theme.name());
    }
}

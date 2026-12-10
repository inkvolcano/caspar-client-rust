//! The tile layout against the original, from `oracle/panel_action`: Qt's
//! own `visualItemRect`s for the real ActionWidget.ui under each theme.

use caspar_panel_action::layout::{item_size, layout, move_cursor, Move, Size};
use caspar_panel_action::Theme;

fn golden(theme: Theme) -> String {
    let path = format!(
        "{}/tests/golden/{}.golden",
        env!("CARGO_MANIFEST_DIR"),
        theme.name()
    );
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

fn pair(s: &str) -> (i32, i32) {
    let (a, b) = s.split_once(',').unwrap();
    (a.parse().unwrap(), b.parse().unwrap())
}

fn field<'a>(line: &'a str, name: &str) -> &'a str {
    let key = format!("{name}=");
    let start = line.find(&key).unwrap() + key.len();
    line[start..].split(' ').next().unwrap()
}

struct Item {
    text: Size,
    hint: Size,
    rect: [i32; 4],
}

struct Scenario {
    name: String,
    max_viewport: i32,
    scroll: (i32, i32),
    extent: i32,
    items: Vec<Item>,
    /// Where Qt's Up and Down went from each tile.
    up: Vec<usize>,
    down: Vec<usize>,
}

fn scenarios(text: &str) -> Vec<Scenario> {
    let mut out: Vec<Scenario> = Vec::new();
    for line in text.lines() {
        let words: Vec<&str> = line.split(' ').collect();
        match words[0] {
            "scenario" => out.push(Scenario {
                name: words[1].to_string(),
                max_viewport: 0,
                scroll: (0, 0),
                extent: 0,
                items: Vec::new(),
                up: Vec::new(),
                down: Vec::new(),
            }),
            "scenario_cursor" => {
                let s = out.last_mut().unwrap();
                let to: Vec<usize> = words[2..].iter().map(|w| w.parse().unwrap()).collect();
                if words[1] == "up" {
                    s.up = to;
                } else {
                    s.down = to;
                }
            }
            "max_viewport" => out.last_mut().unwrap().max_viewport = words[1].parse().unwrap(),
            "scrollbar_extent" => out.last_mut().unwrap().extent = words[1].parse().unwrap(),
            "scroll" => {
                let s = out.last_mut().unwrap();
                s.scroll = (words[1].parse().unwrap(), words[2].parse().unwrap());
            }
            "item" => {
                let (tw, th) = pair(field(line, "text_size"));
                let (hw, hh) = pair(field(line, "hint"));
                let r: Vec<i32> = field(line, "rect")
                    .split(',')
                    .map(|v| v.parse().unwrap())
                    .collect();
                out.last_mut().unwrap().items.push(Item {
                    text: Size::new(tw, th),
                    hint: Size::new(hw, hh),
                    rect: [r[0], r[1], r[2], r[3]],
                });
            }
            _ => {}
        }
    }
    out
}

#[test]
fn tile_sizes_match_qt() {
    let mut checked = 0;
    for theme in Theme::ALL {
        for sc in scenarios(&golden(theme)) {
            for (i, item) in sc.items.iter().enumerate() {
                assert_eq!(
                    item_size(item.text),
                    item.hint,
                    "{} {} item {i}",
                    theme.name(),
                    sc.name
                );
                checked += 1;
            }
        }
    }
    assert!(checked > 100);
}

#[test]
fn scenario_rects_match_qt() {
    for theme in Theme::ALL {
        let style = theme.style();
        for sc in scenarios(&golden(theme)) {
            assert_eq!(
                sc.extent,
                style.scrollbar_extent,
                "{} {}",
                theme.name(),
                sc.name
            );
            let sizes: Vec<Size> = sc.items.iter().map(|i| i.hint).collect();
            let laid = layout(&sizes, sc.max_viewport, style.scrollbar_extent);
            for (i, (item, rect)) in sc.items.iter().zip(&laid.rects).enumerate() {
                let got = [rect.x - sc.scroll.0, rect.y - sc.scroll.1, rect.w, rect.h];
                assert_eq!(got, item.rect, "{} {} item {i}", theme.name(), sc.name);
            }
        }
    }
}

#[test]
fn every_wrap_point_matches_qt() {
    let mut lines = 0;
    for theme in Theme::ALL {
        let text = golden(theme);
        let mut hints = None;
        for line in text.lines().filter(|l| l.starts_with("sweep ")) {
            let words: Vec<&str> = line.split(' ').collect();
            let max_vp: i32 = field(line, "maxvp").parse().unwrap();
            let want: Vec<(i32, i32)> = words[4..].iter().map(|w| pair(w)).collect();
            let hints: &Vec<Size> = hints.get_or_insert_with(|| sweep_hints(&text));
            let laid = layout(hints, max_vp, theme.style().scrollbar_extent);
            let got: Vec<(i32, i32)> = laid.rects.iter().map(|r| (r.x, r.y)).collect();
            assert_eq!(got, want, "{} {}", theme.name(), words[1]);
            lines += 1;
        }
    }
    assert_eq!(lines, 3 * 371);
}

/// The sweep's labels' tile sizes, as Qt gave them.
fn sweep_hints(text: &str) -> Vec<Size> {
    text.lines()
        .filter(|l| l.starts_with("sweep_item "))
        .map(|l| {
            let (w, h) = pair(field(l, "hint"));
            Size::new(w, h)
        })
        .collect()
}

/// The colours Qt painted, against the style the panel paints with.
#[test]
fn colours_match_qt() {
    use caspar_panel_action::style::Fill;
    use egui::Color32;

    fn rgb(line: &str) -> Color32 {
        let v: Vec<u8> = line
            .split(' ')
            .skip(1)
            .take(3)
            .map(|w| w.parse().unwrap())
            .collect();
        Color32::from_rgb(v[0], v[1], v[2])
    }
    fn near(a: Color32, b: Color32) -> bool {
        // Gradients are sampled 2 px in from the edge.
        [(a.r(), b.r()), (a.g(), b.g()), (a.b(), b.b())]
            .iter()
            .all(|(x, y)| x.abs_diff(*y) <= 2)
    }
    for theme in Theme::ALL {
        let style = theme.style();
        let text = golden(theme);
        let first = |key: &str| {
            text.lines()
                .find(|l| l.starts_with(&format!("{key} ")))
                .map(rgb)
                .unwrap_or_else(|| panic!("{key}"))
        };
        let (top, bottom) = match style.item_fill {
            Fill::Solid(c) => (c, c),
            Fill::Vertical { top, bottom } => (top, bottom),
        };
        let name = theme.name();
        assert_eq!(first("list_background"), style.list_background, "{name}");
        assert_eq!(first("item_border"), style.item_border, "{name}");
        assert_eq!(first("selected_border"), style.item_border, "{name}");
        assert!(near(first("item_fill_top"), top), "{name}");
        assert!(near(first("item_fill_bottom"), bottom), "{name}");
        assert_eq!(first("text_color"), style.text, "{name}");
        assert_eq!(
            first("highlighted_text_color"),
            style.selected_text,
            "{name}"
        );
        // A selected tile keeps the plain tile fill.
        let mid = first("selected_fill");
        assert!(near(mid, top.lerp_to_gamma(bottom, 0.5)), "{name}");
        let tab = text.lines().find(|l| l.starts_with("tab ")).unwrap();
        let w: Vec<&str> = tab.split(' ').collect();
        assert_eq!(w[1], caspar_panel_action::TAB_TITLE);
        assert_eq!(
            (w[4].parse().unwrap(), w[5].parse().unwrap()),
            style.tab_size,
            "{name}"
        );
    }
}

/// The keys a vertical move answers to and Qt's answers, per tile.
fn check_cursor(
    rects: &[caspar_panel_action::layout::Rect],
    up: &[usize],
    down: &[usize],
    what: &str,
) {
    assert_eq!(up.len(), rects.len(), "{what}");
    assert_eq!(down.len(), rects.len(), "{what}");
    for i in 0..rects.len() {
        assert_eq!(
            move_cursor(rects, Some(i), Move::Up),
            Some(up[i]),
            "{what} Up from {i}"
        );
        assert_eq!(
            move_cursor(rects, Some(i), Move::Down),
            Some(down[i]),
            "{what} Down from {i}"
        );
    }
}

/// Up and Down from every tile against `QListView::moveCursor`, through
/// the real key handling, in the scenarios (uneven widths and heights) and
/// at every width of the sweep.
#[test]
fn up_and_down_match_qt_move_cursor() {
    let mut checked = 0;
    for theme in Theme::ALL {
        let style = theme.style();
        let text = golden(theme);
        for sc in scenarios(&text) {
            let sizes: Vec<Size> = sc.items.iter().map(|i| i.hint).collect();
            let laid = layout(&sizes, sc.max_viewport, style.scrollbar_extent);
            check_cursor(
                &laid.rects,
                &sc.up,
                &sc.down,
                &format!("{} {}", theme.name(), sc.name),
            );
            checked += sizes.len();
        }
        let hints = sweep_hints(&text);
        let mut max_vp = 0;
        let mut up = Vec::new();
        for line in text.lines() {
            let words: Vec<&str> = line.split(' ').collect();
            match words[0] {
                "sweep" => max_vp = field(line, "maxvp").parse().unwrap(),
                "cursor" => {
                    let to: Vec<usize> = words[3..].iter().map(|w| w.parse().unwrap()).collect();
                    if words[2] == "up" {
                        up = to;
                    } else {
                        let laid = layout(&hints, max_vp, style.scrollbar_extent);
                        let what = format!("{} sweep {}", theme.name(), words[1]);
                        check_cursor(&laid.rects, &up, &to, &what);
                        checked += hints.len();
                    }
                }
                _ => {}
            }
        }
    }
    assert!(checked > 3 * 371 * 9, "{checked}");
}

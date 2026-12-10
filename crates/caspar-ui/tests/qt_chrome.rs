//! `caspar_common::qt_chrome` against what Qt 6.4 draws for the client's
//! sheets (`oracle/qt_chrome`, goldens in `tests/golden/qt_chrome`): scroll
//! bar geometry, pixels and clicks, tooltip metrics and colours, item-view
//! row colours and the focus facts. Linux sheets, as the oracle loads them.

use caspar_common::qt_chrome::scroll::{BarGeometry, Orientation, Part};
use caspar_common::qt_chrome::{Chrome, TipLook};
use caspar_ui::theme::{chrome, Theme};
use eframe::egui::{self, pos2, vec2, Color32, Rect};

struct Golden {
    lines: Vec<String>,
}

impl Golden {
    fn load(theme: &str) -> Golden {
        let path = format!(
            "{}/tests/golden/qt_chrome/{theme}.golden",
            env!("CARGO_MANIFEST_DIR")
        );
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
        Golden {
            lines: text.lines().map(str::to_owned).collect(),
        }
    }

    /// The words after `key` on its first line.
    fn get(&self, key: &str) -> Vec<String> {
        let line = self
            .lines
            .iter()
            .find(|l| l.split_whitespace().next() == Some(key))
            .unwrap_or_else(|| panic!("no {key}"));
        line.split_whitespace().skip(1).map(str::to_owned).collect()
    }

    fn int(&self, key: &str) -> i32 {
        self.get(key)[0].parse().unwrap()
    }

    fn rgb(&self, key: &str) -> [u8; 3] {
        let v = self.get(key);
        [
            v[0].parse().unwrap(),
            v[1].parse().unwrap(),
            v[2].parse().unwrap(),
        ]
    }

    fn pixels(&self, key: &str) -> Vec<[u8; 3]> {
        self.get(key)
            .iter()
            .map(|p| {
                let c: Vec<u8> = p.split(',').map(|x| x.parse().unwrap()).collect();
                [c[0], c[1], c[2]]
            })
            .collect()
    }
}

fn chrome_of(theme: Theme) -> Chrome {
    let sheet = theme.stylesheet_for("Linux");
    chrome::chrome_from(theme, &sheet, &theme.palette(), 12.0)
}

const THEMES: [(Theme, &str); 3] = [
    (Theme::Curve, "Curve"),
    (Theme::Flat, "Flat"),
    (Theme::Light, "Light"),
];

fn rgb(c: Color32) -> [u8; 3] {
    [c.r(), c.g(), c.b()]
}

#[test]
fn scroll_bars_are_as_thick_as_qt_draws_them() {
    for (theme, name) in THEMES {
        let g = Golden::load(name);
        let c = chrome_of(theme);
        assert_eq!(c.scroll_v.extent as i32, g.int("scroll.v.extent"), "{name}");
        assert_eq!(c.scroll_h.extent as i32, g.int("scroll.h.extent"), "{name}");
    }
}

/// Every case: the handle where Qt puts it, the hidden arrows as long.
#[test]
fn scroll_handles_sit_where_qt_puts_them() {
    for (theme, name) in THEMES {
        let g = Golden::load(name);
        let c = chrome_of(theme);
        for (o, od, look) in [
            (Orientation::Vertical, "v", &c.scroll_v),
            (Orientation::Horizontal, "h", &c.scroll_h),
        ] {
            let key = format!("scroll.{od}.case");
            let mut i = 0;
            while i < g.lines.len() {
                let words: Vec<&str> = g.lines[i].split_whitespace().collect();
                if words.first() != Some(&key.as_str()) {
                    i += 1;
                    continue;
                }
                let n: Vec<i32> = words[1..5].iter().map(|w| w.parse().unwrap()).collect();
                let rect = |l: &str| -> Vec<i32> {
                    l.split_whitespace()
                        .skip(1)
                        .map(|w| w.parse().unwrap())
                        .collect()
                };
                let handle = rect(&g.lines[i + 2]);
                let sub_line = rect(&g.lines[i + 3]);
                let geo = look.geometry(o, n[0], n[1], n[2], n[3]);
                let (pos, len, arrow) = match o {
                    // Qt's rect is in the bar's coordinates; ours from inside its border.
                    Orientation::Vertical => (handle[1], handle[3], sub_line[3]),
                    Orientation::Horizontal => (handle[0], handle[2], sub_line[2]),
                };
                assert_eq!(
                    (geo.handle_pos, geo.handle_len, geo.groove_start),
                    (pos, len, arrow),
                    "{name} {od} case {n:?}"
                );
                i += 5;
            }
        }
    }
}

/// Pixels across the handle, across a page and along the bar: the same as
/// Qt's but for the antialiased rounded ends (none of these lines crosses one).
// difference: common/qt-chrome-handle-end-antialiasing
#[test]
fn scroll_bars_paint_qts_pixels() {
    for (theme, name) in THEMES {
        let g = Golden::load(name);
        let c = chrome_of(theme);
        for (o, od, look) in [
            (Orientation::Vertical, "v", &c.scroll_v),
            (Orientation::Horizontal, "h", &c.scroll_h),
        ] {
            let e = look.extent;
            let (w, h) = match o {
                Orientation::Vertical => (e, 200.0),
                Orientation::Horizontal => (200.0, e),
            };
            let geo = look.geometry(o, 200, 400, 200, 100);
            let (pw, _, img) = look.rasterize(o, w, h, 1.0, &geo);
            let px = |along: usize, across: usize| -> [u8; 3] {
                let (x, y) = match o {
                    Orientation::Vertical => (across, along),
                    Orientation::Horizontal => (along, across),
                };
                let p = img[y * pw + x];
                [p[0], p[1], p[2]]
            };
            let handle_mid = 100 * 200 / 600 + (200 * 200 / 600) / 2;
            for (key, along) in [("across_handle", handle_mid), ("across_page", 10)] {
                let want = g.pixels(&format!("scroll.{od}.{key}"));
                let got: Vec<[u8; 3]> = (0..want.len()).map(|a| px(along, a)).collect();
                for (i, (a, b)) in want.iter().zip(&got).enumerate() {
                    let d = (0..3).map(|k| a[k].abs_diff(b[k])).max().unwrap();
                    assert!(d <= 1, "{name} {od} {key} pixel {i}: qt {a:?} rust {b:?}");
                }
            }
            let want = g.pixels(&format!("scroll.{od}.along_middle"));
            let mid = (e / 2.0) as usize;
            let mut off = 0;
            for (i, a) in want.iter().enumerate() {
                let b = px(i, mid);
                if (0..3).map(|k| a[k].abs_diff(b[k])).max().unwrap() > 1 {
                    off += 1;
                }
            }
            // only the handle's antialiased ends may differ
            assert!(off <= 6, "{name} {od} along the bar: {off} pixels differ");
        }
    }
}

/// Clicks: a page steps a page, the hidden arrows a line (20), a middle
/// click centres the handle through the groove's mapping.
#[test]
fn scroll_bar_clicks_do_what_qts_do() {
    for (theme, name) in THEMES {
        let g = Golden::load(name);
        let c = chrome_of(theme);
        let look = &c.scroll_v;
        let geo: BarGeometry = look.geometry(Orientation::Vertical, 200, 400, 200, 100);
        let line = |at: i32, button: &str| -> i32 {
            let l = g
                .lines
                .iter()
                .find(|l| l.starts_with(&format!("scroll.v.click {button} at {at}:")))
                .unwrap();
            l.rsplit(' ').next().unwrap().parse().unwrap()
        };
        let border = look.bar.border[0] as i32;
        let hit = |at: i32| geo.hit(at - border, 200);
        assert_eq!(hit(150), Part::AddPage, "{name}");
        assert_eq!(100 + 200, line(150, "left"), "{name} page step");
        assert_eq!(
            line(150, "shift_left"),
            line(150, "left"),
            "{name} shift does nothing"
        );
        assert_eq!(hit(195), Part::AddLine, "{name}");
        assert_eq!(100 + 20, line(195, "left"), "{name} hidden arrow");
        let centred = look.value_at(&geo, 400, 150 - border - geo.handle_len / 2);
        assert_eq!(centred, line(150, "middle"), "{name} middle click");
        let hold = g.get("scroll.v.hold_page");
        assert_eq!(hold[1], "200", "{name}");
    }
}

#[test]
fn tooltips_use_qts_font_size_frame_and_colours() {
    for (theme, name) in THEMES {
        let g = Golden::load(name);
        let tip: TipLook = chrome_of(theme).tip;
        let t0 = g.get("tooltip.0");
        let font_at = t0.iter().position(|w| w == "font_px").unwrap();
        assert_eq!(
            tip.font_px as i32,
            t0[font_at + 1].parse::<i32>().unwrap(),
            "{name}"
        );
        let m = g.get("tooltip.0").join(" ");
        assert!(
            g.lines
                .iter()
                .any(|l| l.starts_with("tooltip.0 margin 3 indent 1")),
            "{name}: {m}"
        );
        assert_eq!((tip.margin, tip.indent), (3.0, 1.0));
        // Fusion's palette on Linux; the frame in the text colour.
        assert_eq!(rgb(tip.fill), g.rgb("tooltip.palette_base"), "{name}");
        assert_eq!(rgb(tip.text), g.rgb("tooltip.palette_text"), "{name}");
        assert_eq!(
            g.int("hint.tooltip_wake_up_ms") as f32,
            caspar_common::qt_chrome::tip::WAKE_UP_MS
        );
        assert_eq!(
            g.int("hint.tooltip_fall_asleep_ms") as f32,
            caspar_common::qt_chrome::tip::FALL_ASLEEP_MS
        );
    }
}

/// Size and placement against Qt's, with Qt's 16 px offscreen cursor.
// difference: common/qt-chrome-tooltip-glyph-width
#[test]
fn tooltips_are_qts_size_and_open_where_qt_puts_them() {
    let ctx = egui::Context::default();
    ctx.set_fonts(caspar_ui::theme::fonts());
    ctx.run_ui(Default::default(), |_| {})
        .textures_delta
        .clear();
    for (theme, name) in THEMES {
        let g = Golden::load(name);
        let mut tip: TipLook = chrome_of(theme).tip;
        tip.offset = vec2(2.0, 16.0);
        for (n, text) in [
            (0, "Play"),
            (1, "Restart the selected item"),
            (2, "Line one\nLine two is longer"),
            (3, "A very long plain tooltip that goes on and on, describing more than any operator wants to read in a tooltip, past eighty characters"),
        ] {
            let words = g.get(&format!("tooltip.{n}"));
            let at = |k: &str| words.iter().position(|w| w == k).unwrap();
            let size = (words[at("size") + 1].parse::<f32>().unwrap(), words[at("size") + 2].parse::<f32>().unwrap());
            let from = (
                words[at("pos_from_cursor") + 1].parse::<f32>().unwrap(),
                words[at("pos_from_cursor") + 2].parse::<f32>().unwrap(),
            );
            let ours = tip.size(&ctx, text);
            assert_eq!(ours.y, size.1, "{name} {n} height");
            // egui's glyph advances are not Qt's: a pixel either way
            assert!((ours.x - size.0).abs() <= 1.0, "{name} {n} width {} vs {}", ours.x, size.0);
            let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 800.0));
            let p = tip.place(pos2(500.0, 400.0), vec2(size.0, size.1), screen);
            assert_eq!((p.x - 500.0, p.y - 400.0), from, "{name} {n} placement");
        }
    }
}

#[test]
fn rows_fill_like_qts_item_views() {
    for (theme, name) in THEMES {
        let g = Golden::load(name);
        let rows = chrome_of(theme).rows;
        assert_eq!(
            g.rgb("tree.hover"),
            g.rgb("tree.base"),
            "{name}: trees have no hover"
        );
        assert_eq!(rows.tree_hover, None);
        assert_eq!(rgb(rows.selection), g.rgb("tree.selected"), "{name}");
        assert_eq!(rgb(rows.table_selection), g.rgb("table.selected"), "{name}");
        assert_eq!(
            g.rgb("tree.selected_unfocused"),
            g.rgb("tree.selected"),
            "{name}: focus does not dim the selection"
        );
        let col = g.pixels("tree.focus_panel_column");
        assert_eq!(rgb(rows.focus_line), col[0], "{name} focus line");
        assert_eq!(rgb(rows.focus_fill_top), col[1], "{name} focus fill top");
        assert_eq!(
            rgb(rows.focus_fill_bottom),
            col[col.len() - 2],
            "{name} focus fill bottom"
        );
        assert_eq!(
            rows.row_height as i32,
            g.get("tree.row0")[3].parse::<i32>().unwrap(),
            "{name} row height"
        );
    }
}

/// Buttons, check boxes, combo boxes and tool buttons look the same with
/// and without keyboard focus; a line edit shows its selected text.
#[test]
fn only_line_edits_show_focus_in_qt() {
    for (_, name) in THEMES {
        let g = Golden::load(name);
        for key in ["push_button", "check_box", "combo_box", "tool_button"] {
            let w = g.get(&format!("focus.{key}"));
            assert_eq!(w[1], "1", "{name} {key} took focus");
            assert_eq!(w[3], "0", "{name} {key} changed when focused");
        }
        assert_ne!(g.get("focus.line_edit")[3], "0");
    }
}

/// egui keeps which bars it showed private; its `Debug` text carries it.
#[test]
fn the_shown_bars_are_read_from_egui() {
    let ctx = egui::Context::default();
    let mut shown = [false, false];
    for _ in 0..3 {
        ctx.run_ui(Default::default(), |ui| {
            let out = egui::ScrollArea::vertical()
                .max_height(50.0)
                .show(ui, |ui| {
                    ui.allocate_exact_size(vec2(10.0, 500.0), egui::Sense::hover());
                });
            shown = caspar_common::qt_chrome::scroll::shown_bars(&out.state);
        })
        .textures_delta
        .clear();
    }
    assert_eq!(shown, [false, true]);
}

/// No panel, dialog or tool goes back to egui's own tooltips or scroll bars:
/// `on_hover_text`/`on_hover_ui` and a `ScrollArea` shown with `show*(`
/// instead of `show*_qt(`.
#[test]
fn every_crate_uses_qt_tooltips_and_scroll_bars() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut bad = Vec::new();
    let mut stack = vec![root.clone()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap().flatten() {
            let path = entry.path();
            let name = path.file_name().unwrap().to_string_lossy().to_string();
            if path.is_dir() {
                // sources only: tests may drive egui directly
                if !matches!(name.as_str(), "tests" | "benches" | "target" | "qt_chrome") {
                    stack.push(path);
                }
                continue;
            }
            if !name.ends_with(".rs") {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            for needle in [
                ".on_hover_text(",
                ".on_disabled_hover_text(",
                ".on_hover_ui(",
                ".on_disabled_hover_ui(",
            ] {
                if text.contains(needle) {
                    bad.push(format!("{}: {needle}", path.display()));
                }
            }
            // a ScrollArea chain ending in an egui show
            let mut rest = text.as_str();
            while let Some(at) = rest.find("ScrollArea::") {
                rest = &rest[at + 12..];
                let end = rest.find(['{', ';']).unwrap_or(rest.len());
                let chain = &rest[..end];
                // an area that hides egui's bars draws Qt's own beside it
                // with `qt_chrome::scroll::bar` (the rundown's strip)
                if chain.contains("ScrollBarVisibility::AlwaysHidden") {
                    continue;
                }
                for show in [".show(", ".show_rows(", ".show_viewport("] {
                    if chain.contains(show) {
                        bad.push(format!("{}: ScrollArea{show}", path.display()));
                    }
                }
            }
        }
    }
    assert!(
        bad.is_empty(),
        "use qt_chrome's qt_tip / show_qt:\n{}",
        bad.join("\n")
    );
}

// ---- the window's behaviour (deep review of PR 369) ----

use caspar_common::qt_chrome::{QtScrollArea as _, QtTip as _};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;

/// What a test reads back from its last frame.
#[derive(Default)]
struct Seen {
    /// Each area's inner rect and offset, in the order shown.
    areas: Vec<(Rect, f32)>,
    /// The field that should keep the keyboard.
    button: Option<egui::Id>,
    /// The field lost focus in some frame (it would finish editing).
    lost: bool,
    /// The field's text.
    text: String,
}

fn press(h: &Harness<'_, Seen>, pos: egui::Pos2, button: egui::PointerButton, pressed: bool) {
    h.event(egui::Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers: egui::Modifiers::NONE,
    });
}

fn click(h: &mut Harness<'_, Seen>, pos: egui::Pos2) {
    h.hover_at(pos);
    h.step();
    press(h, pos, egui::PointerButton::Primary, true);
    h.step();
    press(h, pos, egui::PointerButton::Primary, false);
    h.step();
    h.step();
    h.step();
}

fn list(ui: &mut egui::Ui, salt: &str, seen: &mut Seen) {
    let out = egui::ScrollArea::vertical()
        .id_salt(salt)
        .max_height(300.0)
        .auto_shrink([false, false])
        .animated(false)
        .show_qt(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for i in 0..100 {
                ui.add_sized([150.0, 20.0], egui::Label::new(format!("{salt} {i}")));
            }
        });
    seen.areas
        .push((out.inner_rect, out.state.clamped_offset().y));
}

fn harness(app: impl FnMut(&mut egui::Ui, &mut Seen) + 'static) -> Harness<'static, Seen> {
    let mut app = app;
    let mut h = Harness::builder()
        .with_size(vec2(800.0, 500.0))
        .with_step_dt(1.0 / 60.0)
        .with_context_setup(|ctx| {
            caspar_common::qt_chrome::install(ctx, chrome_of(Theme::Flat));
        })
        .build_ui_state(
            move |ui, seen: &mut Seen| {
                seen.areas.clear();
                app(ui, seen)
            },
            Seen::default(),
        );
    h.run_steps(3);
    h
}

/// The point `along` px down the vertical bar beside `inner`.
fn on_bar(inner: Rect, along: f32) -> egui::Pos2 {
    pos2(inner.max.x + 8.0, inner.min.y + along)
}

#[test]
fn a_bar_moves_its_own_area_and_not_a_neighbour() {
    // Settings' layout: two areas side by side in one Ui.
    let mut h = harness(|ui, seen| {
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| list(ui, "left", seen));
            ui.vertical(|ui| list(ui, "right", seen));
        });
    });
    let right = h.state().areas[1].0;
    click(&mut h, on_bar(right, 250.0));
    let areas = &h.state().areas;
    assert_eq!(areas[0].1, 0.0, "the left list stays");
    assert_eq!(areas[1].1, right.height().round(), "the right list pages");
}

#[test]
fn clicking_a_bar_leaves_the_keyboard_where_it_was() {
    let mut h = harness(|ui, seen| {
        let mut text = std::mem::take(&mut seen.text);
        let field = ui
            .add(egui::TextEdit::singleline(&mut text))
            .accessible_name("Hard out");
        seen.text = text;
        if seen.button.is_none() {
            field.request_focus();
        }
        // QLineEdit::editingFinished fires on focus out
        seen.lost |= field.lost_focus();
        seen.button = Some(field.id);
        list(ui, "list", seen);
    });
    let id = h.state().button.unwrap();
    assert_eq!(h.ctx.memory(|m| m.focused()), Some(id));
    let inner = h.state().areas[0].0;
    click(&mut h, on_bar(inner, 250.0));
    assert!(h.state().areas[0].1 > 0.0, "the bar paged");
    assert!(!h.state().lost, "no focus out in any frame: Qt::NoFocus");
    assert_eq!(h.ctx.memory(|m| m.focused()), Some(id));
    assert_eq!(
        h.ctx.options(|o| o.input_options.surrender_focus_on),
        egui::SurrenderFocusOn::default(),
        "egui's own rule is back after the click"
    );
}

#[test]
fn scroll_here_puts_the_handle_where_the_menu_was_asked_for() {
    let mut h = harness(|ui, seen| list(ui, "list", seen));
    let inner = h.state().areas[0].0;
    let at = on_bar(inner, 150.0);
    h.hover_at(at);
    h.step();
    press(&h, at, egui::PointerButton::Secondary, true);
    h.step();
    press(&h, at, egui::PointerButton::Secondary, false);
    h.run_steps(3);
    h.get_by_label("Scroll here").click();
    h.run_steps(4);
    // pixelPosToRangeValue over the groove (Flat: 17 px hidden arrows),
    // for 2,000 px of rows.
    let c = chrome_of(Theme::Flat);
    let look = &c.scroll_v;
    let max = 2000 - inner.height().round() as i32;
    let g = look.geometry(
        Orientation::Vertical,
        inner.height().round() as i32,
        max,
        inner.height().round() as i32,
        0,
    );
    let want = look.value_at(&g, max, 150);
    assert!(want > 0 && want < max, "{want}");
    assert_eq!(h.state().areas[0].1, want as f32);
}

/// How many tooltip layers are drawn this frame.
fn tips_shown(h: &Harness<'_, Seen>) -> usize {
    h.ctx.memory(|m| {
        m.layer_ids()
            .filter(|l| l.order == egui::Order::Tooltip && m.areas().is_visible(l))
            .count()
    })
}

#[test]
fn a_key_hides_the_tip_until_the_pointer_moves() {
    let mut h = harness(|ui, _| {
        ui.label("Has a tip").qt_tip("The tip");
    });
    let rect = h.get_by_label("Has a tip").rect();
    h.hover_at(rect.center());
    h.run_steps(60);
    assert_eq!(tips_shown(&h), 1, "open after 700 ms");
    h.key_press(egui::Key::ArrowDown);
    h.step();
    h.run_steps(30);
    assert_eq!(
        tips_shown(&h),
        0,
        "QTipLabel hides on a key and stays hidden"
    );
    h.hover_at(rect.center() + vec2(2.0, 0.0));
    h.run_steps(60);
    assert_eq!(tips_shown(&h), 1, "a move wakes it again");
}

#[test]
fn only_one_tip_shows_where_two_widgets_have_one() {
    let mut h = harness(|ui, seen| {
        let (rect, row) = ui.allocate_exact_size(vec2(300.0, 40.0), egui::Sense::click());
        row.qt_tip("The row's note");
        let mark = Rect::from_min_size(rect.min + vec2(10.0, 10.0), vec2(20.0, 20.0));
        ui.interact(mark, egui::Id::unique("mark"), egui::Sense::hover())
            .qt_tip("The mark");
        seen.areas.push((mark, 0.0));
    });
    let mark = h.state().areas[0].0;
    h.hover_at(mark.center());
    h.run_steps(60);
    assert_eq!(tips_shown(&h), 1, "one tip, not two stacked");
    // and it expires after 10 s like any other
    h.run_steps(60 * 11);
    assert_eq!(tips_shown(&h), 0, "gone after 10 s");
}

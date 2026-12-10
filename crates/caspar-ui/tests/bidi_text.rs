//! Right-to-left, mixed-direction and emoji text, laid out and edited as Qt
//! does (EL-13 in docs/egui-limits.md).
//!
//! `oracle/bidi_text/build.sh` runs Qt's own text engine on `cases.txt` with
//! the client's Open Sans and the test fonts in `tests/fonts` (subsets of Noto
//! Sans Hebrew, Noto Sans Arabic and Noto Color Emoji), and writes
//! `tests/golden/bidi_text/qt.txt`. This test lays the same text out with the
//! client's egui (the patched epaint in `third_party/`) on the same fonts and
//! checks, case by case:
//!
//! - the paragraph direction Qt picks (`Qt::LayoutDirectionAuto`: the first
//!   strong letter), and the text width;
//! - the cursor's x at every grapheme boundary (`QTextLine::cursorToX`), which
//!   pins the visual order of every run, joined Arabic letters' widths, mirrored
//!   brackets and the bidi controls, for a label or line edit (auto direction)
//!   and for an item view row (always left to right);
//! - where Right and Left move a `QLineEdit`'s cursor (graphemes; swapped in a
//!   right-to-left field);
//! - what Delete (a grapheme) and Backspace (one code point) remove.
//!
//! Positions are within 2 px: epaint starts every glyph on a whole pixel (the
//! raster carries the fraction) and moves each right-to-left run by whole
//! pixels, where Qt's `cursorToX` keeps fractions.

use std::sync::Arc;

use eframe::egui::{
    self,
    text::{CCursor, CharIndex, LayoutJob, TextDirection},
    FontData, FontDefinitions, FontFamily, FontId, TextBuffer as _,
};

const GOLDEN: &str = include_str!("golden/bidi_text/qt.txt");
const CASES: &str = include_str!("../../../oracle/bidi_text/cases.txt");

/// How far a cursor position may be from Qt's.
const TOLERANCE: f32 = 2.0;

/// Open Sans, then the test fonts: the chain the oracle's fontconfig gives Qt.
fn context() -> egui::Context {
    let mut fonts = FontDefinitions::empty();
    let faces: [(&str, &[u8]); 4] = [
        (
            "OpenSans-Regular",
            include_bytes!("../assets/fonts/OpenSans-Regular.ttf"),
        ),
        ("TestHebrew", include_bytes!("fonts/TestHebrew.ttf")),
        ("TestArabic", include_bytes!("fonts/TestArabic.ttf")),
        ("TestColorEmoji", include_bytes!("fonts/TestColorEmoji.ttf")),
    ];
    for (name, bytes) in faces {
        let mut data = FontData::from_static(bytes);
        if name == "TestColorEmoji" {
            // A bitmap emoji font, sized like Qt's FreeType engine, as the
            // window sizes the system one.
            data.tweak.scale = caspar_ui::emoji_font::BITMAP_EMOJI_SCALE;
        }
        fonts.font_data.insert(name.into(), Arc::new(data));
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .push(name.into());
    }
    let ctx = egui::Context::default();
    ctx.set_fonts(fonts);
    let mut out = ctx.run_ui(Default::default(), |_ui| {});
    out.textures_delta.clear();
    ctx
}

fn galley(ctx: &egui::Context, text: &str, direction: TextDirection) -> Arc<egui::Galley> {
    let mut job = LayoutJob::simple_singleline(
        text.to_owned(),
        FontId::new(12.0, FontFamily::Proportional),
        egui::Color32::WHITE,
    );
    job.text_direction = direction;
    ctx.fonts_mut(|f| f.layout_job(job))
}

fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, chars.peek()) {
            ('\\', Some('n')) => {
                chars.next();
                out.push('\n');
            }
            ('\\', Some(&u)) if u == 'u' || u == 'U' => {
                chars.next();
                let n = if u == 'u' { 4 } else { 8 };
                let hex: String = (0..n).filter_map(|_| chars.next()).collect();
                out.push(char::from_u32(u32::from_str_radix(&hex, 16).unwrap()).unwrap());
            }
            _ => out.push(c),
        }
    }
    out
}

#[derive(Default, Debug)]
struct Case {
    name: String,
    auto_rtl: bool,
    auto_width: f32,
    auto_x: Vec<Option<f32>>,
    ltr_width: f32,
    ltr_x: Vec<Option<f32>>,
    walks: Vec<(String, Vec<usize>)>,
    delete: Vec<(usize, usize, usize)>,
    backspace: Vec<(usize, usize, usize)>,
}

fn field<'a>(line: &'a str, key: &str) -> &'a str {
    line.split_whitespace()
        .find_map(|w| w.strip_prefix(key).and_then(|w| w.strip_prefix('=')))
        .unwrap_or_else(|| panic!("no {key}= in {line:?}"))
}

fn xs(line: &str) -> Vec<Option<f32>> {
    let (_, x) = line.split_once("x=").unwrap();
    x.split_whitespace()
        .map(|v| (v != "-").then(|| v.parse().unwrap()))
        .collect()
}

fn removals(list: &str) -> Vec<(usize, usize, usize)> {
    list.split_whitespace()
        .map(|item| {
            let (p, range) = item.split_once(':').unwrap();
            let (a, b) = range.split_once('-').unwrap();
            (p.parse().unwrap(), a.parse().unwrap(), b.parse().unwrap())
        })
        .collect()
}

fn golden() -> Vec<Case> {
    let mut cases: Vec<Case> = Vec::new();
    for line in GOLDEN.lines() {
        if let Some(name) = line.strip_prefix("case ") {
            cases.push(Case {
                name: name.to_owned(),
                ..Default::default()
            });
            continue;
        }
        let case = cases.last_mut().expect("case line first");
        if line.starts_with("auto ") {
            case.auto_rtl = field(line, "rtl") == "1";
            case.auto_width = field(line, "width").parse().unwrap();
            case.auto_x = xs(line);
        } else if line.starts_with("ltr ") {
            case.ltr_width = field(line, "width").parse().unwrap();
            case.ltr_x = xs(line);
        } else if let Some(list) = line.strip_prefix("delete=") {
            case.delete = removals(list);
        } else if let Some(list) = line.strip_prefix("backspace=") {
            case.backspace = removals(list);
        } else if let Some((walk, list)) = line.split_once('=') {
            let positions = list
                .split_whitespace()
                .map(|p| p.parse().unwrap())
                .collect();
            case.walks.push((walk.to_owned(), positions));
        }
    }
    cases
}

fn texts() -> Vec<(String, String)> {
    CASES
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .map(|l| {
            let (name, text) = l.split_once('|').unwrap();
            (name.to_owned(), unescape(text))
        })
        .collect()
}

/// The text of the case, first paragraph only (what the oracle measures).
fn paragraph(case: &Case) -> String {
    let (_, text) = texts()
        .into_iter()
        .find(|(name, _)| *name == case.name)
        .unwrap_or_else(|| panic!("{} is not in cases.txt", case.name));
    text.split('\n').next().unwrap().to_owned()
}

/// `[a, b)` removed from `before` to give `after`, found as the oracle finds it
/// (longest common prefix), so the same edit reads the same on both sides.
fn removed(before: &str, after: &str) -> (usize, usize) {
    let before: Vec<char> = before.chars().collect();
    let after: Vec<char> = after.chars().collect();
    let a = before
        .iter()
        .zip(&after)
        .take_while(|(x, y)| x == y)
        .count();
    (a, a + before.len() - after.len())
}

/// Emoji sequences that Qt 6.4.2 (the golden file's Qt) draws as their parts:
/// a family as three people, a flag as two letters, a skin tone as a swatch
/// after the hand. epaint draws each as the one picture the font has for it,
/// as browsers and newer Qt do; these cases check direction, keys and
/// deletion but not the x positions or the width. See DIFFERENCES.md
/// (ui/emoji-sequences-one-picture).
const QT_642_DRAWS_EMOJI_PARTS: [&str; 3] = ["family", "flag", "skin_tone"];

fn check_positions(
    errors: &mut Vec<String>,
    what: &str,
    case: &Case,
    galley: &egui::Galley,
    width: f32,
    expected: &[Option<f32>],
) {
    if (galley.size().x - width).abs() > TOLERANCE {
        errors.push(format!(
            "{} {what}: width {:.2}, Qt {width:.2}",
            case.name,
            galley.size().x
        ));
    }
    for (p, x) in expected.iter().enumerate() {
        let Some(x) = x else { continue };
        let got = galley.pos_from_cursor(CCursor::new(p)).min.x;
        if (got - x).abs() > TOLERANCE {
            errors.push(format!(
                "{} {what}: cursor {p} at x {got:.2}, Qt {x:.2}",
                case.name
            ));
        }
    }
}

#[test]
fn layout_and_editing_match_qt() {
    let ctx = context();
    let cases = golden();
    assert!(cases.len() >= 20, "golden file has {} cases", cases.len());
    let mut errors = Vec::new();
    for case in &cases {
        let text = paragraph(case);
        let chars = text.chars().count();
        assert_eq!(case.auto_x.len(), chars + 1, "{}: golden length", case.name);

        let auto = galley(&ctx, &text, TextDirection::Auto);
        let rtl = auto.rows.first().is_some_and(|r| r.right_to_left);
        if rtl != case.auto_rtl {
            errors.push(format!(
                "{}: right to left {rtl}, Qt {}",
                case.name, case.auto_rtl
            ));
        }
        if !QT_642_DRAWS_EMOJI_PARTS.contains(&case.name.as_str()) {
            check_positions(
                &mut errors,
                "auto",
                case,
                &auto,
                case.auto_width,
                &case.auto_x,
            );
            let ltr = galley(&ctx, &text, TextDirection::LeftToRight);
            check_positions(&mut errors, "ltr", case, &ltr, case.ltr_width, &case.ltr_x);
        }

        for (walk, expected) in &case.walks {
            let (right, from_end) = match walk.as_str() {
                "right_from_start" => (true, false),
                "left_from_start" => (false, false),
                "right_from_end" => (true, true),
                "left_from_end" => (false, true),
                other => panic!("unknown walk {other}"),
            };
            let mut cursor = if from_end { auto.end() } else { auto.begin() };
            let mut got = Vec::new();
            loop {
                let next = if right {
                    auto.cursor_right_one_character(&cursor)
                } else {
                    auto.cursor_left_one_character(&cursor)
                };
                if next.index == cursor.index {
                    break;
                }
                got.push(next.index.0);
                cursor = next;
            }
            if &got != expected {
                errors.push(format!("{} {walk}: {got:?}, Qt {expected:?}", case.name));
            }
        }

        for (key, list) in [("Delete", &case.delete), ("Backspace", &case.backspace)] {
            for &(p, a, b) in list {
                let mut s = text.clone();
                if key == "Delete" {
                    s.delete_next_char(CCursor::new(p));
                } else {
                    s.delete_previous_char(CCursor::new(p));
                }
                let got = removed(&text, &s);
                if got != (a, b) {
                    errors.push(format!(
                        "{} {key} at {p}: removed {got:?}, Qt [{a}, {b})",
                        case.name
                    ));
                }
            }
        }
    }
    assert!(
        errors.is_empty(),
        "{} differences from Qt:\n{}",
        errors.len(),
        errors.join("\n")
    );
}

/// A wrapped right-to-left paragraph: every row runs right to left, the rows
/// keep the words in reading order, and a cursor click maps back to the
/// character under it.
#[test]
fn wrapped_right_to_left_rows_read_in_order() {
    let ctx = context();
    let text = "שלום עולם שלום עולם";
    let mut job = LayoutJob::simple(
        text.to_owned(),
        FontId::new(12.0, FontFamily::Proportional),
        egui::Color32::WHITE,
        40.0,
    );
    job.text_direction = TextDirection::Auto;
    let galley = ctx.fonts_mut(|f| f.layout_job(job));
    assert!(galley.rows.len() >= 2);
    let mut index = 0;
    for row in &galley.rows {
        assert!(row.right_to_left);
        // The first letter of each row's word is the rightmost glyph drawn.
        let first = row.glyphs.iter().find(|g| !g.chr.is_whitespace()).unwrap();
        let rightmost = row
            .glyphs
            .iter()
            .filter(|g| g.advance_width > 0.0 && !g.chr.is_whitespace())
            .max_by(|a, b| a.pos.x.total_cmp(&b.pos.x))
            .unwrap();
        assert_eq!(first.chr, rightmost.chr);
        // A click on each glyph's right half puts the cursor before it.
        for (i, glyph) in row.glyphs.iter().enumerate() {
            if glyph.advance_width <= 0.0 || glyph.chr.is_whitespace() {
                continue;
            }
            let pos = egui::vec2(
                row.pos.x + glyph.pos.x + glyph.advance_width * 0.75,
                row.pos.y + row.size.y * 0.5,
            );
            assert_eq!(galley.cursor_from_pos(pos).index, CharIndex(index + i));
        }
        index += row.char_count_including_newline().0;
    }
}

/// Selecting across a direction change paints the selected glyphs, wherever the
/// reordering put them, and nothing between: "abc שלום" with "c ש" selected
/// is two pieces.
#[test]
fn selection_in_mixed_text_covers_the_selected_glyphs() {
    let ctx = context();
    let text = "abc שלום";
    let mut galley = galley(&ctx, text, TextDirection::Auto);
    let before = galley.rows[0].visuals.mesh.indices.len();
    egui::text_selection::visuals::paint_text_selection(
        &mut galley,
        &ctx.global_style().visuals,
        &egui::text_selection::CCursorRange::two(CCursor::new(2), CCursor::new(5)),
        None,
    );
    // Two rectangles (6 indices each): "c " on the left, "ש" at the far right.
    assert_eq!(galley.rows[0].visuals.mesh.indices.len(), before + 12);
}

/// A field whose text starts right to left lines up on the right, as a
/// QLineEdit does; one that starts left to right stays on the left.
#[test]
fn right_to_left_field_text_lines_up_on_the_right() {
    let ctx = context();
    for (text, right) in [("שלום abc", true), ("abc שלום", false)] {
        let mut text_rect = egui::Rect::NOTHING;
        let mut field = egui::Rect::NOTHING;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 600.0),
            )),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| {
            let mut s = text.to_owned();
            let output = egui::TextEdit::singleline(&mut s)
                .desired_width(200.0)
                .show(ui);
            field = output.response.rect;
            // The galley is painted with its left edge at `galley_pos`.
            text_rect = egui::Rect::from_min_size(output.galley_pos, output.galley.size());
        });
        out.textures_delta.clear();
        let gap_left = text_rect.left() - field.left();
        let gap_right = field.right() - text_rect.right();
        if right {
            assert!(gap_right < gap_left, "{text}: {text_rect:?} in {field:?}");
        } else {
            assert!(gap_left < gap_right, "{text}: {text_rect:?} in {field:?}");
        }
    }
}

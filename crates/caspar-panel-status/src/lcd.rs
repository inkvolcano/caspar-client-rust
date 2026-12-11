//! A flat seven-segment display, standing in for `QLCDNumber` with
//! `QLCDNumber::Flat`: the Clock and the Duration countdown draw their digits
//! with it, over a dim "88" shadow.

use egui::{pos2, vec2, Color32, Painter, Pos2, Rect, Shape, Stroke};

/// Which of the seven segments (a to g) light for a character.
pub fn segments(c: char) -> [bool; 7] {
    //           a      b      c      d      e      f      g
    match c {
        '0' => [true, true, true, true, true, true, false],
        '1' => [false, true, true, false, false, false, false],
        '2' => [true, true, false, true, true, false, true],
        '3' => [true, true, true, true, false, false, true],
        '4' => [false, true, true, false, false, true, true],
        '5' => [true, false, true, true, false, true, true],
        '6' => [true, false, true, true, true, true, true],
        '7' => [true, true, true, false, false, false, false],
        '8' => [true; 7],
        '9' => [true, true, true, true, false, true, true],
        '-' => [false, false, false, false, false, false, true],
        _ => [false; 7],
    }
}

/// Draws one digit in `rect`.
pub fn digit(painter: &Painter, rect: Rect, c: char, colour: Color32) {
    let on = segments(c);
    let w = rect.width();
    let h = rect.height();
    let t = (w.min(h) * 0.14).max(1.5);
    let left = rect.left() + t * 0.5;
    let right = rect.right() - t * 0.5;
    let top = rect.top() + t * 0.5;
    let mid = rect.center().y;
    let bottom = rect.bottom() - t * 0.5;
    let gap = t * 0.6;

    let horizontal = |y: f32| [pos2(left + gap, y), pos2(right - gap, y)];
    let vertical = |x: f32, y0: f32, y1: f32| [pos2(x, y0 + gap), pos2(x, y1 - gap)];
    let lines: [[Pos2; 2]; 7] = [
        horizontal(top),
        vertical(right, top, mid),
        vertical(right, mid, bottom),
        horizontal(bottom),
        vertical(left, mid, bottom),
        vertical(left, top, mid),
        horizontal(mid),
    ];
    for (lit, line) in on.iter().zip(lines) {
        if *lit {
            painter.add(Shape::line_segment(line, Stroke::new(t, colour)));
        }
    }
}

/// Draws `text` as LCD digits across `rect`: digits take equal cells, ':' and
/// '.' a narrow one.
pub fn text(painter: &Painter, rect: Rect, text: &str, colour: Color32) {
    let narrow = |c: char| c == ':' || c == '.';
    let units: f32 = text
        .chars()
        .map(|c| if narrow(c) { 0.35 } else { 1.0 })
        .sum();
    if units <= 0.0 {
        return;
    }
    let unit = rect.width() / units;
    let mut x = rect.left();
    for c in text.chars() {
        let width = if narrow(c) { unit * 0.35 } else { unit };
        let cell = Rect::from_min_size(pos2(x, rect.top()), vec2(width, rect.height()));
        if narrow(c) {
            let r = (unit * 0.07).max(1.0);
            if c == ':' {
                painter.circle_filled(
                    pos2(cell.center().x, rect.top() + rect.height() * 0.3),
                    r,
                    colour,
                );
                painter.circle_filled(
                    pos2(cell.center().x, rect.top() + rect.height() * 0.7),
                    r,
                    colour,
                );
            } else {
                painter.circle_filled(pos2(cell.center().x, rect.bottom() - r), r, colour);
            }
        } else {
            digit(
                painter,
                cell.shrink2(vec2(unit * 0.12, rect.height() * 0.06)),
                c,
                colour,
            );
        }
        x += width;
    }
}

/// An LCD readout with its shadow: `shadow` (usually all eights) drawn in
/// `shadow_colour` behind `value`.
pub fn readout(
    ui: &mut egui::Ui,
    size: egui::Vec2,
    value: &str,
    colour: Color32,
    shadow: Option<(&str, Color32)>,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::hover());
    let painter = ui.painter_at(rect);
    if let Some((shadow, shadow_colour)) = shadow {
        text(&painter, rect, shadow, shadow_colour);
    }
    text(&painter, rect, value, colour);
    response
}

/// `getSegments` in qlcdnumber.cpp: Qt's segment numbers for `c` (0 top,
/// 1 upper left, 2 upper right, 3 middle, 4 lower left, 5 lower right,
/// 6 bottom, 7 point, 8 and 9 the colon's dots). Every character Qt draws,
/// with its own spellings (`A`-`F` either case, `h`/`H`, `o`/`O`, ...); any
/// other character is a blank digit.
fn qt_segments(c: char) -> &'static [u8] {
    match c {
        '0' | 'O' => &[0, 1, 2, 4, 5, 6],
        '1' => &[2, 5],
        '2' => &[0, 2, 3, 4, 6],
        '3' => &[0, 2, 3, 5, 6],
        '4' => &[1, 2, 3, 5],
        '5' | 'S' | 's' => &[0, 1, 3, 5, 6],
        '6' => &[0, 1, 3, 4, 5, 6],
        '7' => &[0, 2, 5],
        '8' => &[0, 1, 2, 3, 4, 5, 6],
        '9' | 'g' => &[0, 1, 2, 3, 5, 6],
        '-' => &[3],
        '.' => &[7],
        'A' | 'a' => &[0, 1, 2, 3, 4, 5],
        'B' | 'b' => &[1, 3, 4, 5, 6],
        'C' | 'c' => &[0, 1, 4, 6],
        'D' | 'd' => &[2, 3, 4, 5, 6],
        'E' | 'e' => &[0, 1, 3, 4, 6],
        'F' | 'f' => &[0, 1, 3, 4],
        'h' => &[1, 3, 4, 5],
        'H' => &[1, 2, 3, 4, 5],
        'L' | 'l' => &[1, 4, 6],
        'o' => &[3, 4, 5, 6],
        'P' | 'p' => &[0, 1, 2, 3, 4],
        'R' | 'r' => &[3, 4],
        'u' => &[4, 5, 6],
        'U' => &[1, 2, 4, 5, 6],
        'Y' | 'y' => &[1, 2, 3, 5, 6],
        ':' => &[8, 9],
        '\'' => &[0, 1, 2, 3],
        _ => &[],
    }
}

/// `QLCDNumberPrivate::drawSegment` for a `Flat` number: the segment's
/// polygon, in pixels from the digit's top left.
fn qt_segment(segment: u8, seg_len: i32) -> Vec<(i32, i32)> {
    let w = seg_len / 5;
    let l = seg_len;
    let at = |dx: i32, dy: i32, points: &[(i32, i32)]| -> Vec<(i32, i32)> {
        points.iter().map(|(x, y)| (dx + x, dy + y)).collect()
    };
    match segment {
        0 => at(0, 0, &[(l - 1, 0), (l - w - 1, w), (w, w), (0, 0)]),
        1 => at(0, 1, &[(w, w), (w, l - w / 2 - 2), (0, l - 2), (0, 0)]),
        2 => at(
            l - 1,
            1,
            &[(0, l - 2), (-w, l - w / 2 - 2), (-w, w), (0, 0)],
        ),
        3 => {
            let tail: [(i32, i32); 2] = if w & 1 == 1 {
                [(l - w - 3, w / 2 + 1), (w + 2, w / 2 + 1)]
            } else {
                [(l - w - 1, w / 2), (w, w / 2)]
            };
            at(
                0,
                l,
                &[
                    (w, -w / 2),
                    (l - w - 1, -w / 2),
                    (l - 1, 0),
                    tail[0],
                    tail[1],
                    (0, 0),
                ],
            )
        }
        4 => at(0, l + 1, &[(w, w / 2), (w, l - w - 2), (0, l - 2), (0, 0)]),
        5 => at(
            l - 1,
            l + 1,
            &[(0, l - 2), (-w, l - w - 2), (-w, w / 2), (0, 0)],
        ),
        6 => at(0, l * 2, &[(w, -w), (l - w - 1, -w), (l - 1, 0), (0, 0)]),
        7 => at(l / 2, l * 2, &[(w, 0), (w, -w), (0, -w), (0, 0)]),
        8 => at(
            l / 2 - w / 2 + 1,
            l / 2 + w,
            &[(w, 0), (w, -w), (0, -w), (0, 0)],
        ),
        9 => at(
            l / 2 - w / 2 + 1,
            3 * l / 2 + w,
            &[(w, 0), (w, -w), (0, -w), (0, 0)],
        ),
        _ => Vec::new(),
    }
}

/// A `QLCDNumber` of `digit_count` digits in `Flat` style, `rect` being the
/// widget: Qt's own sizes (`drawString`: the segment length from the
/// widget's width and height, the digits centred), the text right-aligned
/// in the digits as `display(QString)` does, `:` taking a whole digit.
pub fn qt_number(painter: &Painter, rect: Rect, text: &str, digit_count: usize, colour: Color32) {
    let n = digit_count.max(1) as i32;
    let (width, height) = (rect.width() as i32, rect.height() as i32);
    let digit_space = 1;
    let x_seg_len = width * 5 / (n * (5 + digit_space) + digit_space);
    let y_seg_len = height * 5 / 12;
    let seg_len = x_seg_len.min(y_seg_len);
    if seg_len <= 0 {
        return;
    }
    let x_advance = seg_len * (5 + digit_space) / 5;
    let x_offset = (width - n * x_advance + seg_len / 5) / 2;
    let y_offset = (height - seg_len * 2) / 2;
    let chars: Vec<char> = text.chars().collect();
    let skip = chars.len().saturating_sub(digit_count);
    let pad = digit_count.saturating_sub(chars.len());
    for (i, c) in std::iter::repeat_n(' ', pad)
        .chain(chars[skip..].iter().copied())
        .enumerate()
    {
        let left = rect.left() + (x_offset + x_advance * i as i32) as f32;
        let top = rect.top() + y_offset as f32;
        for &segment in qt_segments(c) {
            let points = qt_segment(segment, seg_len)
                .into_iter()
                .map(|(x, y)| pos2(left + x as f32, top + y as f32))
                .collect();
            painter.add(Shape::convex_polygon(points, colour, Stroke::NONE));
        }
    }
}

/// `ClockWidget::createClockCard`: a 130x52 frame with its top left at
/// `origin` holding three two-digit `QLCDNumber`s (40x44 at x 3, 45 and 87,
/// y 4) over their "88" shadows (40x36 at y 8), with a bold 14 px ":"
/// label, 2 px wide, between each pair. `painter` clips the frame to what
/// of it shows.
pub fn clock_card(
    painter: &Painter,
    origin: Pos2,
    (hours, minutes, seconds): (u32, u32, u32),
    colour: Color32,
    shadow: Color32,
) {
    let at = |x: f32, y: f32, w: f32, h: f32| Rect::from_min_size(origin + vec2(x, y), vec2(w, h));
    for x in [3.0, 45.0, 87.0] {
        qt_number(painter, at(x, 8.0, 40.0, 36.0), "88", 2, shadow);
    }
    let colon = egui::FontId::new(14.0, crate::style::bold_family(painter.ctx()));
    for x in [43.0, 85.0] {
        let cell = at(x, 4.0, 2.0, 44.0);
        painter
            .with_clip_rect(cell.intersect(painter.clip_rect()))
            .text(
                cell.center(),
                egui::Align2::CENTER_CENTER,
                ":",
                colon.clone(),
                colour,
            );
    }
    for (x, value) in [(3.0, hours), (45.0, minutes), (87.0, seconds)] {
        qt_number(
            painter,
            at(x, 4.0, 40.0, 44.0),
            &format!("{value:02}"),
            2,
            colour,
        );
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn eight_lights_every_segment() {
        assert_eq!(super::segments('8'), [true; 7]);
        assert_eq!(super::segments('1').iter().filter(|s| **s).count(), 2);
        assert_eq!(super::segments(' '), [false; 7]);
    }

    #[test]
    fn qt_segment_lengths() {
        // A 40x44 two-digit clock LCD: xSegLen 200/13 = 15, ySegLen 220/12
        // = 18, so segments are 15 px long and 3 px thick.
        let top = super::qt_segment(0, 15);
        assert_eq!(top, vec![(14, 0), (11, 3), (3, 3), (0, 0)]);
        assert_eq!(super::qt_segments(':'), &[8, 9]);
    }
}

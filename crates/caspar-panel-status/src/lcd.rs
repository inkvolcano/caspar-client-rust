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

#[cfg(test)]
mod tests {
    #[test]
    fn eight_lights_every_segment() {
        assert_eq!(super::segments('8'), [true; 7]);
        assert_eq!(super::segments('1').iter().filter(|s| **s).count(), 2);
        assert_eq!(super::segments(' '), [false; 7]);
    }
}

//! The original's symbol glyphs (≡ 🔒 🔓 ⏱ ⟳ ⏸ ▲ ▼ 🖼 ✎), drawn with the
//! painter: egui's bundled fonts have none of them, and a panel must not
//! depend on what fonts a machine has.

use egui::{pos2, vec2, Color32, Painter, Pos2, Rect, Shape, Stroke};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
/// An icon the panels draw in place of an emoji glyph.
pub enum Icon {
    /// ≡, the panel menu.
    Menu,
    /// A closed lock.
    Lock,
    /// An open lock.
    Unlock,
    /// A stopwatch.
    Stopwatch,
    /// The loop arrow.
    Loop,
    /// Pause.
    Pause,
    /// An up arrow.
    Up,
    /// A down arrow.
    Down,
    /// A picture (the item has a reference image).
    Picture,
    /// A pencil (the item has a note).
    Pencil,
}

impl Icon {
    /// The icon a glyph of the original stands for.
    pub fn for_glyph(c: char) -> Option<Icon> {
        Some(match c {
            '\u{2261}' => Icon::Menu,
            '\u{1F512}' => Icon::Lock,
            '\u{1F513}' => Icon::Unlock,
            '\u{23F1}' => Icon::Stopwatch,
            '\u{27F3}' => Icon::Loop,
            '\u{23F8}' => Icon::Pause,
            '\u{25B2}' => Icon::Up,
            '\u{25BC}' => Icon::Down,
            '\u{1F5BC}' => Icon::Picture,
            '\u{270E}' => Icon::Pencil,
            _ => return None,
        })
    }
}

fn arc(center: Pos2, radius: f32, from: f32, to: f32) -> Vec<Pos2> {
    let steps = 16;
    (0..=steps)
        .map(|i| {
            let a = from + (to - from) * i as f32 / steps as f32;
            center + vec2(a.cos(), a.sin()) * radius
        })
        .collect()
}

/// Draws `icon` centred in `rect`, sized to its smaller side.
pub fn paint(painter: &Painter, rect: Rect, icon: Icon, colour: Color32) {
    let s = rect.width().min(rect.height());
    let c = rect.center();
    let stroke = Stroke::new((s * 0.11).max(1.0), colour);
    let u = s / 2.0;
    use std::f32::consts::PI;
    match icon {
        Icon::Menu => {
            for dy in [-0.45, 0.0, 0.45] {
                painter.line_segment(
                    [
                        pos2(c.x - u * 0.7, c.y + dy * u),
                        pos2(c.x + u * 0.7, c.y + dy * u),
                    ],
                    stroke,
                );
            }
        }
        Icon::Lock | Icon::Unlock => {
            let body = Rect::from_center_size(pos2(c.x, c.y + u * 0.3), vec2(u * 1.3, u * 0.9));
            painter.rect_filled(body, 1.0, colour);
            let shackle_centre = if icon == Icon::Lock {
                pos2(c.x, body.top())
            } else {
                pos2(c.x + u * 0.45, body.top() - u * 0.2)
            };
            let r = u * 0.42;
            let mut points = vec![pos2(
                shackle_centre.x - r,
                if icon == Icon::Lock {
                    body.top()
                } else {
                    shackle_centre.y + u * 0.1
                },
            )];
            points.extend(arc(
                pos2(shackle_centre.x, shackle_centre.y - u * 0.25),
                r,
                PI,
                2.0 * PI,
            ));
            points.push(pos2(shackle_centre.x + r, body.top()));
            painter.add(Shape::line(points, stroke));
        }
        Icon::Stopwatch => {
            let centre = pos2(c.x, c.y + u * 0.12);
            painter.circle_stroke(centre, u * 0.72, stroke);
            painter.line_segment(
                [
                    pos2(c.x, centre.y - u * 0.72),
                    pos2(c.x, centre.y - u * 0.95),
                ],
                stroke,
            );
            painter.line_segment([centre, pos2(c.x + u * 0.3, centre.y - u * 0.35)], stroke);
        }
        Icon::Loop => {
            let r = u * 0.7;
            let points = arc(c, r, -PI * 0.35, PI * 1.45);
            let end = *points.last().unwrap_or(&c);
            painter.add(Shape::line(points, stroke));
            let head = u * 0.35;
            painter.add(Shape::convex_polygon(
                vec![
                    pos2(end.x - head, end.y - head * 0.2),
                    pos2(end.x + head * 0.6, end.y - head * 0.6),
                    pos2(end.x + head * 0.2, end.y + head * 0.8),
                ],
                colour,
                Stroke::NONE,
            ));
        }
        Icon::Pause => {
            for dx in [-0.32, 0.32] {
                let bar = Rect::from_center_size(pos2(c.x + dx * u, c.y), vec2(u * 0.32, u * 1.4));
                painter.rect_filled(bar, 0.0, colour);
            }
        }
        Icon::Up | Icon::Down => {
            let d = if icon == Icon::Up { -1.0 } else { 1.0 };
            painter.add(Shape::convex_polygon(
                vec![
                    pos2(c.x, c.y + d * u * 0.5),
                    pos2(c.x - u * 0.6, c.y - d * u * 0.4),
                    pos2(c.x + u * 0.6, c.y - d * u * 0.4),
                ],
                colour,
                Stroke::NONE,
            ));
        }
        Icon::Picture => {
            let frame = Rect::from_center_size(c, vec2(u * 1.6, u * 1.2));
            painter.rect_stroke(frame, 0.0, stroke, egui::StrokeKind::Inside);
            painter.add(Shape::line(
                vec![
                    frame.left_bottom() + vec2(u * 0.2, -u * 0.2),
                    pos2(c.x - u * 0.1, c.y),
                    pos2(c.x + u * 0.2, c.y + u * 0.25),
                    pos2(frame.right() - u * 0.2, c.y - u * 0.2),
                ],
                stroke,
            ));
        }
        Icon::Pencil => {
            painter.line_segment(
                [
                    pos2(c.x - u * 0.7, c.y + u * 0.7),
                    pos2(c.x + u * 0.6, c.y - u * 0.6),
                ],
                Stroke::new(stroke.width * 1.6, colour),
            );
        }
    }
}

/// Draws a glyph string of the original's (such as "⟳ ⏸"), each recognised
/// glyph as its icon in a square cell of `size`; other characters as text.
pub fn glyphs(ui: &mut egui::Ui, text: &str, size: f32, colour: Color32) {
    for c in text.chars() {
        if c == ' ' {
            ui.add_space(size * 0.3);
            continue;
        }
        let (rect, _) = ui.allocate_exact_size(vec2(size, size), egui::Sense::hover());
        match Icon::for_glyph(c) {
            Some(icon) => paint(ui.painter(), rect, icon, colour),
            None => {
                ui.painter().text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    c,
                    egui::FontId::proportional(size),
                    colour,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    // difference: panel-status/symbols-drawn-not-typed
    #[test]
    fn every_glyph_of_the_original_has_an_icon() {
        for c in
            "\u{2261}\u{1F512}\u{1F513}\u{23F1}\u{27F3}\u{23F8}\u{25B2}\u{25BC}\u{1F5BC}\u{270E}"
                .chars()
        {
            assert!(super::Icon::for_glyph(c).is_some(), "{c}");
        }
    }
}

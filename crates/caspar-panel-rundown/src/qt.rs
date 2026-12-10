//! Qt behaviour the rundown view reproduces. `QColor`, `qRound` and the
//! colour arithmetic come from `qtcompat`; what is left here is the rundown's
//! own reading of style-sheet colours.

pub use qtcompat::color::{from_hsl_f, q_round, q_round64, Rgba};

/// The colour as egui paints it.
pub fn to_egui(c: Rgba) -> egui::Color32 {
    egui::Color32::from_rgba_unmultiplied(c.r, c.g, c.b, c.a)
}

/// What `QColor(QString)` makes of a colour typed into Settings, surrounding
/// whitespace ignored. `None` where Qt's colour would be invalid.
pub fn parse_qcolor(text: &str) -> Option<Rgba> {
    qtcompat::color::from_string(text.trim())
}

/// A colour as the original writes it into a row's style sheet:
/// `rgba(r, g, b, a)` with alpha 0 to 255, `rgb(r, g, b)`, `Transparent`, or
/// anything `QColor` reads. A colour Qt's style sheet parser would refuse
/// leaves the row unpainted, which is transparent.
pub fn parse_style_color(text: &str) -> Rgba {
    // Every row's colour is read every frame: no lower-cased copy, no Vec.
    let t = text.trim();
    let strip = |prefix: &str| {
        t.get(..prefix.len())
            .filter(|head| head.eq_ignore_ascii_case(prefix))
            .map(|_| &t[prefix.len()..])
    };
    let inner = strip("rgba(")
        .or_else(|| strip("rgb("))
        .and_then(|rest| rest.strip_suffix(')'));
    if let Some(inner) = inner {
        let mut parts = [0i64; 4];
        let mut count = 0;
        for value in inner
            .split(',')
            .filter_map(|p| p.trim().parse::<i64>().ok())
        {
            if count < 4 {
                parts[count] = value;
            }
            count += 1;
        }
        let clamp = |v: i64| v.clamp(0, 255) as u8;
        let [r, g, b, a] = parts;
        return match count {
            3 => Rgba::new(clamp(r), clamp(g), clamp(b), 255),
            4 => Rgba::new(clamp(r), clamp(g), clamp(b), clamp(a)),
            _ => Rgba::TRANSPARENT,
        };
    }
    parse_qcolor(t).unwrap_or(Rgba::TRANSPARENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn style_colors() {
        assert_eq!(
            parse_style_color("rgba(70, 150, 210, 112)"),
            Rgba::new(70, 150, 210, 112)
        );
        assert_eq!(parse_style_color("Transparent"), Rgba::TRANSPARENT);
        assert_eq!(
            parse_style_color(" RGB(1, x, 2, 300) "),
            Rgba::new(1, 2, 255, 255)
        );
        assert_eq!(parse_style_color("rgba(1,2,3,4,5)"), Rgba::TRANSPARENT);
        assert_eq!(parse_style_color("rgb(1,2)"), Rgba::TRANSPARENT);
        assert_eq!(
            parse_style_color("#444444"),
            Rgba::new(0x44, 0x44, 0x44, 255)
        );
        assert_eq!(parse_qcolor("#80ff0000"), Some(Rgba::new(255, 0, 0, 0x80)));
        assert_eq!(parse_qcolor("not a colour"), None);
    }
}

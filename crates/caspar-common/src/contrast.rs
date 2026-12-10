//! WCAG 2.x contrast: relative luminance, the contrast ratio, blending a
//! translucent colour over what is under it, and picking a readable text
//! colour. Not a port: the C++ client paints fixed text colours. The Rust
//! client uses this where a fixed colour fails AA (see caspar-ui's
//! `theme::contrast` and docs/accessibility-contrast.md).
//!
//! Colours are `[r, g, b, a]`, unpremultiplied, as Qt and the stylesheets
//! write them.

/// AA for normal text (WCAG 2.2, 1.4.3).
pub const AA_TEXT: f64 = 4.5;
/// AA for large text (18 pt, or 14 pt bold) and for non-text parts (1.4.11).
pub const AA_LARGE: f64 = 3.0;

/// An unpremultiplied colour.
pub type Rgba = [u8; 4];

fn channel(c: u8) -> f64 {
    let c = f64::from(c) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Relative luminance (alpha ignored).
pub fn luminance(c: Rgba) -> f64 {
    0.2126 * channel(c[0]) + 0.7152 * channel(c[1]) + 0.0722 * channel(c[2])
}

/// The contrast ratio of two colours, from 1 to 21 (alpha ignored).
pub fn ratio(a: Rgba, b: Rgba) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// `ratio` rounded to two decimals, as WCAG checkers report it.
pub fn ratio_rounded(a: Rgba, b: Rgba) -> f64 {
    (ratio(a, b) * 100.0).round() / 100.0
}

/// `top` painted over `under` (source-over); the result is opaque.
pub fn over(top: Rgba, under: Rgba) -> Rgba {
    let a = f64::from(top[3]) / 255.0;
    let mix = |t: u8, u: u8| (f64::from(t) * a + f64::from(u) * (1.0 - a)).round() as u8;
    [
        mix(top[0], under[0]),
        mix(top[1], under[1]),
        mix(top[2], under[2]),
        255,
    ]
}

/// The text colour for `background`: `preferred` (the theme's) when it meets
/// AA there, otherwise black or white, whichever contrasts more. Keeps the
/// original's look wherever it already reads.
pub fn readable_text(preferred: Rgba, background: Rgba) -> Rgba {
    if ratio_rounded(preferred, background) >= AA_TEXT {
        return preferred;
    }
    let black = [0, 0, 0, 255];
    let white = [255, 255, 255, 255];
    if ratio(black, background) >= ratio(white, background) {
        black
    } else {
        white
    }
}

/// `color` mixed toward white (on a dark background) or black (on a light
/// one) just far enough to reach `needs` against `background`, so a theme's
/// accent keeps its hue but becomes readable as text.
pub fn adjusted(color: Rgba, background: Rgba, needs: f64) -> Rgba {
    let toward = if luminance(background) < 0.5 {
        [255, 255, 255, 255]
    } else {
        [0, 0, 0, 255]
    };
    for step in 0..=100u8 {
        let a = (f64::from(step) / 100.0 * 255.0).round() as u8;
        let mixed = over(
            [toward[0], toward[1], toward[2], a],
            [color[0], color[1], color[2], 255],
        );
        if ratio_rounded(mixed, background) >= needs {
            return [mixed[0], mixed[1], mixed[2], color[3]];
        }
    }
    [toward[0], toward[1], toward[2], color[3]]
}

/// [`readable_text`] for egui colours. `background` may be translucent; it is
/// laid over `under` first. The alpha of `preferred` is kept.
#[cfg(feature = "egui")]
pub fn readable_text_egui(
    preferred: egui::Color32,
    background: egui::Color32,
    under: egui::Color32,
) -> egui::Color32 {
    let un = |c: egui::Color32| c.to_srgba_unmultiplied();
    let shown = over(un(background), un(under));
    let p = un(preferred);
    let [r, g, b, _] = readable_text([p[0], p[1], p[2], 255], shown);
    egui::Color32::from_rgba_unmultiplied(r, g, b, p[3])
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLACK: Rgba = [0, 0, 0, 255];
    const WHITE: Rgba = [255, 255, 255, 255];

    #[test]
    fn known_ratios() {
        assert!((ratio(BLACK, WHITE) - 21.0).abs() < 1e-9);
        assert!((ratio(WHITE, WHITE) - 1.0).abs() < 1e-9);
        // #777 on white is the textbook 4.48, just under AA.
        assert_eq!(ratio_rounded([0x77, 0x77, 0x77, 255], WHITE), 4.48);
    }

    #[test]
    fn over_blends_by_alpha() {
        assert_eq!(over([255, 0, 0, 128], BLACK), [128, 0, 0, 255]);
        assert_eq!(over([1, 2, 3, 255], [9, 9, 9, 255]), [1, 2, 3, 255]);
        assert_eq!(over([1, 2, 3, 0], [9, 9, 9, 255]), [9, 9, 9, 255]);
    }

    #[test]
    fn adjusted_keeps_a_readable_colour_and_lifts_the_rest() {
        let dark = [35, 35, 35, 255];
        assert_eq!(adjusted(WHITE, dark, AA_TEXT), WHITE);
        let blue = [70, 115, 195, 255];
        let lifted = adjusted(blue, dark, AA_TEXT);
        assert!(ratio_rounded(lifted, dark) >= AA_TEXT);
        assert!(lifted[2] > lifted[0], "still blue: {lifted:?}");
        let darkened = adjusted([120, 160, 255, 255], WHITE, AA_TEXT);
        assert!(ratio_rounded(darkened, WHITE) >= AA_TEXT);
    }

    #[test]
    fn readable_text_keeps_the_theme_colour_where_it_reads() {
        let grey = [220, 220, 220, 255];
        assert_eq!(readable_text(grey, [30, 30, 30, 255]), grey);
        // Light grey on bright green fails: black instead.
        assert_eq!(readable_text(grey, [0, 255, 0, 255]), BLACK);
        // Dark text on navy fails: white instead.
        assert_eq!(readable_text([34, 34, 34, 255], [25, 40, 110, 255]), WHITE);
    }
}

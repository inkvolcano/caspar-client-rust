//! How the Inspector's widgets turn a command's values into what they show and
//! back. The Qt behaviour underneath (`QString::number`, `toDouble`, `qBound`,
//! `qRound`, `QColor`) is `qtcompat`'s; what is here is the Inspector's own
//! combination of it.

/// `QString("%1").arg(value).toFloat()` assigned to an `int` spin box or slider:
/// six significant digits, read back, then truncated towards zero the way the
/// implicit float-to-int conversion does. This is why an opacity of 0.29, which
/// is 28.999998 when multiplied in float, shows as 29 and not 28.
pub fn int_from_float_arg(value: f32) -> i32 {
    let text = qtcompat::fmt_g(value as f64);
    let parsed: f32 = qtcompat::to_double_or_zero(&text) as f32;
    parsed as i32
}

/// `QDoubleSpinBox::setValue` keeps `decimals` places: Qt rounds through
/// `QString::number(value, 'f', decimals)` and reads that back.
pub fn round_decimals(value: f64, decimals: usize) -> f64 {
    qtcompat::to_double(&qtcompat::fmt_f(value, decimals)).unwrap_or(value)
}

/// A colour as `#AARRGGBB` in upper case, the way the solid colour section
/// writes what the colour dialog returns.
pub fn argb_hex(a: u8, r: u8, g: u8, b: u8) -> String {
    qtcompat::color::Rgba::new(r, g, b, a)
        .name_hex_argb()
        .to_uppercase()
}

/// Reads `#AARRGGBB` (the `#` optional) the way the solid colour section seeds
/// its colour dialog; anything but eight hex digits gives `None`.
pub fn parse_argb_hex(text: &str) -> Option<(u8, u8, u8, u8)> {
    let hex = text.replace('#', "");
    if hex.chars().count() != 8 {
        return None;
    }
    let byte = |i: usize| u8::from_str_radix(hex.get(i..i + 2).unwrap_or(""), 16).unwrap_or(0);
    Some((byte(0), byte(2), byte(4), byte(6)))
}

/// The template data colour swatch: `QColor(text)` of the value with the
/// whitespace around it ignored, as `(r, g, b, a)`. Every name and `#` form
/// Qt reads (`qtcompat::color::from_string`).
pub fn swatch_colour(text: &str) -> Option<(u8, u8, u8, u8)> {
    qtcompat::color::from_string(text.trim()).map(|c| (c.r, c.g, c.b, c.a))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn float_arg_round_trip_avoids_truncation() {
        // 0.29f * 100 is 28.999998 in float; "%g" makes it 29.
        assert_eq!(int_from_float_arg(0.29f32 * 100.0), 29);
        assert_eq!(int_from_float_arg(0.57f32 * 100.0), 57);
        assert_eq!(int_from_float_arg(1.0f32 * 100.0), 100);
        assert_eq!(int_from_float_arg(-0.5f32 * 1920.0), -960);
        // Truncation, not rounding, once the six digits are read back.
        assert_eq!(int_from_float_arg(12.75), 12);
        assert_eq!(int_from_float_arg(-12.75), -12);
    }

    #[test]
    fn decimals_round_as_qstring_number_does() {
        assert_eq!(round_decimals(0.1234, 3), 0.123);
        assert_eq!(round_decimals(-359.9996, 3), -360.0);
        // An exact tie rounds away from zero ('f' formatting), not to even.
        assert_eq!(round_decimals(0.125, 2), 0.13);
    }

    #[test]
    fn colours() {
        assert_eq!(argb_hex(255, 1, 171, 16), "#FF01AB10");
        assert_eq!(parse_argb_hex("#FF01AB10"), Some((255, 1, 171, 16)));
        assert_eq!(parse_argb_hex("#01AB10"), None);
        assert_eq!(swatch_colour("#f00"), Some((255, 0, 0, 255)));
        assert_eq!(swatch_colour(" #80ff0000 "), Some((255, 0, 0, 128)));
        assert_eq!(swatch_colour("nonsense"), None);
        // Every SVG name Qt knows, not only the common ones.
        assert_eq!(swatch_colour("orange"), Some((255, 165, 0, 255)));
        assert_eq!(
            swatch_colour("lightgoldenrodyellow"),
            Some((250, 250, 210, 255))
        );
    }
}

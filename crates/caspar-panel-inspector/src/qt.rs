//! Qt behaviour the Inspector's numbers go through on their way between a
//! command and a widget. Kept here until it is wanted elsewhere; then it moves
//! to `qtcompat`.

/// `QString("%1").arg(value).toFloat()` assigned to an `int` spin box or slider:
/// six significant digits, read back, then truncated towards zero the way the
/// implicit float-to-int conversion does. This is why an opacity of 0.29, which
/// is 28.999998 when multiplied in float, shows as 29 and not 28.
pub fn int_from_float_arg(value: f32) -> i32 {
    let text = qtcompat::fmt_g(value as f64);
    let parsed: f32 = qtcompat::to_double_or_zero(&text) as f32;
    parsed as i32
}

/// `QSpinBox::setValue` / `QSlider::setValue`: the value clamped to the range.
pub fn bound(min: i32, value: i32, max: i32) -> i32 {
    // qBound(min, value, max) is qMax(min, qMin(max, value)).
    min.max(max.min(value))
}

/// `qRound(double)` as Qt 6 defines it.
pub fn q_round(d: f64) -> i32 {
    if d >= 0.0 {
        (d + 0.5) as i32
    } else {
        let base = (d - 1.0) as i32;
        (d - base as f64 + 0.5) as i32 + base
    }
}

/// `QDoubleSpinBox::setValue` keeps `decimals` places: Qt rounds through
/// `QString::number(value, 'f', decimals)`.
pub fn round_decimals(value: f64, decimals: usize) -> f64 {
    format!("{value:.decimals$}").parse().unwrap_or(value)
}

/// `QFileInfo(path).completeBaseName()`: the file name without its last suffix.
pub fn complete_base_name(path: &str) -> String {
    let file = path.rsplit('/').next().unwrap_or(path);
    match file.rfind('.') {
        Some(dot) => file[..dot].to_string(),
        None => file.to_string(),
    }
}

/// `QString::number(int).rightJustified(width, '0')`: padded, never truncated.
pub fn right_justified(text: &str, width: usize) -> String {
    let len = text.chars().count();
    if len >= width {
        text.to_string()
    } else {
        "0".repeat(width - len) + text
    }
}

/// `QString::toInt(&ok)` in base 10.
pub fn to_int(text: &str) -> Option<i32> {
    qtcompat::to_int(text)
}

/// A colour as `#AARRGGBB` in upper case, the way the solid colour section
/// writes what the colour dialog returns.
pub fn argb_hex(a: u8, r: u8, g: u8, b: u8) -> String {
    format!("#{a:02x}{r:02x}{g:02x}{b:02x}").to_uppercase()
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

/// `QColor(text).name()`-style parsing for the template data colour swatch:
/// `#RGB`, `#RRGGBB`, `#AARRGGBB` and the SVG names Qt knows most often used.
/// Returns `(r, g, b, a)`.
pub fn parse_qcolor(text: &str) -> Option<(u8, u8, u8, u8)> {
    let t = text.trim();
    if let Some(hex) = t.strip_prefix('#') {
        let digit = |c: char| c.to_digit(16).map(|d| d as u8);
        let chars: Vec<char> = hex.chars().collect();
        let all: Option<Vec<u8>> = chars.iter().map(|&c| digit(c)).collect();
        let d = all?;
        return match d.len() {
            3 => Some((d[0] * 17, d[1] * 17, d[2] * 17, 255)),
            6 => Some((d[0] * 16 + d[1], d[2] * 16 + d[3], d[4] * 16 + d[5], 255)),
            8 => Some((
                d[2] * 16 + d[3],
                d[4] * 16 + d[5],
                d[6] * 16 + d[7],
                d[0] * 16 + d[1],
            )),
            _ => None,
        };
    }
    let named = match t.to_ascii_lowercase().as_str() {
        "black" => (0, 0, 0),
        "white" => (255, 255, 255),
        "red" => (255, 0, 0),
        "green" => (0, 128, 0),
        "lime" => (0, 255, 0),
        "blue" => (0, 0, 255),
        "yellow" => (255, 255, 0),
        "cyan" | "aqua" => (0, 255, 255),
        "magenta" | "fuchsia" => (255, 0, 255),
        "gray" | "grey" => (128, 128, 128),
        "orange" => (255, 165, 0),
        "purple" => (128, 0, 128),
        "transparent" => return Some((0, 0, 0, 0)),
        _ => return None,
    };
    Some((named.0, named.1, named.2, 255))
}

/// `QColor::name()`: `#rrggbb`, lower case.
pub fn color_name(r: u8, g: u8, b: u8) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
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
    fn q_round_matches_qt() {
        assert_eq!(q_round(2.5), 3);
        assert_eq!(q_round(2.4), 2);
        assert_eq!(q_round(-2.5), -2);
        assert_eq!(q_round(-2.6), -3);
        assert_eq!(q_round(40.0 * 50.0 / 1000.0), 2);
    }

    #[test]
    fn complete_base_name_drops_last_suffix_and_folder() {
        assert_eq!(complete_base_name("recording.mov"), "recording");
        assert_eq!(complete_base_name("out/archive.tar.gz"), "archive.tar");
        assert_eq!(complete_base_name("noext"), "noext");
        assert_eq!(complete_base_name(""), "");
    }

    // difference: panel-inspector/named-colours-subset-qt-s
    #[test]
    fn colours() {
        assert_eq!(argb_hex(255, 1, 171, 16), "#FF01AB10");
        assert_eq!(parse_argb_hex("#FF01AB10"), Some((255, 1, 171, 16)));
        assert_eq!(parse_argb_hex("#01AB10"), None);
        assert_eq!(parse_qcolor("#f00"), Some((255, 0, 0, 255)));
        assert_eq!(parse_qcolor("#80ff0000"), Some((255, 0, 0, 128)));
        assert_eq!(parse_qcolor("nonsense"), None);
        // The common SVG names, not every name Qt knows.
        assert_eq!(parse_qcolor("orange").map(|c| c.3), Some(255));
        assert_eq!(parse_qcolor("lightgoldenrodyellow"), None);
        assert_eq!(color_name(255, 0, 16), "#ff0010");
    }

    #[test]
    fn right_justified_never_truncates() {
        assert_eq!(right_justified("7", 3), "007");
        assert_eq!(right_justified("1000", 3), "1000");
    }
}

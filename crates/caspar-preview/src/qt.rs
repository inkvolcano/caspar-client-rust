//! Qt behaviour this crate's strings depend on and `qtcompat` does not have
//! yet. Per PORTING.md these live here until the owner of `qtcompat` moves
//! them: `QString::number(x, 'f', n)` with Qt's rounding,
//! `QUrl::toPercentEncoding` and `QSize::scaled(Qt::KeepAspectRatio)`.

/// `QString::number(value, 'f', decimals)` and `arg(value, 0, 'f', decimals)`.
///
/// `qtcompat::fmt_f` formats with Rust's `{:.N}`, which rounds a value lying
/// exactly half way to the even digit; Qt rounds it away from zero. 50.625 is
/// `50.63` in Qt and `50.62` in Rust. Found by this crate's oracle; this
/// version belongs in `qtcompat` and is here until its owner moves it.
pub fn fmt_f(value: f64, decimals: usize) -> String {
    if !value.is_finite() {
        return qtcompat::fmt_f(value, decimals);
    }
    // Rust prints a double's exact decimal expansion when asked for enough
    // digits, which is what shows whether the value is an exact tie.
    let exact = format!("{:.*}", decimals + 400, value.abs());
    let cut = exact.len() - 400;
    let (kept, tail) = exact.split_at(cut);
    let tie = tail.starts_with('5') && tail[1..].bytes().all(|b| b == b'0');
    if !tie {
        return format!("{:.*}", decimals, value);
    }

    // Half way: up, in magnitude.
    let mut digits: Vec<u8> = kept.bytes().collect();
    let mut at = digits.len();
    let mut carry = true;
    while carry && at > 0 {
        at -= 1;
        match digits[at] {
            b'.' => {}
            b'9' => digits[at] = b'0',
            digit => {
                digits[at] = digit + 1;
                carry = false;
            }
        }
    }
    let mut text = String::from_utf8(digits).expect("digits and a point");
    if carry {
        text.insert(0, '1');
    }
    let text = text.strip_suffix('.').unwrap_or(&text).to_string();
    if value < 0.0 {
        format!("-{text}")
    } else {
        text
    }
}

/// `QUrl::toPercentEncoding(text)` with no exclusions: everything but ASCII
/// letters, digits and `-._~` as `%XX` of its UTF-8, in upper case.
pub fn percent_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// `QSize(width, height).scaled(to_width, to_height, Qt::KeepAspectRatio)`,
/// with Qt's integer arithmetic.
pub fn scaled_keep_aspect(width: i32, height: i32, to_width: i32, to_height: i32) -> (i32, i32) {
    if width == 0 || height == 0 {
        return (to_width, to_height);
    }
    let rw = to_height as i64 * width as i64 / height as i64;
    if rw <= to_width as i64 {
        (rw as i32, to_height)
    } else {
        (
            to_width,
            (to_width as i64 * height as i64 / width as i64) as i32,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_exactly_half_way_rounds_away_from_zero() {
        // Each printed by Qt 6.4.
        assert_eq!(fmt_f(50.625, 2), "50.63");
        assert_eq!(fmt_f(0.390625, 5), "0.39063");
        assert_eq!(fmt_f(3.25, 1), "3.3");
        assert_eq!(fmt_f(-100.25, 1), "-100.3");
        assert_eq!(fmt_f(-23.05, 1), "-23.1");
        assert_eq!(fmt_f(-23.04, 1), "-23.0");
        assert_eq!(fmt_f(9.5, 0), "10");
        assert_eq!(fmt_f(0.5, 0), "1");
        assert_eq!(fmt_f(65.0, 2), "65.00");
    }

    #[test]
    fn sizes_scale_as_qsize_does() {
        assert_eq!(scaled_keep_aspect(1920, 1080, 384, 216), (384, 216));
        assert_eq!(scaled_keep_aspect(1080, 1920, 384, 216), (121, 216));
        assert_eq!(scaled_keep_aspect(0, 0, 384, 216), (384, 216));
    }
}

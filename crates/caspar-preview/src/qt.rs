//! Qt behaviour this crate's strings depend on and `qtcompat` does not have
//! yet. Per PORTING.md these live here until the owner of `qtcompat` moves
//! them: `QUrl::toPercentEncoding` and `QSize::scaled(Qt::KeepAspectRatio)`.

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
    fn sizes_scale_as_qsize_does() {
        assert_eq!(scaled_keep_aspect(1920, 1080, 384, 216), (384, 216));
        assert_eq!(scaled_keep_aspect(1080, 1920, 384, 216), (121, 216));
        assert_eq!(scaled_keep_aspect(0, 0, 384, 216), (384, 216));
    }
}

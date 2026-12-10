//! `QSize` arithmetic.

/// `QSize(width, height).scaled(to_width, to_height, Qt::KeepAspectRatio)`,
/// with Qt's 64-bit integer arithmetic. An empty source size gives the target
/// unchanged, as Qt does.
pub fn scaled_keep_aspect(width: i32, height: i32, to_width: i32, to_height: i32) -> (i32, i32) {
    if width == 0 || height == 0 {
        return (to_width, to_height);
    }
    let rw = i64::from(to_height) * i64::from(width) / i64::from(height);
    if rw <= i64::from(to_width) {
        (rw as i32, to_height)
    } else {
        (
            to_width,
            (i64::from(to_width) * i64::from(height) / i64::from(width)) as i32,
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

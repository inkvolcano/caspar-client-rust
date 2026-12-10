//! Scaling a received frame to the size a viewer shows it at, as
//! `QImage::scaled(width, height, Qt::KeepAspectRatio, mode)` does.
//!
//! The output size follows Qt exactly (`QSize::scaled` with
//! `Qt::KeepAspectRatio`, at least 1x1, the frame itself when the size does not
//! change). The pixels are resampled by this module's own filters: nearest
//! pixel for [`TransformationMode::Fast`] and a triangle filter widened to the
//! scale factor (area averaging when shrinking, linear when enlarging) for
//! [`TransformationMode::Smooth`]. Qt's smooth scaler is a different filter, so
//! smooth-scaled pixels can differ by a few levels from the C++ client's; the
//! frames only ever reach the screen.

/// `Qt::TransformationMode`, with Qt's values (the viewer stores it as an int).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum TransformationMode {
    /// `Qt::FastTransformation`: nearest pixel.
    Fast = 0,
    /// `Qt::SmoothTransformation`: filtered (the viewer's default).
    #[default]
    Smooth = 1,
}

impl TransformationMode {
    /// From the int `NdiReceiver::setScalingMode` takes. Qt casts any int; only
    /// 1 (`Qt::SmoothTransformation`) filters, everything else is fast.
    pub fn from_qt(mode: i32) -> Self {
        if mode == 1 {
            TransformationMode::Smooth
        } else {
            TransformationMode::Fast
        }
    }
}

/// `QSize(width, height).scaled(target_width, target_height, Qt::KeepAspectRatio)`.
pub fn keep_aspect_ratio_size(
    width: i32,
    height: i32,
    target_width: i32,
    target_height: i32,
) -> (i32, i32) {
    // QSize::scaled returns the target unchanged when either size is empty or
    // the mode is IgnoreAspectRatio.
    if width == 0 || height == 0 {
        return (target_width, target_height);
    }
    let rw = i64::from(target_height) * i64::from(width) / i64::from(height);
    if rw <= i64::from(target_width) {
        (rw as i32, target_height)
    } else {
        (
            target_width,
            (i64::from(target_width) * i64::from(height) / i64::from(width)) as i32,
        )
    }
}

/// The size `QImage::scaled(target, Qt::KeepAspectRatio)` gives a
/// `width` x `height` image, or `None` where it returns a null image (an
/// empty target).
pub fn scaled_size(
    width: i32,
    height: i32,
    target_width: i32,
    target_height: i32,
) -> Option<(i32, i32)> {
    if target_width <= 0 || target_height <= 0 {
        return None;
    }
    let (w, h) = keep_aspect_ratio_size(width, height, target_width, target_height);
    Some((w.max(1), h.max(1)))
}

/// Scale tightly packed 4-byte pixels (`width * 4` bytes a row) to
/// `new_width` x `new_height`.
pub fn scale_pixels(
    src: &[u8],
    width: usize,
    height: usize,
    new_width: usize,
    new_height: usize,
    mode: TransformationMode,
) -> Vec<u8> {
    assert!(
        src.len() >= width * height * 4,
        "source smaller than its size"
    );
    if new_width == width && new_height == height {
        return src[..width * height * 4].to_vec();
    }
    match mode {
        TransformationMode::Fast => nearest(src, width, height, new_width, new_height),
        TransformationMode::Smooth => smooth(src, width, height, new_width, new_height),
    }
}

/// The separable triangle filter, columns first: each output row is a
/// weighted sum of whole source rows (contiguous, so the compiler vectorises
/// it), then that one row is filtered horizontally. Filtering rows first did
/// the wide pass on every source row and took about five times as long as
/// Qt's smooth scaler on a 1080p frame (docs/performance.md); this order does
/// the wide pass on output rows only.
fn smooth(src: &[u8], width: usize, height: usize, new_width: usize, new_height: usize) -> Vec<u8> {
    let xs = weights(width, new_width);
    let ys = weights(height, new_height);
    let stride = width * 4;
    let mut column = vec![0f32; stride];
    let mut out = vec![0u8; new_width * new_height * 4];
    for (y, taps) in ys.iter().enumerate() {
        column.fill(0.0);
        for &(i, w) in taps {
            let row = &src[i * stride..(i + 1) * stride];
            for (acc, &v) in column.iter_mut().zip(row) {
                *acc += w * f32::from(v);
            }
        }
        let out_row = &mut out[y * new_width * 4..(y + 1) * new_width * 4];
        for (px, taps) in out_row.as_chunks_mut::<4>().0.iter_mut().zip(&xs) {
            let mut acc = [0f32; 4];
            for &(i, w) in taps {
                let p = &column[i * 4..i * 4 + 4];
                for c in 0..4 {
                    acc[c] += w * p[c];
                }
            }
            for c in 0..4 {
                px[c] = acc[c].round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    out
}

fn nearest(
    src: &[u8],
    width: usize,
    height: usize,
    new_width: usize,
    new_height: usize,
) -> Vec<u8> {
    let mut out = vec![0u8; new_width * new_height * 4];
    for y in 0..new_height {
        let sy = ((y * height) + height / 2) / new_height.max(1);
        let sy = sy.min(height - 1);
        for x in 0..new_width {
            let sx = ((x * width) + width / 2) / new_width.max(1);
            let sx = sx.min(width - 1);
            out[(y * new_width + x) * 4..][..4].copy_from_slice(&src[(sy * width + sx) * 4..][..4]);
        }
    }
    out
}

/// For each output index, the source indices and normalised weights of a
/// triangle filter whose radius is the scale factor (at least one pixel).
fn weights(src: usize, dst: usize) -> Vec<Vec<(usize, f32)>> {
    let scale = src as f64 / dst as f64;
    let radius = scale.max(1.0);
    (0..dst)
        .map(|o| {
            let centre = (o as f64 + 0.5) * scale - 0.5;
            let first = (centre - radius).floor().max(0.0) as usize;
            let last = ((centre + radius).ceil() as usize).min(src - 1);
            let mut taps: Vec<(usize, f32)> = (first..=last)
                .filter_map(|i| {
                    let w = 1.0 - ((i as f64 - centre).abs() / radius);
                    (w > 0.0).then_some((i, w as f32))
                })
                .collect();
            if taps.is_empty() {
                taps.push((centre.round().clamp(0.0, (src - 1) as f64) as usize, 1.0));
            }
            let total: f32 = taps.iter().map(|t| t.1).sum();
            for t in &mut taps {
                t.1 /= total;
            }
            taps
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keep_aspect_ratio_follows_qsize_scaled() {
        // 1080p into a 4:3 label: width-bound.
        assert_eq!(keep_aspect_ratio_size(1920, 1080, 640, 480), (640, 360));
        // Into a tall label: height-bound.
        assert_eq!(keep_aspect_ratio_size(1920, 1080, 1000, 200), (355, 200));
        // Integer division truncates, as Qt's qint64 arithmetic does.
        assert_eq!(keep_aspect_ratio_size(720, 576, 333, 1000), (333, 266));
        assert_eq!(keep_aspect_ratio_size(0, 576, 333, 100), (333, 100));
    }

    #[test]
    fn scaled_size_is_at_least_one_pixel_and_null_for_empty_targets() {
        assert_eq!(scaled_size(1920, 1080, 1, 1000), Some((1, 1)));
        assert_eq!(scaled_size(1920, 1080, 0, 100), None);
        assert_eq!(scaled_size(1920, 1080, 100, -1), None);
    }

    #[test]
    fn same_size_returns_the_pixels() {
        let src: Vec<u8> = (0..16).collect();
        assert_eq!(
            scale_pixels(&src, 2, 2, 2, 2, TransformationMode::Smooth),
            src
        );
    }

    #[test]
    fn a_flat_colour_stays_flat_in_both_modes() {
        let src: Vec<u8> = [10u8, 20, 30, 255].repeat(7 * 5);
        for mode in [TransformationMode::Fast, TransformationMode::Smooth] {
            for (w, h) in [(3, 2), (14, 10), (1, 1)] {
                let out = scale_pixels(&src, 7, 5, w, h, mode);
                assert_eq!(out, [10u8, 20, 30, 255].repeat(w * h), "{mode:?} {w}x{h}");
            }
        }
    }

    #[test]
    fn smooth_halving_averages_neighbours() {
        // One row: black, white, black, white -> two mid greys.
        let mut src = Vec::new();
        for v in [0u8, 255, 0, 255] {
            src.extend_from_slice(&[v, v, v, 255]);
        }
        let out = scale_pixels(&src, 4, 1, 2, 1, TransformationMode::Smooth);
        for px in out.chunks(4) {
            assert!((100..=155).contains(&px[0]), "{px:?}");
            assert_eq!(px[3], 255);
        }
        let fast = scale_pixels(&src, 4, 1, 2, 1, TransformationMode::Fast);
        assert!(fast.chunks(4).all(|p| p[0] == 0 || p[0] == 255));
    }

    #[test]
    fn scaling_mode_ints_are_qts() {
        assert_eq!(TransformationMode::from_qt(0), TransformationMode::Fast);
        assert_eq!(TransformationMode::from_qt(1), TransformationMode::Smooth);
        assert_eq!(TransformationMode::default() as i32, 1);
    }
}

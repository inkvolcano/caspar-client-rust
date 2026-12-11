//! How a decoded picture becomes RGB, the way the C++ client's players did it.
//!
//! The Preview panel's pictures came from Qt Multimedia (6.5.3 in the shipped
//! Windows and macOS builds): `QVideoFrame::toImage()` turns a YUV frame into
//! RGB on the GPU, with the colour matrix that `qvideotexturehelper.cpp`'s
//! `colorMatrix()` picks from the frame's own tags. The Live panel's came from
//! libVLC, whose video outputs pick the same way. FFmpeg's own pick for a
//! frame without tags is BT.601 at every size, which made untagged HD material
//! (most server stream pictures in the Live window, many clips) a little too
//! green and too dull in red here. So the matrix is no longer left to FFmpeg:
//! [`ColourMatrix::of`] makes Qt's choice and the filters below name it.
//!
//! Checked against the matrices copied from Qt in `tests/video_drawing.rs`
//! (see docs/visual/video-drawing.md).

/// The YUV to RGB matrix a picture is converted with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColourMatrix {
    /// ITU-R BT.601 (SD).
    Bt601,
    /// ITU-R BT.709 (HD).
    Bt709,
    /// ITU-R BT.2020.
    Bt2020,
}

impl ColourMatrix {
    /// Qt's choice for a frame: its `colorspace` tag as `ffprobe` names it
    /// (`QFFmpegVideoBuffer::colorSpace`), and for a frame without one
    /// (or with one Qt does not know), BT.709 above 576 lines and BT.601 at
    /// 576 and below (`colorMatrix`, "HD video, assume BT709").
    pub fn of(tag: &str, height: u32) -> Self {
        match tag {
            "bt709" => Self::Bt709,
            "bt470bg" | "smpte170m" => Self::Bt601,
            "bt2020nc" | "bt2020c" => Self::Bt2020,
            _ if height > 576 => Self::Bt709,
            _ => Self::Bt601,
        }
    }

    /// The name FFmpeg's `scale` filter takes.
    pub fn ffmpeg_name(self) -> &'static str {
        match self {
            Self::Bt601 => "bt601",
            Self::Bt709 => "bt709",
            Self::Bt2020 => "bt2020",
        }
    }
}

/// Qt's range for a frame: full only when the frame says so (`pc`, which is
/// also what a `yuvj` picture reports); everything else is converted as
/// video range, as Qt's `ColorRange_Unknown` is.
pub fn ffmpeg_range(tag: &str) -> &'static str {
    if tag == "pc" {
        "pc"
    } else {
        "tv"
    }
}

/// Qt's full-range matrices for BT.601 and BT.2020 are not the standard ones
/// (`qvideotexturehelper.cpp`, unchanged from 6.5.3 to Qt's development
/// branch of December 2026): BT.601 puts 1.772 on red and 1.42 on blue where
/// the standard has them the other way round (1.402 red, 1.772 blue) and its
/// green weights are -0.1646/-0.57135 for -0.344/-0.714; BT.2020's green is
/// -0.2801/-0.91666 for -0.1646/-0.5714. So the C++ client shows a full-range
/// picture of either kind (every MJPEG or `yuvj` clip) with reds too strong
/// and blues too weak. Its video-range matrices are the standard ones.
///
/// FFmpeg converts correctly; Qt's colours are the correct ones put through
/// this 3x3 mix (Qt's matrix after the standard inverse; no offsets, because
/// both centre the colour difference at the same place). `None` where Qt is
/// standard. Row-major, rows red, green, blue.
pub fn qt_full_range_mix(matrix: ColourMatrix) -> Option<[[f64; 3]; 3]> {
    // Qt's rows for (Y, Cb, Cr), the 0.5 offsets left out.
    let qt: [[f64; 3]; 3] = match matrix {
        ColourMatrix::Bt709 => return None,
        ColourMatrix::Bt601 => [
            [1.0, 0.0, 1.772],
            [1.0, -0.1646, -0.57135],
            [1.0, 1.42, 0.0],
        ],
        ColourMatrix::Bt2020 => [
            [1.0, 0.0, 1.4746],
            [1.0, -0.2801, -0.91666],
            [1.0, 1.8814, 0.0],
        ],
    };
    let (kr, kb) = match matrix {
        ColourMatrix::Bt2020 => (0.2627, 0.0593),
        _ => (0.299, 0.114),
    };
    let kg = 1.0 - kr - kb;
    // RGB to (Y, Cb, Cr), the standard way.
    let forward = [
        [kr, kg, kb],
        [-kr / (2.0 * (1.0 - kb)), -kg / (2.0 * (1.0 - kb)), 0.5],
        [0.5, -kg / (2.0 * (1.0 - kr)), -kb / (2.0 * (1.0 - kr))],
    ];
    let mut mix = [[0.0; 3]; 3];
    for (row, out) in mix.iter_mut().enumerate() {
        for (column, cell) in out.iter_mut().enumerate() {
            *cell = (0..3).map(|k| qt[row][k] * forward[k][column]).sum();
        }
    }
    Some(mix)
}

/// [`qt_full_range_mix`] as FFmpeg's `colorchannelmixer`.
fn mixer(mix: [[f64; 3]; 3]) -> String {
    let names = [["rr", "rg", "rb"], ["gr", "gg", "gb"], ["br", "bg", "bb"]];
    let mut parts = Vec::new();
    for (row, cells) in mix.iter().enumerate() {
        for (column, value) in cells.iter().enumerate() {
            parts.push(format!("{}={value:.6}", names[row][column]));
        }
    }
    format!("colorchannelmixer={}", parts.join(":"))
}

/// Whether a picture is RGB rather than YUV, from what `ffprobe` says: its
/// `color_space` (`gbr` for every RGB codec FFmpeg tags) or its pixel format.
pub fn is_rgb(pix_fmt: &str, color_space: &str) -> bool {
    const RGB: &[&str] = &[
        "rgb", "bgr", "argb", "abgr", "gbr", "0rgb", "0bgr", "pal8", "x2rgb", "x2bgr",
    ];
    color_space == "gbr" || RGB.iter().any(|prefix| pix_fmt.starts_with(prefix))
}

/// A previewed clip is decoded no wider than this. The panel is a few hundred
/// pixels wide; a UHD ProRes frame through a pipe at full size would be 33 MB
/// a picture for nothing.
pub const PREVIEW_MAX_WIDTH: u32 = 960;

/// The Preview panel's filter: at most [`PREVIEW_MAX_WIDTH`] wide (height to
/// match, even, never scaled up), converted to RGBA with Qt's matrix and
/// range in the same step. The pixel aspect ratio is not applied, as Qt
/// does not: `toImage()` is the coded size and `PreviewContentWidget` fits
/// that, so anamorphic SD shows at 5:4 in both.
///
/// A full-range BT.601 or BT.2020 picture also gets Qt's colours
/// ([`qt_full_range_mix`]).
///
/// `None` for an RGB picture (PNG, QuickTime Animation, FFV1 RGB): Qt draws
/// it with no YUV matrix at all, so it is only scaled.
pub fn clip_filter(matrix: Option<ColourMatrix>, range: &str) -> String {
    let Some(matrix) = matrix else {
        return format!("scale='min({PREVIEW_MAX_WIDTH},iw)':-2:flags=bilinear,format=rgba");
    };
    let mut filter = format!(
        "scale='min({PREVIEW_MAX_WIDTH},iw)':-2:flags=bilinear:in_color_matrix={}:in_range={range},format=rgba",
        matrix.ffmpeg_name()
    );
    if range == "pc" {
        if let Some(mix) = qt_full_range_mix(matrix) {
            filter.push(',');
            filter.push_str(&mixer(mix));
        }
    }
    filter
}

/// The Live panel's filter. libVLC ran with `--deinterlace=-1
/// --deinterlace-mode=yadif`: only frames flagged interlaced, one picture per
/// frame. It also drew the picture at its display aspect ratio, so non-square
/// pixels (a PAL or NTSC channel's stream in the Live window) are made square
/// here, by making the picture narrower or shorter, never bigger: the window
/// converts and uploads every picture, and libVLC applied the aspect only when
/// drawing. The server writes video range (`AVCOL_RANGE_MPEG` in its
/// stream consumer) and no colour tag reaches the stream, so the matrix
/// follows the height as libVLC's did.
pub fn stream_filter(matrix: ColourMatrix) -> String {
    format!(
        "yadif=deint=interlaced,scale='if(gt(sar,1),iw,trunc(iw*sar/2)*2)':'if(gt(sar,1),trunc(ih/sar/2)*2,ih)':flags=bilinear:in_color_matrix={}:in_range=tv,setsar=1,format=rgba",
        matrix.ffmpeg_name()
    )
}

/// The stream's matrix before its first picture says how tall it is: the
/// height asked of the server when the panel asked for one (the compact
/// stream), otherwise an HD guess. Every built-in stream in the Live window
/// is taller than 576 lines (`scale=1280:-2`).
pub fn stream_matrix_guess(height_hint: u32) -> ColourMatrix {
    ColourMatrix::of("", if height_hint > 0 { height_hint } else { 720 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_matrix_follows_the_tag_and_otherwise_the_height_as_qt_does() {
        assert_eq!(ColourMatrix::of("bt709", 576), ColourMatrix::Bt709);
        assert_eq!(ColourMatrix::of("smpte170m", 1080), ColourMatrix::Bt601);
        assert_eq!(ColourMatrix::of("bt470bg", 1080), ColourMatrix::Bt601);
        assert_eq!(ColourMatrix::of("bt2020nc", 2160), ColourMatrix::Bt2020);
        assert_eq!(ColourMatrix::of("", 1080), ColourMatrix::Bt709);
        assert_eq!(ColourMatrix::of("unknown", 577), ColourMatrix::Bt709);
        assert_eq!(ColourMatrix::of("", 576), ColourMatrix::Bt601);
        assert_eq!(ColourMatrix::of("fcc", 162), ColourMatrix::Bt601);
    }

    #[test]
    fn qts_full_range_bt601_is_matched_and_its_other_matrices_need_nothing() {
        assert_eq!(qt_full_range_mix(ColourMatrix::Bt709), None);
        let mix = qt_full_range_mix(ColourMatrix::Bt601).unwrap();
        // Grey stays grey: every row adds up to one.
        for row in mix {
            assert!((row.iter().sum::<f64>() - 1.0).abs() < 1e-3, "{row:?}");
        }
        // Red 18 % stronger, blue 18 % weaker: the C++ client's preview of
        // a full-range picture.
        assert!(mix[0][0] > 1.18 && mix[2][2] < 0.83, "{mix:?}");
        assert!(clip_filter(Some(ColourMatrix::Bt601), "pc").contains(",colorchannelmixer=rr="));
        assert!(!clip_filter(Some(ColourMatrix::Bt601), "tv").contains("colorchannelmixer"));
        assert!(!clip_filter(Some(ColourMatrix::Bt709), "pc").contains("colorchannelmixer"));
        // An RGB picture (PNG: `rgba(pc, gbr)`) has no matrix and no mix.
        assert!(!clip_filter(None, "pc").contains("colorchannelmixer"));
        assert!(!clip_filter(None, "pc").contains("in_color_matrix"));
    }

    #[test]
    fn rgb_pictures_are_told_from_yuv_ones() {
        assert!(is_rgb("rgba", "gbr"));
        assert!(is_rgb("rgb24", ""));
        assert!(is_rgb("argb", ""));
        assert!(is_rgb("gbrp10le", "gbr"));
        assert!(!is_rgb("yuv420p", "bt709"));
        assert!(!is_rgb("yuvj420p", ""));
        assert!(!is_rgb("yuva444p10le", ""));
    }

    #[test]
    fn only_a_full_range_tag_is_full_range() {
        assert_eq!(ffmpeg_range("pc"), "pc");
        assert_eq!(ffmpeg_range("tv"), "tv");
        assert_eq!(ffmpeg_range(""), "tv");
        assert_eq!(ffmpeg_range("unknown"), "tv");
    }

    // difference: preview/live-matrix-follows-height
    #[test]
    fn the_compact_stream_is_sd_and_the_window_stream_hd() {
        assert_eq!(stream_matrix_guess(162), ColourMatrix::Bt601);
        assert_eq!(stream_matrix_guess(0), ColourMatrix::Bt709);
    }

    // difference: preview/clips-decoded-most-960-pixels-wide
    #[test]
    fn clips_are_scaled_down_to_960_wide_at_most() {
        assert_eq!(PREVIEW_MAX_WIDTH, 960);
        assert_eq!(
            clip_filter(Some(ColourMatrix::Bt709), "tv"),
            "scale='min(960,iw)':-2:flags=bilinear:in_color_matrix=bt709:in_range=tv,format=rgba"
        );
    }
}

//! `Common/ClipWindow.h`: where a playing clip is inside the part of the file
//! it plays (upstream #272).
//!
//! What CasparCG Server sends for a clip on a layer, measured on 2.5 in build
//! 321 with `PLAY 1-10 "clip" SEEK 100 LENGTH 250` on a 25 fps channel:
//!
//! - `file/time  [8.2, 32.12]`: seconds since the start of the FILE, and the
//!   file's length
//! - `file/clip  [4.0, 10.0]`: the in point, and the LENGTH that plays - not an
//!   out point
//!
//! Without SEEK or LENGTH, `file/clip` is `[0, the file's length]`.
//!
//! Until 321 the row counted down from the file's length and treated the
//! length as an out point, so a clip with Seek and Length showed the wrong time
//! left and the end-of-clip autoplay fired early.

/// The part of a file a clip plays (its in and out points) and how far into it playback is.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Window {
    /// Seconds into the file where playback started.
    pub r#in: f64,
    /// Seconds into the file where it stops.
    pub out: f64,
    /// `out - in`.
    pub length: f64,
    /// Played so far.
    pub elapsed: f64,
    /// Left to play, never below zero.
    pub remaining: f64,
}

/// `time` and `file_length` from `file/time`; `clip_in` and `clip_length` from
/// `file/clip`. A missing or zero clip length falls back to the rest of the
/// file.
pub fn from(time: f64, file_length: f64, clip_in: f64, clip_length: f64) -> Window {
    let r#in = if clip_in > 0.0 { clip_in } else { 0.0 };
    let length = if clip_length > 0.0 {
        clip_length
    } else if file_length > r#in {
        file_length - r#in
    } else {
        0.0
    };
    let out = r#in + length;
    Window {
        r#in,
        out,
        length,
        elapsed: if time > r#in { time - r#in } else { 0.0 },
        remaining: if out > time { out - time } else { 0.0 },
    }
}

#[cfg(test)]
mod tests;

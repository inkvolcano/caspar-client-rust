//! `Common/MediaInfoSummary.h`: one line about a media file for the
//! Inspector (codec, resolution, frame rate, scan, alpha, audio and length)
//! from what the server's media scanner found:
//!
//! ```text
//! H.264 1920x1080 25p · AAC stereo 48 kHz · 2:35
//! PNG 1920x1080 · alpha
//! ```
//!
//! The scanner answers `GET /media/info/<name>` with the ffprobe details it
//! keeps for every file (the client reads no file itself). Each stream carries
//! a codec object (long_name, sometimes name), width and height, pix_fmt,
//! duration and nb_frames, channels and sample_rate; the file carries
//! field_order and a format with its duration. There is no frame rate as such,
//! so it is frames over duration.

use crate::qt_json::{self, Json, JsonObject as Object, JsonValue};
use qtcompat::string::trimmed;

/// ffprobe writes numbers as strings in some fields and as numbers in others.
fn number(value: Option<&Json>) -> f64 {
    match value {
        Some(Json::String(text)) => qtcompat::to_double(text).unwrap_or(0.0),
        other => other.double(),
    }
}

fn object(value: Option<&Json>) -> Option<&Object> {
    value.object()
}

/// "H.264 / AVC / MPEG-4 AVC / MPEG-4 part 10" -> "H.264";
/// "PNG (Portable Network Graphics) image" -> "PNG"; "Motion JPEG" -> "JPEG"
/// for a still; "PCM signed 24-bit little-endian" -> "PCM 24-bit".
fn codec_name(stream: &Object, still: bool) -> String {
    let codec = object(stream.get("codec"));
    let mut name = codec.and_then(|c| c.get("long_name")).str();
    if name.is_empty() {
        name = stream.get("codec_long_name").str();
    }

    if name.is_empty() {
        let fallback = stream.get("codec_name").str();
        let short = codec.and_then(|c| c.get("name")).str_or(fallback);
        return short.to_uppercase();
    }

    if name.starts_with("PCM") {
        return match first_bits(name) {
            Some(bits) => format!("PCM {bits}-bit"),
            None => "PCM".to_string(),
        };
    }

    let mut name = name.split(" / ").next().unwrap_or("");
    if let Some(bracket) = name.find(" (") {
        if bracket > 0 {
            name = &name[..bracket];
        }
    }
    if let Some(stripped) = name.strip_suffix(" image") {
        name = stripped;
    }
    if still && name == "Motion JPEG" {
        name = "JPEG";
    }
    trimmed(name).to_string()
}

/// The first `(\d+)-bit` in the text: the digits before the first "-bit"
/// that has any.
fn first_bits(text: &str) -> Option<&str> {
    let bytes = text.as_bytes();
    let mut from = 0;
    while let Some(at) = text[from..].find("-bit") {
        let end = from + at;
        let mut start = end;
        while start > 0 && bytes[start - 1].is_ascii_digit() {
            start -= 1;
        }
        if start < end {
            return Some(&text[start..end]);
        }
        from = end + 1;
    }
    None
}

/// A frame rate as shown: a common rate exactly, others to two decimals.
pub fn rate_text(fps: f64) -> String {
    const COMMON: [f64; 12] = [
        23.976, 24.0, 25.0, 29.97, 30.0, 48.0, 50.0, 59.94, 60.0, 100.0, 119.88, 120.0,
    ];
    for rate in COMMON {
        if (fps - rate).abs() < 0.02 {
            return crate::qt_extra::fmt_g(rate);
        }
    }
    // QString::number(fps, 'f', 2).remove(QRegularExpression("\\.?0+$"))
    let text = crate::qt_extra::fmt_f(fps, 2);
    if text.ends_with('0') {
        let stripped = text.trim_end_matches('0');
        return stripped.strip_suffix('.').unwrap_or(stripped).to_string();
    }
    text
}

/// `^(yuva|gbrap|rgba|argb|bgra|abgr|ya\d)`
pub fn has_alpha(pixel_format: &str) -> bool {
    ["yuva", "gbrap", "rgba", "argb", "bgra", "abgr"]
        .iter()
        .any(|p| pixel_format.starts_with(p))
        || pixel_format
            .strip_prefix("ya")
            .and_then(|rest| rest.chars().next())
            .is_some_and(|c| c.is_ascii_digit())
}

/// A length in seconds as `h:mm:ss`, or `m:ss` under an hour.
pub fn length_text(seconds: f64) -> String {
    // qRound64, then never below zero.
    let total = (seconds.round() as i64).max(0);
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// The summary line, or empty when the answer holds no stream to describe.
fn summarize_object(info: &Object, still: bool) -> String {
    let streams = info.get("streams").array().unwrap_or(&[]);
    let no_object = Object::new();

    let mut video: Option<&Object> = None;
    let mut audio: Vec<&Object> = Vec::new();
    for value in streams {
        let stream = value.object().unwrap_or(&no_object);
        let fallback = stream.get("codec_type").str();
        let kind = object(stream.get("codec"))
            .and_then(|c| c.get("type"))
            .str_or(fallback);
        if kind == "video" && video.is_none_or(|v| v.is_empty()) {
            video = Some(stream);
        } else if kind == "audio" {
            audio.push(stream);
        }
    }

    let mut parts: Vec<String> = Vec::new();

    if let Some(video) = video.filter(|v| !v.is_empty()) {
        let mut line = codec_name(video, still);

        let width = number(video.get("width")) as i32;
        let height = number(video.get("height")) as i32;
        if width > 0 && height > 0 {
            line += &format!(" {width}x{height}");
        }

        if !still {
            let frames = number(video.get("nb_frames"));
            let mut duration = number(video.get("duration"));
            if duration <= 0.0 {
                duration = number(object(info.get("format")).and_then(|f| f.get("duration")));
            }
            if frames > 1.0 && duration > 0.0 {
                let fps = frames / duration;
                let order = info.get("field_order").str();
                if order == "tff" || order == "bff" {
                    // Fields a second: 1080 50i.
                    line += &format!(" {}i", rate_text(fps * 2.0));
                } else if order == "progressive" {
                    line += &format!(" {}p", rate_text(fps));
                } else {
                    line += &format!(" {} fps", rate_text(fps));
                }
            }
        }

        parts.push(trimmed(&line).to_string());

        if has_alpha(video.get("pix_fmt").str()) {
            parts.push("alpha".to_string());
        }
    }

    if let (Some(first), false) = (audio.first(), still) {
        let mut line = codec_name(first, false);

        let channels = number(first.get("channels")) as i32;
        if channels == 1 {
            line += " mono";
        } else if channels == 2 {
            line += " stereo";
        } else if channels > 2 {
            line += &format!(" {channels} ch");
        }

        let rate = number(first.get("sample_rate"));
        if rate > 0.0 {
            line += &format!(" {} kHz", rate_text(rate / 1000.0));
        }

        if audio.len() > 1 {
            line += &format!(" +{} more", audio.len() - 1);
        }

        parts.push(line);
    }

    if !still && !parts.is_empty() {
        let duration = number(object(info.get("format")).and_then(|f| f.get("duration")));
        if duration > 0.0 {
            parts.push(length_text(duration));
        }
    }

    parts.join(" \u{b7} ")
}

/// The summary from the scanner's answer as it arrived.
pub fn summarize(json: &[u8], still: bool) -> String {
    match qt_json::parse(json) {
        Ok(Json::Object(info)) => summarize_object(&info, still),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests;

//! `src/Common/MediaInfoSummary.h`: one line about a media file for the
//! Inspector, from what the server's media scanner found.

use regex::Regex;
use serde_json::{Map, Value};
use std::sync::OnceLock;

type Object = Map<String, Value>;

fn obj(v: Option<&Value>) -> Object {
    v.and_then(Value::as_object).cloned().unwrap_or_default()
}

fn string(v: Option<&Value>) -> String {
    v.and_then(Value::as_str).unwrap_or("").to_string()
}

/// ffprobe writes numbers as strings in some fields and as numbers in others.
pub fn number(value: Option<&Value>) -> f64 {
    match value {
        Some(Value::String(s)) => qtcompat::to_double(s).unwrap_or(0.0),
        Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0),
        _ => 0.0,
    }
}

pub fn codec_name(stream: &Object, still: bool) -> String {
    let codec = obj(stream.get("codec"));
    let mut name = string(codec.get("long_name"));
    if name.is_empty() {
        name = string(stream.get("codec_long_name"));
    }
    if name.is_empty() {
        let short = match codec.get("name") {
            Some(Value::String(s)) => s.clone(),
            _ => string(stream.get("codec_name")),
        };
        return short.to_uppercase();
    }
    if name.starts_with("PCM") {
        static BITS: OnceLock<Regex> = OnceLock::new();
        let bits = BITS.get_or_init(|| Regex::new(r"(\d+)-bit").unwrap());
        return match bits.captures(&name) {
            Some(c) => format!("PCM {}-bit", &c[1]),
            None => "PCM".to_string(),
        };
    }
    name = name.split(" / ").next().unwrap_or("").to_string();
    if let Some(bracket) = name.find(" (") {
        if bracket > 0 {
            name.truncate(bracket);
        }
    }
    if let Some(stripped) = name.strip_suffix(" image") {
        name = stripped.to_string();
    }
    if still && name == "Motion JPEG" {
        name = "JPEG".to_string();
    }
    super::qt::trimmed(&name).to_string()
}

pub fn rate_text(fps: f64) -> String {
    const COMMON: [f64; 12] = [
        23.976, 24.0, 25.0, 29.97, 30.0, 48.0, 50.0, 59.94, 60.0, 100.0, 119.88, 120.0,
    ];
    for rate in COMMON {
        if (fps - rate).abs() < 0.02 {
            return qtcompat::fmt_g(rate);
        }
    }
    static ZEROS: OnceLock<Regex> = OnceLock::new();
    let zeros = ZEROS.get_or_init(|| Regex::new(r"\.?0+$").unwrap());
    zeros.replace_all(&qtcompat::fmt_f(fps, 2), "").into_owned()
}

pub fn has_alpha(pixel_format: &str) -> bool {
    static ALPHA: OnceLock<Regex> = OnceLock::new();
    ALPHA
        .get_or_init(|| Regex::new(r"^(yuva|gbrap|rgba|argb|bgra|abgr|ya\d)").unwrap())
        .is_match(pixel_format)
}

/// `qRound64`, then h:mm:ss or m:ss.
pub fn length_text(seconds: f64) -> String {
    let rounded = if seconds >= 0.0 {
        (seconds + 0.5).floor()
    } else {
        (seconds - 0.5).ceil()
    };
    let total = (rounded as i64).max(0);
    let (h, m, s) = (total / 3600, (total % 3600) / 60, total % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// The summary line, or empty when the answer holds no stream to describe.
pub fn summarize_object(info: &Object, still: bool) -> String {
    let streams = info
        .get("streams")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut video: Option<Object> = None;
    let mut audio: Vec<Object> = Vec::new();
    for value in &streams {
        let stream = value.as_object().cloned().unwrap_or_default();
        let codec = obj(stream.get("codec"));
        let kind = match codec.get("type") {
            Some(Value::String(s)) => s.clone(),
            _ => string(stream.get("codec_type")),
        };
        if kind == "video" && video.as_ref().is_none_or(|v| v.is_empty()) {
            video = Some(stream);
        } else if kind == "audio" {
            audio.push(stream);
        }
    }
    let format = obj(info.get("format"));
    let mut parts: Vec<String> = Vec::new();
    if let Some(video) = video.filter(|v| !v.is_empty()) {
        let mut line = codec_name(&video, still);
        let width = number(video.get("width")) as i32;
        let height = number(video.get("height")) as i32;
        if width > 0 && height > 0 {
            line += &format!(" {width}x{height}");
        }
        if !still {
            let frames = number(video.get("nb_frames"));
            let mut duration = number(video.get("duration"));
            if duration <= 0.0 {
                duration = number(format.get("duration"));
            }
            if frames > 1.0 && duration > 0.0 {
                let fps = frames / duration;
                let order = string(info.get("field_order"));
                if order == "tff" || order == "bff" {
                    line += &format!(" {}i", rate_text(fps * 2.0));
                } else if order == "progressive" {
                    line += &format!(" {}p", rate_text(fps));
                } else {
                    line += &format!(" {} fps", rate_text(fps));
                }
            }
        }
        parts.push(super::qt::trimmed(&line).to_string());
        if has_alpha(&string(video.get("pix_fmt"))) {
            parts.push("alpha".to_string());
        }
    }
    if !audio.is_empty() && !still {
        let first = &audio[0];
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
        let duration = number(format.get("duration"));
        if duration > 0.0 {
            parts.push(length_text(duration));
        }
    }
    parts.join(" \u{b7} ")
}

pub fn summarize(json: &[u8], still: bool) -> String {
    match serde_json::from_slice::<Value>(json) {
        Ok(Value::Object(o)) => summarize_object(&o, still),
        _ => String::new(),
    }
}

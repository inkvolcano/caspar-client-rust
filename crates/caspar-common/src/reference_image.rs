//! `Common/ReferenceImage.h`: a reference image on a rundown item - a picture
//! of what the item puts on air, so an operator can tell lower thirds apart by
//! hovering instead of by name.
//!
//! Kept inside the rundown file, added from the Inspector or by dropping an
//! image file on a row, shown when hovering the row, with a small icon on rows
//! that have one. Stored as a data URI (`data:image/jpeg;base64,...`) so the
//! rundown carries it to any machine and a tooltip can show it as it is.
//! Scaled to fit 480 x 480 - enough to recognise a graphic, about 30-60 KB a
//! picture - and kept as JPEG, or PNG when the picture has transparency, which
//! JPEG would fill in.
//!
//! Qt's image codecs are replaced by the `image` crate. A picture this client
//! stores is the same size and format as one the C++ client stores, but its
//! encoded bytes are those of a different encoder (see *Deliberate
//! differences* in PORTING.md). Pictures either client stored read in both.

use std::io::Cursor;

use base64::Engine;
use image::{DynamicImage, ImageFormat, ImageReader};

use qtcompat::string::trimmed;

/// Maximum side.
pub const MAX_SIDE: u32 = 480;

/// Every hover shows its picture in the same frame. 16:9, so a full-frame
/// grab fills it exactly; anything else is fitted inside it without
/// distortion, and a small picture is enlarged to fit like the rest.
pub const HOVER_WIDTH: i32 = 384;
/// Hover height.
pub const HOVER_HEIGHT: i32 = 216;

/// JPEG quality the original saves with.
const JPEG_QUALITY: u8 = 85;

/// File suffixes a reference image may have, lower case.
pub fn file_suffixes() -> &'static [&'static str] {
    &["png", "jpg", "jpeg", "bmp", "gif"]
}

/// `QFileInfo(path).suffix()`: what follows the last dot of the file name
/// (Qt 6.4 counts a leading dot too: `.png` has the suffix `png`). Both
/// separators are honoured, as on Windows.
fn suffix(path: &str) -> &str {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    match name.rfind('.') {
        None => "",
        Some(dot) => &name[dot + 1..],
    }
}

/// Whether `path` names an image file.
pub fn is_image_file(path: &str) -> bool {
    file_suffixes().contains(&suffix(path).to_lowercase().as_str())
}

/// `QSize(width, height).scaled(boxWidth, boxHeight, Qt::KeepAspectRatio)`,
/// in Qt's integer arithmetic.
pub fn fit(width: i64, height: i64, box_width: i64, box_height: i64) -> (i64, i64) {
    if width == 0 || height == 0 {
        return (box_width, box_height);
    }
    let rw = box_height * width / height;
    if rw <= box_width {
        (rw, box_height)
    } else {
        (box_width, box_width * height / width)
    }
}

/// The image as it is stored: scaled to fit [`MAX_SIDE`], as a data URI.
/// Empty for an empty image or one that could not be written.
pub fn encode(source: &DynamicImage) -> String {
    if source.width() == 0 || source.height() == 0 {
        return String::new();
    }

    let scaled;
    let image = if source.width() > MAX_SIDE || source.height() > MAX_SIDE {
        let (w, h) = fit(
            source.width() as i64,
            source.height() as i64,
            MAX_SIDE as i64,
            MAX_SIDE as i64,
        );
        scaled = source.resize_exact(
            w.max(1) as u32,
            h.max(1) as u32,
            image::imageops::FilterType::Triangle,
        );
        &scaled
    } else {
        source
    };

    let alpha = image.color().has_alpha();
    let mut bytes: Vec<u8> = Vec::new();
    let written = if alpha {
        image
            .to_rgba8()
            .write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)
            .is_ok()
    } else {
        let rgb = image.to_rgb8();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, JPEG_QUALITY)
            .encode_image(&rgb)
            .is_ok()
    };
    if !written {
        return String::new();
    }

    format!(
        "data:image/{};base64,{}",
        if alpha { "png" } else { "jpeg" },
        base64::engine::general_purpose::STANDARD.encode(&bytes)
    )
}

/// Builds it from file.
pub fn from_file(path: &str) -> String {
    match ImageReader::open(path)
        .ok()
        .and_then(|r| r.with_guessed_format().ok())
        .and_then(|r| r.decode().ok())
    {
        Some(image) => encode(&image),
        None => String::new(),
    }
}

/// `QByteArray::fromBase64`: characters outside the alphabet are skipped,
/// padding is optional.
fn from_base64(text: &str) -> Vec<u8> {
    let clean: String = text
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '+' || *c == '/')
        .collect();
    let engine = base64::engine::GeneralPurpose::new(
        &base64::alphabet::STANDARD,
        base64::engine::GeneralPurposeConfig::new()
            .with_decode_allow_trailing_bits(true)
            .with_decode_padding_mode(base64::engine::DecodePaddingMode::Indifferent),
    );
    // A lone sixth bit group carries no whole byte; Qt drops it.
    let usable = if clean.len() % 4 == 1 {
        &clean[..clean.len() - 1]
    } else {
        &clean[..]
    };
    engine.decode(usable).unwrap_or_default()
}

fn payload(data_uri: &str) -> Option<Vec<u8>> {
    let comma = data_uri.find(',')?;
    if !data_uri.starts_with("data:image/") {
        return None;
    }
    Some(from_base64(&data_uri[comma + 1..]))
}

/// Back to a picture, for the Inspector's preview.
pub fn decode(data_uri: &str) -> Option<DynamicImage> {
    let bytes = payload(data_uri)?;
    image::load_from_memory(&bytes).ok()
}

/// The size a picture of this size is shown at: fitted into the hover frame.
pub fn hover_size(picture: Option<(i32, i32)>) -> (i32, i32) {
    match picture {
        Some((w, h)) if w > 0 && h > 0 => {
            let (w, h) = fit(w as i64, h as i64, HOVER_WIDTH as i64, HOVER_HEIGHT as i64);
            (w as i32, h as i32)
        }
        _ => (HOVER_WIDTH, HOVER_HEIGHT),
    }
}

/// The stored picture's size, read from its header only.
pub fn picture_size(data_uri: &str) -> Option<(i32, i32)> {
    let bytes = payload(data_uri)?;
    let (w, h) = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?
        .into_dimensions()
        .ok()?;
    Some((w as i32, h as i32))
}

/// What the hover shows: the picture, fitted into the hover frame.
pub fn tooltip_html(data_uri: &str) -> String {
    if !data_uri.starts_with("data:image/") {
        return String::new();
    }
    let (w, h) = hover_size(picture_size(data_uri));
    format!("<img src=\"{data_uri}\" width=\"{w}\" height=\"{h}\"/>")
}

/// `QString::toHtmlEscaped()`.
pub fn html_escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            other => out.push(other),
        }
    }
    out
}

/// What hovering a row shows (build 299): its picture, then its operator note
/// beneath it - either alone when the other is not there, nothing when neither
/// is. The note is plain text: escaped, its line breaks kept.
pub fn hover_html(data_uri: &str, note: &str) -> String {
    let picture = tooltip_html(data_uri);
    let text = trimmed(note);
    if text.is_empty() {
        return picture;
    }
    let escaped = html_escaped(text).replace('\n', "<br/>");
    let paragraph =
        format!("<p style=\"margin-top: 6px; max-width: 384px;\"><b>Note:</b> {escaped}</p>");
    picture + &paragraph
}

/// The small mark on a key or a row that has something to hover (build 309):
/// a framed picture, a pencil, both, or nothing.
pub fn mark_glyphs(data_uri: &str, note: &str) -> String {
    let mut glyphs = String::new();
    if data_uri.starts_with("data:image/") {
        glyphs.push('\u{1F5BC}');
    }
    if !trimmed(note).is_empty() {
        glyphs.push('\u{270E}');
    }
    glyphs
}

/// A hover that already had something to say ("Drag to reorder") keeps it,
/// beneath the picture and the note.
pub fn hover_with_hint(data_uri: &str, note: &str, hint: &str) -> String {
    let hover = hover_html(data_uri, note);
    if hover.is_empty() {
        return hint.to_string();
    }
    if hint.is_empty() {
        return hover;
    }
    format!(
        "{hover}<p style=\"margin-top: 6px; color: #9aa0a6;\">{}</p>",
        html_escaped(hint)
    )
}

#[cfg(test)]
mod tests;

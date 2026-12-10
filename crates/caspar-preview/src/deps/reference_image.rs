//! `Common/ReferenceImage.h`, the part a reference capture needs: a picture as
//! it is stored on a rundown item.
//!
//! Stands in for `caspar_common::reference_image` (wave-1 item 2), which also
//! owns the hover and tooltip markup.
//!
//! Stored as a data URI so the rundown carries it to any machine. Scaled to fit
//! 480 x 480 and kept as JPEG, or PNG when the picture has transparency, which
//! JPEG would fill in.
//!
//! The bytes are not Qt's bytes: a different JPEG encoder writes a different
//! file for the same picture. What is kept is everything a reader depends on -
//! the `data:image/jpeg;base64,` or `data:image/png;base64,` form, the size the
//! picture is scaled to, quality 85.

use crate::qt;
use base64::Engine;
use image::{DynamicImage, ImageFormat};

pub const MAX_SIDE: u32 = 480;
pub const HOVER_WIDTH: i32 = 384;
pub const HOVER_HEIGHT: i32 = 216;

/// The image as it is stored: scaled to fit `MAX_SIDE`, as a data URI. Empty
/// for an image that could not be encoded.
pub fn encode(source: &DynamicImage) -> String {
    if source.width() == 0 || source.height() == 0 {
        return String::new();
    }

    let mut image = source.clone();
    if image.width() > MAX_SIDE || image.height() > MAX_SIDE {
        let (w, h) = qt::scaled_keep_aspect(
            image.width() as i32,
            image.height() as i32,
            MAX_SIDE as i32,
            MAX_SIDE as i32,
        );
        image = image.resize_exact(
            w.max(1) as u32,
            h.max(1) as u32,
            image::imageops::FilterType::Triangle,
        );
    }

    let alpha = image.color().has_alpha();
    let mut bytes: Vec<u8> = Vec::new();
    let written = if alpha {
        image
            .write_to(&mut std::io::Cursor::new(&mut bytes), ImageFormat::Png)
            .is_ok()
    } else {
        let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 85);
        image.to_rgb8().write_with_encoder(encoder).is_ok()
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

/// Back to a picture.
pub fn decode(data_uri: &str) -> Option<DynamicImage> {
    let comma = data_uri.find(',')?;
    if !data_uri.starts_with("data:image/") {
        return None;
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data_uri[comma + 1..].trim())
        .ok()?;
    image::load_from_memory(&bytes).ok()
}

/// The size a picture of this size is shown at: fitted into the hover frame.
pub fn hover_size(width: i32, height: i32) -> (i32, i32) {
    if width <= 0 || height <= 0 {
        return (HOVER_WIDTH, HOVER_HEIGHT);
    }
    qt::scaled_keep_aspect(width, height, HOVER_WIDTH, HOVER_HEIGHT)
}

#[cfg(test)]
mod tests {
    //! The encode and decode checks of `tools/test-referenceimage.cpp`.
    use super::*;

    #[test]
    fn a_picture_is_stored_scaled_and_reads_back() {
        let opaque = DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
            1920,
            1080,
            image::Rgb([200, 30, 30]),
        ));
        let stored = encode(&opaque);
        assert!(
            stored.starts_with("data:image/jpeg;base64,"),
            "an opaque picture is kept as JPEG"
        );
        let back = decode(&stored).expect("it reads back");
        assert_eq!(
            (back.width(), back.height()),
            (480, 270),
            "scaled to fit 480 x 480, keeping its shape"
        );

        let clear = DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
            100,
            50,
            image::Rgba([0, 0, 0, 0]),
        ));
        let stored = encode(&clear);
        assert!(
            stored.starts_with("data:image/png;base64,"),
            "a picture with transparency is kept as PNG"
        );
        let back = decode(&stored).expect("it reads back");
        assert_eq!(
            (back.width(), back.height()),
            (100, 50),
            "a small picture is not enlarged"
        );

        assert!(
            decode("not a picture").is_none(),
            "anything else is no picture"
        );
        assert_eq!(
            hover_size(1920, 1080),
            (384, 216),
            "a full frame fills the hover"
        );
        assert_eq!(
            hover_size(0, 0),
            (384, 216),
            "an unknown size gets the frame"
        );
    }
}

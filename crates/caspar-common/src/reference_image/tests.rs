//! Ported from `tools/test-referenceimage.cpp`, check for check, with its
//! wording: what is accepted, how it is stored, and that it comes back as a
//! picture.

use super::*;
use image::{Rgb, RgbImage, Rgba, RgbaImage};

fn frame() -> DynamicImage {
    // A full HD frame, opaque, with a white bar where a lower third would be.
    let mut frame = RgbImage::from_pixel(1920, 1080, Rgb([20, 60, 120]));
    for y in 800..960 {
        for x in 100..1300 {
            frame.put_pixel(x, y, Rgb([255, 255, 255]));
        }
    }
    DynamicImage::ImageRgb8(frame)
}

fn solid(width: u32, height: u32, grey: u8) -> DynamicImage {
    DynamicImage::ImageRgb8(RgbImage::from_pixel(width, height, Rgb([grey, grey, grey])))
}

#[test]
fn which_files_are_pictures() {
    assert!(
        is_image_file("C:/grabs/lower third.PNG")
            && is_image_file("a.jpg")
            && is_image_file("a.jpeg"),
        "pictures are accepted"
    );
    assert!(
        !is_image_file("rundown.xml") && !is_image_file("clip.mov") && !is_image_file("noext"),
        "other files are not"
    );
}

// difference: common/reference-images-encoded-image-crate-not
#[test]
fn storing_and_reading_back() {
    let stored = encode(&frame());
    assert!(
        stored.starts_with("data:image/jpeg;base64,"),
        "an opaque picture is stored as JPEG"
    );
    let back = decode(&stored).expect("decodes");
    assert!(
        back.width() == 480 && back.height() == 270,
        "and scaled to fit 480: {}x{}",
        back.width(),
        back.height()
    );
    assert!(
        stored.len() < 60 * 1024,
        "and small: {} KB",
        stored.len() / 1024
    );

    // A graphic with transparency: PNG, so the transparent part stays transparent.
    let mut graphic = RgbaImage::from_pixel(800, 200, Rgba([0, 0, 0, 0]));
    for y in 100..200 {
        for x in 0..600 {
            graphic.put_pixel(x, y, Rgba([200, 30, 30, 255]));
        }
    }
    let png = encode(&DynamicImage::ImageRgba8(graphic));
    assert!(
        png.starts_with("data:image/png;base64,"),
        "a picture with transparency is stored as PNG"
    );
    let png_back = decode(&png).expect("decodes").to_rgba8();
    assert!(
        png_back.width() == 480 && png_back.get_pixel(10, 10)[3] == 0,
        "and keeps its transparency"
    );

    let small = solid(200, 100, 160);
    let small_back = decode(&encode(&small)).expect("decodes");
    assert!(
        (small_back.width(), small_back.height()) == (200, 100),
        "a small picture keeps its size"
    );
}

#[test]
fn from_a_file() {
    let dir = std::env::temp_dir().join(format!("caspar-refimage-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("grab.png");
    frame().save(&path).unwrap();
    assert!(
        from_file(path.to_str().unwrap()).starts_with("data:image/jpeg;base64,"),
        "a file is read and stored"
    );
    assert!(
        from_file(dir.join("missing.png").to_str().unwrap()).is_empty(),
        "a missing file stores nothing"
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn hovers() {
    let stored = encode(&frame());
    let small = solid(200, 100, 160);

    assert!(
        encode(&DynamicImage::new_rgb8(0, 0)).is_empty() && decode("not a picture").is_none(),
        "nothing in, nothing out"
    );
    assert!(
        tooltip_html(&stored).starts_with("<img src=\"data:image/jpeg;base64,"),
        "the hover shows the picture"
    );
    assert!(
        tooltip_html("javascript:alert(1)").is_empty(),
        "and only a picture"
    );

    // One size for every hover.
    assert!(
        tooltip_html(&stored).ends_with("width=\"384\" height=\"216\"/>"),
        "a full-frame grab fills the hover frame exactly"
    );
    assert!(
        tooltip_html(&encode(&small)).contains("width=\"384\" height=\"192\""),
        "a small picture is enlarged to the frame's width"
    );
    let tall = solid(300, 600, 64);
    assert!(
        tooltip_html(&encode(&tall)).contains("width=\"108\" height=\"216\""),
        "a tall picture fills the frame's height, undistorted"
    );
    assert!(
        hover_size(None) == (HOVER_WIDTH, HOVER_HEIGHT),
        "an unreadable size still gets the frame"
    );

    // The row's hover: picture, then the operator note (build 299).
    assert!(
        hover_html(&stored, "") == tooltip_html(&stored),
        "a picture without a note hovers as before"
    );
    assert!(hover_html("", "  ").is_empty(), "neither shows nothing");
    let both = hover_html(&stored, "Wait for\nthe applause & <cue>");
    assert!(
        both.starts_with("<img")
            && both.contains("<b>Note:</b> Wait for<br/>the applause &amp; &lt;cue&gt;"),
        "the note comes under the picture, escaped, its line breaks kept"
    );
    assert!(
        hover_html("", "Hold").starts_with("<p") && !hover_html("", "Hold").contains("<img"),
        "a note alone shows without a picture"
    );

    // Keys and shotbox rows (build 309): the mark, and a hover that keeps its hint.
    assert!(mark_glyphs("", "").is_empty(), "nothing to hover: no mark");
    assert!(
        mark_glyphs(&stored, "") == "\u{1F5BC}",
        "a picture: the picture mark"
    );
    assert!(mark_glyphs("", "cue") == "\u{270E}", "a note: the pencil");
    assert!(
        mark_glyphs(&stored, "cue").encode_utf16().count() > 2,
        "both: both marks"
    );
    assert!(
        mark_glyphs("not a picture", " ").is_empty(),
        "a stored value that is not a picture, a blank note: no mark"
    );
    assert!(
        hover_with_hint("", "", "Drag to reorder.") == "Drag to reorder.",
        "nothing to show: the hint as it was"
    );
    assert!(
        hover_with_hint("", "cue", "") == hover_html("", "cue"),
        "no hint: the hover alone"
    );
    let hinted = hover_with_hint(&stored, "cue", "Drag <to> reorder.");
    assert!(
        hinted.starts_with(&hover_html(&stored, "cue"))
            && hinted.contains("Drag &lt;to&gt; reorder."),
        "both: picture and note first, the hint after it, escaped"
    );
}

#[test]
fn qt_size_arithmetic() {
    assert_eq!(fit(1920, 1080, 480, 480), (480, 270));
    assert_eq!(fit(200, 100, 384, 216), (384, 192));
    assert_eq!(fit(300, 600, 384, 216), (108, 216));
    assert_eq!(suffix("dir.d/noext"), "");
    assert_eq!(suffix(".png"), "png");
    assert_eq!(suffix("x."), "");
    assert_eq!(suffix("C:\\grabs\\a.Png"), "Png");
}

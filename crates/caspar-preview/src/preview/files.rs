//! Where the Preview panel finds the selected item on this machine
//! (`resolveMediaFile`, `resolveImageFile`, `resolveTemplateFile`), and how it
//! reads what it finds.

use crate::media::Frame;
use std::path::{Path, PathBuf};

/// Extensions tried for a movie.
pub const VIDEO_EXTENSIONS: [&str; 11] = [
    ".mov", ".mp4", ".mxf", ".avi", ".mkv", ".wmv", ".webm", ".mpg", ".mpeg", ".ts", ".m4v",
];
/// Extensions tried for a still.
pub const IMAGE_EXTENSIONS: [&str; 9] = [
    ".png", ".jpg", ".jpeg", ".bmp", ".gif", ".tif", ".tiff", ".webp", ".tga",
];
/// Extensions tried for a template.
pub const TEMPLATE_EXTENSIONS: [&str; 2] = [".html", ".htm"];

/// The file in `root` that a CasparCG media name means: the name with any of
/// `extensions`, case ignored, the first by name when several match. Media
/// names use forward slashes for subfolders and carry no extension.
fn resolve_in(root: &str, media_name: &str, extensions: &[&str]) -> Option<PathBuf> {
    if root.is_empty() {
        return None;
    }
    let base_name = media_name.replace('\\', "/");
    let base = PathBuf::from(format!("{root}/{base_name}"));
    let dir = base.parent()?;
    let name_only = base.file_name()?.to_string_lossy().to_lowercase();
    let wanted: Vec<String> = extensions
        .iter()
        .map(|ext| format!("{name_only}{ext}"))
        .collect();

    let mut matches: Vec<String> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.path().is_file())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| wanted.contains(&name.to_lowercase()))
        .collect();
    // QDir::Name: by code unit, so upper case sorts first.
    matches.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
    let first = matches.into_iter().next()?;
    let path = dir.join(first);
    Some(std::path::absolute(&path).unwrap_or(path))
}

/// The movie file `media_name` in `media_path`, if one is there.
pub fn resolve_media_file(media_path: &str, media_name: &str) -> Option<PathBuf> {
    resolve_in(media_path, media_name, &VIDEO_EXTENSIONS)
}

/// The still file `media_name` in `media_path`, if one is there.
pub fn resolve_image_file(media_path: &str, media_name: &str) -> Option<PathBuf> {
    resolve_in(media_path, media_name, &IMAGE_EXTENSIONS)
}

/// The same rule the Inspector's function discovery uses, so the two agree
/// about which file a template name means.
pub fn resolve_template_file(template_path: &str, template_name: &str) -> Option<PathBuf> {
    if template_path.is_empty() || template_name.is_empty() {
        return None;
    }
    let base_name = template_name.replace('\\', "/");
    TEMPLATE_EXTENSIONS
        .iter()
        .map(|ext| Path::new(template_path).join(format!("{base_name}{ext}")))
        .find(|candidate| candidate.exists())
}

/// `QImage::load`: by content first, then by the file's extension (a TGA has
/// no signature to go by).
pub fn load_image(path: &Path) -> Option<Frame> {
    let reader = image::ImageReader::open(path).ok()?;
    let guessed = reader.with_guessed_format().ok()?;
    let decoded = if guessed.format().is_some() {
        guessed.decode().ok()
    } else {
        None
    };
    let decoded = decoded.or_else(|| image::open(path).ok())?;
    Some(Frame::from_image(&decoded))
}

/// The database thumbnail: `QByteArray::fromBase64` (which skips what is not
/// base64) and `QImage::loadFromData(..., "PNG")`.
pub fn decode_thumbnail(data: &str) -> Option<Frame> {
    use base64::Engine;
    let cleaned: String = data
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '/'))
        .collect();
    let bytes = base64::engine::general_purpose::STANDARD_NO_PAD
        .decode(cleaned)
        .ok()?;
    let decoded = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png).ok()?;
    Some(Frame::from_image(&decoded))
}

/// `TemplateScan::readText`: the whole file as text, a UTF-8 byte-order mark
/// dropped.
pub fn read_text(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    Some(
        text.strip_prefix('\u{feff}')
            .map(str::to_string)
            .unwrap_or(text),
    )
}

/// `formatTime`: `m:ss`.
pub fn format_time(ms: i64) -> String {
    let total_sec = (ms / 1000) as i32;
    format!("{}:{:02}", total_sec / 60, total_sec % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(dir: &Path, name: &str) {
        let path = dir.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, b"x").unwrap();
    }

    #[test]
    fn a_media_name_finds_its_file_by_any_video_extension() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_string_lossy().into_owned();
        touch(dir.path(), "AMB.mp4");
        touch(dir.path(), "AMB.png");
        touch(dir.path(), "sub/clip.MOV");

        assert!(resolve_media_file(&root, "AMB")
            .unwrap()
            .ends_with("AMB.mp4"));
        assert!(resolve_image_file(&root, "AMB")
            .unwrap()
            .ends_with("AMB.png"));
        // Subfolders either way round, and case ignored as QDir's filters do.
        assert!(resolve_media_file(&root, "sub\\CLIP")
            .unwrap()
            .ends_with("clip.MOV"));
        assert!(resolve_media_file(&root, "sub/clip").unwrap().is_absolute());
        assert!(resolve_media_file(&root, "missing").is_none());
        assert!(resolve_media_file(&root, "nowhere/clip").is_none());
        assert!(resolve_media_file("", "AMB").is_none());
    }

    // difference: preview/media-names-or-matched-literally
    #[test]
    fn wildcard_characters_in_a_name_are_matched_literally() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_string_lossy().into_owned();
        touch(dir.path(), "clip [v2].mov");
        touch(dir.path(), "clipA.mov");
        assert!(resolve_media_file(&root, "clip [v2]")
            .unwrap()
            .ends_with("clip [v2].mov"));
        // As wildcards these would find clipA.mov.
        assert!(resolve_media_file(&root, "clip?").is_none());
        assert!(resolve_media_file(&root, "clip*").is_none());
        assert!(resolve_media_file(&root, "clip[A]").is_none());
    }

    #[test]
    fn several_matches_give_the_first_by_name() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_string_lossy().into_owned();
        touch(dir.path(), "clip.mxf");
        touch(dir.path(), "clip.avi");
        assert!(resolve_media_file(&root, "clip")
            .unwrap()
            .ends_with("clip.avi"));
    }

    #[test]
    fn a_template_name_means_its_html_then_its_htm() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_string_lossy().into_owned();
        touch(dir.path(), "lower/third.html");
        touch(dir.path(), "lower/third.htm");
        touch(dir.path(), "old.htm");
        assert!(resolve_template_file(&root, "lower/third")
            .unwrap()
            .ends_with("third.html"));
        assert!(resolve_template_file(&root, "lower\\third")
            .unwrap()
            .ends_with("third.html"));
        assert!(resolve_template_file(&root, "old")
            .unwrap()
            .ends_with("old.htm"));
        assert!(resolve_template_file(&root, "none").is_none());
        assert!(resolve_template_file(&root, "").is_none());
        assert!(resolve_template_file("", "old").is_none());
    }

    #[test]
    fn times_read_minutes_and_two_digit_seconds() {
        assert_eq!(format_time(0), "0:00");
        assert_eq!(format_time(59_999), "0:59");
        assert_eq!(format_time(61_000), "1:01");
        assert_eq!(format_time(3_600_000), "60:00");
    }

    #[test]
    fn text_is_read_whole_without_its_byte_order_mark() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.html");
        std::fs::write(&path, b"\xef\xbb\xbfwindow.debugData = {\r\n}").unwrap();
        assert_eq!(read_text(&path).unwrap(), "window.debugData = {\r\n}");
        assert!(read_text(&dir.path().join("none")).is_none());
    }

    #[test]
    fn thumbnails_decode_from_base64_png_and_images_from_files() {
        use base64::Engine;
        let dir = tempfile::tempdir().unwrap();
        let picture = image::RgbaImage::from_pixel(3, 2, image::Rgba([10, 20, 30, 255]));
        let path = dir.path().join("still.png");
        picture.save(&path).unwrap();

        let frame = load_image(&path).unwrap();
        assert_eq!((frame.width, frame.height), (3, 2));
        assert_eq!(&frame.rgba[..4], &[10, 20, 30, 255]);

        let data = base64::engine::general_purpose::STANDARD.encode(std::fs::read(&path).unwrap());
        // Line breaks in the middle are skipped, as fromBase64 skips them.
        let broken = format!("{}\r\n{}", &data[..20], &data[20..]);
        assert_eq!(decode_thumbnail(&broken).unwrap(), frame);
        assert!(decode_thumbnail("bm90IGEgcG5n").is_none());

        // A TGA is recognised by its extension.
        let tga = dir.path().join("still.tga");
        picture.save(&tga).unwrap();
        assert_eq!(load_image(&tga).unwrap(), frame);
        assert!(load_image(&dir.path().join("none.png")).is_none());
    }
}

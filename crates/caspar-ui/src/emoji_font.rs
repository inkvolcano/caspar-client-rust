//! Colour emoji from the system's emoji font, like Qt's font fallback in the
//! C++ client (Segoe UI Emoji on Windows, Apple Color Emoji on macOS, the
//! fontconfig `emoji` family, e.g. Noto Color Emoji, on Linux).
//!
//! The bundled monochrome `NotoEmoji-Regular` stays behind it for machines
//! with no colour emoji font. Finding the font enumerates the system fonts,
//! which can take hundreds of milliseconds, so [`install`] does it on a
//! background thread and swaps the fonts in when it is done.

use std::sync::Arc;

use eframe::egui;
use eframe::epaint::text::FontData;

use crate::theme;

/// Name of the system colour emoji font in [`egui::FontDefinitions`].
pub const COLOUR_EMOJI: &str = "system-colour-emoji";

/// Qt's FreeType engine sizes a bitmap (`CBDT`) emoji font, e.g. Noto Color
/// Emoji on Linux, by its strike: 12.75 px wide at 12 px, where epaint goes by
/// the advances (14.94 px). Measured by `oracle/bidi_text`. Outline (`COLR`)
/// fonts such as Segoe UI Emoji are sized by the em in both.
pub const BITMAP_EMOJI_SCALE: f32 = 12.75 / 14.94;

/// Finds the system colour emoji font on a background thread, then installs
/// [`theme::fonts_with_colour_emoji`] in `ctx`.
pub fn install(ctx: &egui::Context) {
    let ctx = ctx.clone();
    let spawned = std::thread::Builder::new()
        .name("caspar-emoji-font".into())
        .spawn(move || {
            if let Some(font) = find() {
                ctx.set_fonts(theme::fonts_with_colour_emoji(font));
            }
        });
    if let Err(error) = spawned {
        log::warn!("No colour emoji: {error}");
    }
}

/// The system's colour emoji font, if it has one.
pub fn find() -> Option<FontData> {
    let mut collection = fontique::Collection::new(fontique::CollectionOptions {
        shared: false,
        system_fonts: true,
    });
    let mut cache = fontique::SourceCache::new(fontique::SourceCacheOptions::default());
    let mut query = collection.query(&mut cache);
    query.set_families([fontique::QueryFamily::Generic(
        fontique::GenericFamily::Emoji,
    )]);
    let mut found = None;
    query.matches_with(|font| {
        if has_colour_tables(font.blob.data(), font.index) {
            found = Some(font.clone());
            fontique::QueryStatus::Stop
        } else {
            fontique::QueryStatus::Continue
        }
    });
    drop(query);
    let font = found?;
    log::debug!(
        "Colour emoji from {:?}",
        collection.family_name(font.family.0)
    );
    let bitmap = has_table(font.blob.data(), font.index, b"CBDT");
    let (blob, _id) = font.blob.into_raw_parts();
    let blob: Arc<dyn AsRef<[u8]> + Send + Sync> = blob;
    let mut data = FontData::from_blob(blob, font.index);
    if bitmap {
        data.tweak.scale = BITMAP_EMOJI_SCALE;
    }
    Some(data)
}

/// Does font `index` of `data` (a font or a font collection) have colour
/// glyphs (`COLR`, `CBDT` or `sbix`)? A fontconfig `emoji` match can be a
/// plain text font when no emoji font is installed.
pub fn has_colour_tables(data: &[u8], index: u32) -> bool {
    [b"COLR", b"CBDT", b"sbix"]
        .into_iter()
        .any(|tag| has_table(data, index, tag))
}

/// Does font `index` of `data` (a font or a font collection) have table `tag`?
fn has_table(data: &[u8], index: u32, tag: &[u8; 4]) -> bool {
    let u32_at = |at: usize| -> Option<u32> {
        Some(u32::from_be_bytes(data.get(at..at + 4)?.try_into().ok()?))
    };
    let u16_at = |at: usize| -> Option<u16> {
        Some(u16::from_be_bytes(data.get(at..at + 2)?.try_into().ok()?))
    };
    let offset_table = if data.get(..4) == Some(b"ttcf") {
        match u32_at(12 + 4 * index as usize) {
            Some(offset) => offset as usize,
            None => return false,
        }
    } else {
        0
    };
    let Some(tables) = u16_at(offset_table + 4) else {
        return false;
    };
    (0..usize::from(tables)).any(|i| {
        let at = offset_table + 12 + 16 * i;
        data.get(at..at + 4) == Some(tag.as_slice())
    })
}

#[cfg(test)]
mod tests {
    use super::has_colour_tables;

    #[test]
    fn colour_tables_are_found_in_colour_fonts_only() {
        let colour = include_bytes!("../tests/fonts/TestColorEmoji.ttf");
        assert!(has_colour_tables(colour, 0));
        let mono = include_bytes!("../assets/fonts/NotoEmoji-Regular.ttf");
        assert!(!has_colour_tables(mono, 0));
        assert!(!has_colour_tables(b"", 0));
        assert!(!has_colour_tables(b"ttcf\0\0\0\0", 3));
    }
}

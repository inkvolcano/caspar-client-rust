//! Colour emoji from the system's emoji font, like Qt's font fallback in the
//! C++ client (Segoe UI Emoji on Windows, Apple Color Emoji on macOS, the
//! fontconfig `emoji` family, e.g. Noto Color Emoji, on Linux).
//!
//! The bundled monochrome `NotoEmoji-Regular` stays behind it for machines
//! with no colour emoji font. Finding the font enumerates the system fonts,
//! which can take hundreds of milliseconds, so [`install`] does it on a
//! background thread and swaps the fonts in when it is done.
//!
//! On Linux Qt takes each character the application font lacks from the first
//! font in fontconfig's fallback order that has it, so a character a text font
//! there has (DejaVu Sans has `❤` `⚡` `😀`) is drawn in black and white, and
//! one only the emoji font has (`⏳` `⏱` `✅`) in colour. [`find`] records the
//! first kind ([`text_first`]) and the colour font goes in front of the bundled
//! symbols for the rest (`theme::fonts_with_colour_emoji`, item 421,
//! `docs/emoji.md`).

use std::ops::RangeInclusive;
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

/// The system's colour emoji font, if it has one. On Linux it skips the
/// characters a text font comes first for in fontconfig's order
/// ([`text_first`]).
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
    let skip = if FOLLOWS_FONTCONFIG {
        let colour = font.charmap()?;
        let texts = text_fonts_before(&mut collection, &mut cache, font.family.0);
        let maps: Vec<_> = texts
            .iter()
            .filter_map(|(blob, index)| index.charmap(blob.data()))
            .collect();
        text_first(
            |c| colour.map(c).is_some_and(|g| g != 0),
            |c| maps.iter().any(|m| m.map(c).is_some_and(|g| g != 0)),
        )
    } else {
        Vec::new()
    };
    let bitmap = has_table(font.blob.data(), font.index, b"CBDT");
    let (blob, _id) = font.blob.into_raw_parts();
    let blob: Arc<dyn AsRef<[u8]> + Send + Sync> = blob;
    let mut data = FontData::from_blob(blob, font.index);
    if bitmap {
        data.tweak.scale = BITMAP_EMOJI_SCALE;
    }
    data.tweak.skip_in_fallback = skip;
    Some(data)
}

/// Is the font fallback Qt's fontconfig one (Linux and the BSDs), where the
/// colour emoji font goes in front of the bundled symbols and skips what a
/// text font has first? Elsewhere it goes behind them, in front of the
/// bundled monochrome emoji.
pub const FOLLOWS_FONTCONFIG: bool = cfg!(all(
    unix,
    not(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "android"
    ))
));

/// How many of fontconfig's `sans-serif` fallbacks are looked at before the
/// colour font. fontique asks for them trimmed (a font that adds no
/// characters is left out), so a desktop has a few dozen.
const MAX_TEXT_FONTS: usize = 64;

/// The fonts fontconfig sorts before the colour emoji font `colour` for
/// `sans-serif`, the order Qt's fallback for the client's `Open Sans` takes
/// (`QFontconfigDatabase::fallbacksForFamily`: the family is not a system
/// one, so fontconfig substitutes `sans-serif`). Stops at the first colour
/// font, whichever it is.
fn text_fonts_before(
    collection: &mut fontique::Collection,
    cache: &mut fontique::SourceCache,
    colour: fontique::FamilyId,
) -> Vec<(fontique::Blob<u8>, fontique::CharmapIndex)> {
    let ids: Vec<_> = collection
        .generic_families(fontique::GenericFamily::SansSerif)
        .take(MAX_TEXT_FONTS)
        .collect();
    let mut fonts = Vec::new();
    for id in ids {
        if id == colour {
            break;
        }
        let Some(family) = collection.family(id) else {
            continue;
        };
        let Some(font) = family.default_font() else {
            continue;
        };
        let Some(blob) = font.load(Some(cache)) else {
            continue;
        };
        if has_colour_tables(blob.data(), font.index()) {
            break;
        }
        fonts.push((blob, font.charmap_index()));
    }
    fonts
}

/// Where emoji and the symbols around them are: Latin-1 to the CJK
/// symbols (`©` `‼` `⌚` `❤` `⭐` `〰` `㊗`) and the emoji planes.
const CANDIDATES: [RangeInclusive<char>; 2] = ['\u{A0}'..='\u{33FF}', '\u{1F000}'..='\u{1FAFF}'];

/// The characters of the colour font (`colour` has them) that a text font
/// fontconfig sorts before it has too (`text`), as sorted ranges for
/// `FontTweak::skip_in_fallback`: Qt draws them in black and white from
/// that font, so the client draws them from its bundled symbol fonts.
pub fn text_first(
    colour: impl Fn(char) -> bool,
    text: impl Fn(char) -> bool,
) -> Vec<RangeInclusive<char>> {
    let mut ranges: Vec<RangeInclusive<char>> = Vec::new();
    for c in CANDIDATES.into_iter().flatten() {
        if !(colour(c) && text(c)) {
            continue;
        }
        match ranges.last_mut() {
            Some(last) if char::from_u32(*last.end() as u32 + 1) == Some(c) => {
                *last = *last.start()..=c;
            }
            _ => ranges.push(c..=c),
        }
    }
    ranges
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

    /// Only what both fonts have is left to the text font; neighbours merge
    /// into one range.
    #[test]
    fn text_first_is_what_a_text_font_before_the_colour_one_has() {
        let colour = |c: char| matches!(c, '©' | '❤' | '❥' | '⏳' | '😀');
        let text = |c: char| matches!(c, '©' | '❤' | '❥' | '😀' | 'é');
        assert_eq!(
            super::text_first(colour, text),
            vec!['©'..='©', '❤'..='❥', '😀'..='😀']
        );
        assert!(super::text_first(colour, |_| false).is_empty());
    }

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

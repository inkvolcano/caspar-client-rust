//! Emoji draw in colour from the system emoji font, in front of the bundled
//! monochrome emoji, as Qt's font fallback draws them in the C++ client.

use caspar_ui::{emoji_font, theme};
use eframe::epaint::text::FontData;

#[test]
fn the_colour_emoji_font_comes_just_before_the_monochrome_one() {
    let font = FontData::from_static(include_bytes!("fonts/TestColorEmoji.ttf"));
    let fonts = theme::fonts_with_colour_emoji(font);
    let mono = theme::SYMBOL_FONTS[1].0;
    for (family, chain) in &fonts.families {
        let Some(at) = chain.iter().position(|font| font == mono) else {
            continue;
        };
        assert_eq!(chain[at - 1], emoji_font::COLOUR_EMOJI, "{family:?}");
    }
    // Every other font keeps its place.
    let plain = theme::fonts();
    for (family, chain) in &plain.families {
        let mut with: Vec<_> = fonts.families[family].clone();
        with.retain(|font| font != emoji_font::COLOUR_EMOJI);
        assert_eq!(&with, chain, "{family:?}");
    }
}

/// The container and CI images with an emoji font installed find it; the
/// font found always has colour glyphs.
#[test]
fn the_system_emoji_font_found_has_colour_glyphs() {
    if let Some(font) = emoji_font::find() {
        let bytes: &[u8] = (*font.font).as_ref();
        assert!(emoji_font::has_colour_tables(bytes, font.index));
    }
}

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

use std::sync::atomic::{AtomicUsize, Ordering};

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
    STARTED.fetch_add(1, Ordering::SeqCst);
    let spawned = std::thread::Builder::new()
        .name("caspar-emoji-font".into())
        .spawn(move || {
            let fonts = if FOLLOWS_FONTCONFIG {
                fontconfig_fallbacks().map(theme::fonts_with_fallbacks)
            } else {
                None
            };
            if let Some(fonts) = fonts.or_else(|| find().map(theme::fonts_with_colour_emoji)) {
                ctx.set_fonts(fonts);
            }
            FINISHED.fetch_add(1, Ordering::SeqCst);
        });
    if let Err(error) = spawned {
        FINISHED.fetch_add(1, Ordering::SeqCst);
        log::warn!("No colour emoji: {error}");
    }
}

static STARTED: AtomicUsize = AtomicUsize::new(0);
static FINISHED: AtomicUsize = AtomicUsize::new(0);

/// Whether every [`install`] so far has found its fonts and handed them to
/// its context. Memory tests wait for it, so the fonts' few MB do not land
/// in what they measure.
pub fn settled() -> bool {
    FINISHED.load(Ordering::SeqCst) >= STARTED.load(Ordering::SeqCst)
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

/// Qt's fallback fonts for the client's `Open Sans`, in Qt's order, with the
/// name each goes by in [`egui::FontDefinitions`]: what `fc-match -s "Open
/// Sans"` lists, which is the `FcFontSort` that
/// `QFontconfigDatabase::fallbacksForFamily` asks for. Qt draws a character
/// Open Sans lacks from the first of them that has it, so the window puts
/// the whole list between Open Sans and the bundled symbols and every
/// symbol comes from the font the C++ client takes it from (`⚠` from Inter,
/// `🔒` from FreeSerif, `🔌` from Unifont Upper in the CI image).
///
/// `None` when `fc-match` cannot be run (no fontconfig tools): the window
/// then keeps [`find`]'s colour font in front of the bundled symbols.
/// fontique's own `sans-serif` list is not fontconfig's sort (it puts
/// Unifont before FreeSerif), so it is not used for this.
pub fn fontconfig_fallbacks() -> Option<Vec<(String, FontData)>> {
    let entries = fontconfig_order()?;
    let mut cache = fontique::SourceCache::new(fontique::SourceCacheOptions::default());
    let mut chain = Vec::new();
    for entry in entries {
        let index = face_index(entry.index);
        let source = fontique::SourceInfo::new(
            fontique::SourceId::new(),
            fontique::SourceKind::Path(std::path::Path::new(&entry.file).into()),
        );
        let Some(info) = fontique::FontInfo::from_source(source, index) else {
            continue;
        };
        let Some(blob) = info.load(Some(&mut cache)) else {
            continue;
        };
        let bitmap = has_table(blob.data(), index, b"CBDT");
        let (blob, _id) = blob.into_raw_parts();
        let blob: Arc<dyn AsRef<[u8]> + Send + Sync> = blob;
        let mut data = FontData::from_blob(blob, index);
        if bitmap {
            data.tweak.scale = BITMAP_EMOJI_SCALE;
        }
        chain.push((fallback_name(&entry.family), data));
    }
    log::debug!(
        "Fallback fonts: {:?}",
        chain.iter().map(|(name, _)| name).collect::<Vec<_>>()
    );
    (!chain.is_empty()).then_some(chain)
}

/// The face in a font file from fontconfig's `index`: its low 16 bits.
/// The high bits name a variable font's named instance (fontconfig's
/// `FC_INDEX`: `instance << 16 | face`), which the font file itself does not
/// count, so a family listed by one of its instances (index 262144 is face
/// 0, instance 4) would otherwise fail to open and drop out of the chain.
fn face_index(index: u32) -> u32 {
    index & 0xFFFF
}

/// The fonts of `fc-match -s "Open Sans"`, one per family
/// ([`parse_fc_match`]); `None` when it cannot be run or lists nothing.
pub fn fontconfig_order() -> Option<Vec<FcEntry>> {
    let mut command = std::process::Command::new("fc-match");
    command
        .args([
            "-s",
            "--format=%{file}\\t%{index}\\t%{family[0]}\\n",
            "Open Sans",
        ])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null());
    let mut child = caspar_common::child_process::TrackedChild::spawn(&mut command, false).ok()?;
    let mut listing = String::new();
    std::io::Read::read_to_string(&mut child.take_stdout()?, &mut listing).ok()?;
    drop(child);
    let entries = parse_fc_match(&listing);
    (!entries.is_empty()).then_some(entries)
}

/// The name a fallback font goes by in [`egui::FontDefinitions`].
pub fn fallback_name(family: &str) -> String {
    format!("system-fallback-{family}")
}

/// One font of `fc-match -s`'s list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FcEntry {
    /// The font file.
    pub file: String,
    /// The face in the file.
    pub index: u32,
    /// Its first family name.
    pub family: String,
}

/// The fonts of `fc-match -s --format=%{file}\t%{index}\t%{family[0]}\n`,
/// one per family (Qt's fallback list is of family names, each drawn from
/// its regular face: the first of the family fontconfig sorts). Open Sans
/// itself is left out: the window's own faces come first already.
pub fn parse_fc_match(listing: &str) -> Vec<FcEntry> {
    let mut entries: Vec<FcEntry> = Vec::new();
    for line in listing.lines() {
        let mut fields = line.split('\t');
        let (Some(file), Some(index), Some(family)) = (fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        let Ok(index) = index.trim().parse() else {
            continue;
        };
        let family = family.trim();
        if file.is_empty()
            || family.eq_ignore_ascii_case("Open Sans")
            || entries.iter().any(|e| e.family == family)
        {
            continue;
        }
        entries.push(FcEntry {
            file: file.to_string(),
            index,
            family: family.to_string(),
        });
    }
    entries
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
    #[test]
    fn a_named_instance_opens_its_face() {
        assert_eq!(super::face_index(0), 0);
        assert_eq!(super::face_index(3), 3);
        // Face 0, named instance 4, as fc-match lists variable fonts.
        assert_eq!(super::face_index(262_144), 0);
        assert_eq!(super::face_index((2 << 16) | 1), 1);
    }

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
    fn fc_match_lists_one_font_per_family_without_open_sans() {
        let listing = "/f/Inter.otf\t0\tInter\n\
                       /f/OpenSans.ttf\t0\tOpen Sans\n\
                       /f/DejaVuSans.ttf\t0\tDejaVu Sans\n\
                       /f/DejaVuSans-Bold.ttf\t0\tDejaVu Sans\n\
                       broken line\n\
                       /f/wqy.ttc\t1\tWenQuanYi Zen Hei\n";
        let entries = super::parse_fc_match(listing);
        let names: Vec<_> = entries.iter().map(|e| (e.file.as_str(), e.index)).collect();
        assert_eq!(
            names,
            vec![
                ("/f/Inter.otf", 0),
                ("/f/DejaVuSans.ttf", 0),
                ("/f/wqy.ttc", 1)
            ]
        );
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

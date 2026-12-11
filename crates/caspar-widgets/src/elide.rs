//! `QFontMetrics::elidedText(text, Qt::ElideRight, width)`: a line cut to
//! fit with "…" at the end, as Qt's item views and the Simple Mode labels
//! draw names that are too long (item 276).
//!
//! Qt cuts only between grapheme clusters, so a letter and its combining
//! accents, an emoji with its skin tone or a ZWJ family, and a flag's two
//! regional indicators stay whole or go together. The cut here walks the
//! same clusters (`unicode-segmentation`, extended grapheme clusters).
//! Spaces before the cut are kept, as Qt keeps them. When not even "…" fits
//! the result is empty, as Qt's is.

use egui::{Color32, FontId, Ui};
use unicode_segmentation::UnicodeSegmentation;

/// The ellipsis Qt puts at the cut (`QChar(0x2026)`, which every font the
/// client installs has).
pub const ELLIPSIS: &str = "\u{2026}";

/// `text` as `QFontMetrics::elidedText(text, Qt::ElideRight, width)` gives
/// it, measured in `font`.
pub fn elide_right(ui: &Ui, text: &str, font: &FontId, width: f32) -> String {
    let measure = |s: &str| {
        ui.fonts_mut(|f| f.layout_no_wrap(s.to_string(), font.clone(), Color32::WHITE))
            .size()
            .x
    };
    elide_right_with(text, width, measure)
}

/// [`elide_right`] with the text measured by `width_of`.
pub fn elide_right_with(text: &str, width: f32, width_of: impl Fn(&str) -> f32) -> String {
    // Qt elides only one line: a line break ends what is shown.
    if width_of(text) <= width {
        return text.to_string();
    }
    let ellipsis = width_of(ELLIPSIS);
    if ellipsis > width {
        return String::new();
    }
    // The longest run of whole clusters that fits with the ellipsis.
    let ends: Vec<usize> = text
        .grapheme_indices(true)
        .map(|(i, g)| i + g.len())
        .collect();
    let fits = |end: usize| width_of(&format!("{}{ELLIPSIS}", &text[..end])) <= width;
    let (mut lo, mut hi) = (0usize, ends.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if fits(ends[mid - 1]) {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    let end = if lo == 0 { 0 } else { ends[lo - 1] };
    format!("{}{ELLIPSIS}", &text[..end])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every cluster is 10 wide, the ellipsis too.
    fn clusters(s: &str) -> f32 {
        s.graphemes(true).count() as f32 * 10.0
    }

    #[test]
    fn short_text_is_left_alone() {
        assert_eq!(elide_right_with("abc", 30.0, clusters), "abc");
    }

    #[test]
    fn the_cut_keeps_clusters_whole() {
        // e + combining acute, a ZWJ family, a flag, a thumbs up with a tone.
        let text = "e\u{301}\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}\u{1f1f3}\u{1f1f1}\u{1f44d}\u{1f3fd}x";
        assert_eq!(
            elide_right_with(text, 30.0, clusters),
            "e\u{301}\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}\u{2026}"
        );
        assert_eq!(
            elide_right_with(text, 40.0, clusters),
            "e\u{301}\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}\u{1f1f3}\u{1f1f1}\u{2026}"
        );
        assert_eq!(elide_right_with(text, 20.0, clusters), "e\u{301}\u{2026}");
    }

    #[test]
    fn spaces_before_the_cut_stay_and_no_room_is_empty() {
        assert_eq!(elide_right_with("ab cdef", 40.0, clusters), "ab \u{2026}");
        assert_eq!(elide_right_with("abcdef", 10.0, clusters), "\u{2026}");
        assert_eq!(elide_right_with("abcdef", 9.0, clusters), "");
    }

    #[test]
    fn right_to_left_text_is_cut_at_its_logical_end() {
        // Qt elides in logical order; the ellipsis follows the last kept letter.
        let hebrew = "\u{5e9}\u{5dc}\u{5d5}\u{5dd} \u{5e2}\u{5d5}\u{5dc}\u{5dd}";
        assert_eq!(
            elide_right_with(hebrew, 50.0, clusters),
            "\u{5e9}\u{5dc}\u{5d5}\u{5dd}\u{2026}"
        );
    }
}

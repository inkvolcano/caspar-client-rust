//! WCAG 2.x contrast for the themes: relative luminance, the contrast ratio,
//! and the text/background pairs each theme paints, so a test can hold every
//! pair to AA (4.5:1 for body text) and `docs/accessibility-contrast.md` can
//! list them.
//!
//! Translucent colours (the rundown's item colours, the selection) are first
//! laid over the background they are painted on, as the screen shows them.

use crate::color::Rgba;
use crate::theme::semantic;
use crate::theme::{Palette, Theme};

use caspar_common::contrast as wcag;
pub use caspar_common::contrast::{AA_LARGE, AA_TEXT};

fn arr(c: Rgba) -> [u8; 4] {
    [c.r, c.g, c.b, c.a]
}

fn rgba([r, g, b, a]: [u8; 4]) -> Rgba {
    Rgba::new(r, g, b, a)
}

/// The contrast ratio of two colours, from 1 to 21.
pub fn ratio(a: Rgba, b: Rgba) -> f64 {
    wcag::ratio(arr(a), arr(b))
}

/// `top` painted over the opaque `under`, as source-over blending gives it.
pub fn over(top: Rgba, under: Rgba) -> Rgba {
    rgba(wcag::over(arr(top), arr(under)))
}

/// The rundown row text on a row painted `fill` (translucent, over the list
/// background): the theme's text colour (the original's `QLabel { color }`),
/// or black or white where that fails AA. The rundown panel makes the same
/// choice with `caspar_common::contrast::readable_text_egui`.
pub fn rundown_text(palette: &Palette, fill: Rgba) -> Rgba {
    rgba(wcag::readable_text(
        arr(palette.text),
        wcag::over(arr(fill), arr(palette.base)),
    ))
}

/// One text colour on one background.
#[derive(Clone, Debug, PartialEq)]
pub struct Pair {
    /// What is drawn, e.g. "body text on panels".
    pub what: String,
    /// The text colour.
    pub text: Rgba,
    /// Opaque: translucent backgrounds are already laid over what is under.
    pub background: Rgba,
    /// The ratio this pair needs: [`AA_TEXT`], or [`AA_LARGE`] for large text.
    pub needs: f64,
}

impl Pair {
    /// The contrast ratio of the text on the background.
    pub fn ratio(&self) -> f64 {
        ratio(self.text, self.background)
    }

    /// Whether the pair reaches the ratio it needs.
    pub fn passes(&self) -> bool {
        wcag::ratio_rounded(arr(self.text), arr(self.background)) >= self.needs
    }
}

fn pair(what: impl Into<String>, text: Rgba, background: Rgba, needs: f64) -> Pair {
    Pair {
        what: what.into(),
        text,
        background,
        needs,
    }
}

/// Every text pair a theme paints in the shell and panels. Disabled text is
/// left out: WCAG exempts inactive controls (1.4.3, "Incidental").
pub fn pairs(theme: Theme) -> Vec<Pair> {
    pairs_of(&theme.palette())
}

/// [`pairs`] for any palette, the high-contrast ones included.
pub fn pairs_of(p: &Palette) -> Vec<Pair> {
    let p = *p;
    let mut out = vec![
        pair("text on panels", p.text, p.window, AA_TEXT),
        pair("text in lists and trees", p.text, p.base, AA_TEXT),
        pair(
            "text in fields",
            p.text,
            over(p.line_edit, p.window),
            AA_TEXT,
        ),
        pair("text on buttons", p.text, over(p.button, p.window), AA_TEXT),
        pair("text in menus", p.text, over(p.menu, p.window), AA_TEXT),
        pair(
            "highlighted menu entry",
            p.selected_text,
            over(p.menu_selection, over(p.menu, p.window)),
            AA_TEXT,
        ),
        pair("text in dialogs", p.text, over(p.dialog, p.window), AA_TEXT),
        pair(
            "links in dialogs",
            p.link,
            over(p.dialog, p.window),
            AA_TEXT,
        ),
        pair(
            "disabled entries in high contrast",
            if p.high_contrast { p.disabled } else { p.text },
            p.window,
            AA_TEXT,
        ),
        pair(
            "selected list row",
            p.selected_text,
            over(p.selection, p.base),
            AA_TEXT,
        ),
        pair(
            "selected tab",
            if p.high_contrast {
                p.selected_text
            } else {
                p.text
            },
            over(p.tab_selected, p.window),
            AA_TEXT,
        ),
        pair(
            "unselected tab and menu bar",
            p.text_dim,
            over(p.tab, p.window),
            AA_TEXT,
        ),
    ];
    if p.high_contrast {
        // Windows draws disabled text readable in high contrast; so does
        // the client, though WCAG would exempt it.
        out.push(pair("disabled text", p.disabled, p.window, AA_TEXT));
    }
    for c in semantic::ALL {
        let fill = c.rgba();
        // Transparent is no colour; the active colour is the strip at the
        // row's edge, never under text.
        if fill.a == 0 || *c == semantic::DEFAULT_ACTIVE_COLOR {
            continue;
        }
        let background = over(fill, p.base);
        out.push(pair(
            format!("rundown row on {}", c.constant),
            rundown_text(&p, fill),
            background,
            AA_TEXT,
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    // difference: ui/links-read-every-theme
    #[test]
    fn every_theme_meets_aa_for_text() {
        use crate::theme::high_contrast::{BLACK, WHITE};
        let mut failures = Vec::new();
        let palettes = Theme::ALL.iter().map(|t| (t.name(), t.palette())).chain([
            ("High Contrast Black", BLACK.palette()),
            ("High Contrast White", WHITE.palette()),
        ]);
        for (name, palette) in palettes {
            for p in pairs_of(&palette) {
                if !p.passes() {
                    failures.push(format!(
                        "{}: {} {:.2}:1 (needs {})",
                        name,
                        p.what,
                        p.ratio(),
                        p.needs
                    ));
                }
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }
}

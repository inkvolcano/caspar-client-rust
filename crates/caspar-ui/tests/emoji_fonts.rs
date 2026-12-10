//! Which emoji the window draws in colour on Linux, against Qt's fontconfig
//! fallback in the C++ client (item 421, `docs/emoji.md`).
//!
//! `oracle/emoji_fonts` lays out every label of `labels.txt` in Qt with a
//! Linux desktop's fonts (DejaVu Sans and Noto Color Emoji under the system's
//! fontconfig rules) and records, per grapheme, whether a colour font drew it
//! and in how many glyphs. This test finds the colour font the way the window
//! does ([`emoji_font::find`]) under the same fontconfig file, lays out the
//! same graphemes with the window's fonts and compares.
//!
//! The fontconfig file has to be in place before fontconfig starts, so the
//! test runs itself again in a child process with `FONTCONFIG_FILE` set. It
//! is skipped on machines without the two fonts, and off Linux.

#![allow(
    clippy::disallowed_methods,
    reason = "tests may wait for threads, servers and clocks"
)]

use std::path::Path;
use std::process::Command;

use caspar_ui::{emoji_font, theme};
use eframe::egui::{self, FontFamily, FontId};

const GOLDEN: &str = include_str!("golden/emoji_fonts/qt.txt");

/// The fonts `oracle/emoji_fonts/fonts.conf` gives fontconfig.
const FONTS: [&str; 2] = [
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/truetype/noto/NotoColorEmoji.ttf",
];

/// Set in the child process that runs the comparison.
const CHILD: &str = "CASPAR_EMOJI_FONTS_CHILD";

/// Emoji sequences that Qt 6.4.2 draws as parts, because their first
/// character comes from a text font or from Open Sans (the rainbow flag's
/// white flag and the fire heart's heart from DejaVu Sans, the keycaps' digit
/// and `#`): the window draws each whole, in colour, from the font that has
/// the whole sequence (difference `ui/emoji-sequence-drawn-whole`).
const QT_DRAWS_PARTS: [&str; 4] = [
    "1F3F3+FE0F+200D+1F308",
    "2764+FE0F+200D+1F525",
    "31+FE0F+20E3",
    "23+FE0F+20E3",
];

struct Grapheme {
    points: String,
    colour: bool,
    glyphs: usize,
}

fn golden() -> Vec<Grapheme> {
    GOLDEN
        .lines()
        .filter_map(|line| line.strip_prefix("g "))
        .map(|line| {
            let mut words = line.split(' ');
            let points = words.next().unwrap().to_string();
            let value = |key: &str| {
                line.split(' ')
                    .find_map(|w| w.strip_prefix(key))
                    .unwrap_or_else(|| panic!("{key} in {line}"))
                    .parse::<usize>()
                    .unwrap()
            };
            Grapheme {
                points,
                colour: value("colour=") == 1,
                glyphs: value("glyphs="),
            }
        })
        .collect()
}

fn text(points: &str) -> String {
    points
        .split('+')
        .map(|p| char::from_u32(u32::from_str_radix(p, 16).unwrap()).unwrap())
        .collect()
}

// difference: ui/emoji-sequence-drawn-whole
#[test]
fn colour_emoji_are_the_ones_qt_draws_in_colour() {
    if !emoji_font::FOLLOWS_FONTCONFIG {
        return;
    }
    if std::env::var_os(CHILD).is_some() {
        compare();
        return;
    }
    if let Some(missing) = FONTS.iter().find(|f| !Path::new(f).exists()) {
        eprintln!(
            "skipped: {missing} is not installed (fonts-dejavu-core, fonts-noto-color-emoji)"
        );
        return;
    }
    let conf = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../oracle/emoji_fonts/fonts.conf");
    let status = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "colour_emoji_are_the_ones_qt_draws_in_colour",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(CHILD, "1")
        .env("FONTCONFIG_FILE", conf)
        .status()
        .unwrap();
    assert!(status.success(), "the comparison failed (output above)");
}

fn compare() {
    // The window's fonts: fontconfig's fallback chain when `fc-match` runs
    // (`emoji_font::install`), else the colour font in front of the bundled
    // symbols.
    let fonts = match emoji_font::fontconfig_fallbacks() {
        Some(chain) => theme::fonts_with_fallbacks(chain),
        None => theme::fonts_with_colour_emoji(
            emoji_font::find().expect("Noto Color Emoji under oracle/emoji_fonts/fonts.conf"),
        ),
    };
    let ctx = egui::Context::default();
    ctx.set_fonts(fonts);
    let mut out = ctx.run_ui(Default::default(), |_ui| {});
    out.textures_delta.clear();
    let mut errors = Vec::new();
    let cases = golden();
    assert!(
        cases.len() > 100,
        "{} graphemes in the golden file",
        cases.len()
    );
    for case in &cases {
        let galley = ctx.fonts_mut(|f| {
            f.layout_no_wrap(
                text(&case.points),
                FontId::new(12.0, FontFamily::Proportional),
                egui::Color32::WHITE,
            )
        });
        let glyphs: Vec<_> = galley
            .rows
            .iter()
            .flat_map(|row| row.glyphs.iter())
            .filter(|g| g.uv_rect.size != egui::Vec2::ZERO)
            .collect();
        let colour = glyphs.iter().any(|g| g.is_color);
        if colour != case.colour {
            errors.push(format!(
                "{} ({}): {} in the client, {} in Qt",
                case.points,
                text(&case.points),
                if colour { "colour" } else { "black and white" },
                if case.colour {
                    "colour"
                } else {
                    "black and white"
                },
            ));
        }
        let expected = if QT_DRAWS_PARTS.contains(&case.points.as_str()) {
            1
        } else {
            case.glyphs
        };
        if glyphs.len() != expected {
            errors.push(format!(
                "{} ({}): {} glyphs, expected {expected}",
                case.points,
                text(&case.points),
                glyphs.len()
            ));
        }
    }
    assert!(errors.is_empty(), "{}", errors.join("\n"));
}

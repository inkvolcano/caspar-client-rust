//! Which font each symbol the panels draw comes from, against Qt's
//! fontconfig fallback in the C++ client (item 377 leftovers).
//!
//! `oracle/emoji_fonts/build.sh` lays out every character of `symbols.txt`
//! in Qt with several fallback fonts (`symbols.conf`: Inter, DejaVu Sans,
//! FreeFont, Unifont, Noto Color Emoji) and records the family each is
//! drawn from (`golden/emoji_fonts/qt_families.txt`). This test takes the
//! window's fallback chain ([`emoji_font::fontconfig_order`], `fc-match -s`)
//! under the same fontconfig file and finds the first font in it with each
//! character, as epaint does, and checks the window's font families put that
//! chain straight after the client's own faces.
//!
//! The fontconfig file has to be in place before fontconfig starts, so the
//! test runs itself again in a child process with `FONTCONFIG_FILE` set. It
//! is skipped on machines without the fonts or `fc-match`, and off Linux.

#![allow(
    clippy::disallowed_methods,
    reason = "tests may wait for threads, servers and clocks"
)]

use std::path::Path;
use std::process::Command;

use caspar_ui::{emoji_font, theme};
use eframe::egui::FontFamily;

const GOLDEN: &str = include_str!("golden/emoji_fonts/qt_families.txt");

/// The font directories `oracle/emoji_fonts/symbols.conf` gives fontconfig.
const FONT_DIRS: [&str; 5] = [
    "/usr/share/fonts/opentype/inter",
    "/usr/share/fonts/truetype/dejavu",
    "/usr/share/fonts/truetype/freefont",
    "/usr/share/fonts/opentype/unifont",
    "/usr/share/fonts/truetype/noto",
];

/// Set in the child process that runs the comparison.
const CHILD: &str = "CASPAR_FALLBACK_FONTS_CHILD";

#[test]
fn each_symbol_comes_from_the_font_qt_takes_it_from() {
    if !emoji_font::FOLLOWS_FONTCONFIG {
        return;
    }
    if std::env::var_os(CHILD).is_some() {
        compare();
        return;
    }
    if let Some(missing) = FONT_DIRS.iter().find(|d| !Path::new(d).is_dir()) {
        eprintln!(
            "skipped: {missing} is not installed (fonts-inter, fonts-dejavu-core, \
             fonts-freefont-ttf, fonts-unifont, fonts-noto-color-emoji)"
        );
        return;
    }
    if Command::new("fc-match").arg("--version").output().is_err() {
        eprintln!("skipped: no fc-match (fontconfig)");
        return;
    }
    let conf = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../oracle/emoji_fonts/symbols.conf");
    let status = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "each_symbol_comes_from_the_font_qt_takes_it_from",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(CHILD, "1")
        .env("FONTCONFIG_FILE", conf)
        .status()
        .unwrap();
    assert!(status.success(), "the comparison failed (output above)");
}

/// Does font `index` of `bytes` have a glyph for `c`?
fn has(bytes: &[u8], index: u32, c: char) -> bool {
    use read_fonts::{FontRef, TableProvider};
    FontRef::from_index(bytes, index)
        .ok()
        .and_then(|font| font.cmap().ok())
        .is_some_and(|cmap| cmap.map_codepoint(c).is_some_and(|g| g.to_u32() != 0))
}

fn compare() {
    let order = emoji_font::fontconfig_order().expect("fc-match -s under symbols.conf");
    let chain = emoji_font::fontconfig_fallbacks().expect("the fallback fonts");
    let names: Vec<String> = chain.iter().map(|(name, _)| name.clone()).collect();
    let families: Vec<String> = order.iter().map(|e| e.family.clone()).collect();
    assert_eq!(
        names,
        families
            .iter()
            .map(|f| emoji_font::fallback_name(f))
            .collect::<Vec<_>>()
    );

    // The chain sits straight after the face in every proportional family.
    let fonts = theme::fonts_with_fallbacks(chain);
    let proportional = &fonts.families[&FontFamily::Proportional];
    assert_eq!(proportional[1..=names.len()], names[..], "{proportional:?}");
    let body = &fonts.font_data[&proportional[0]];

    let mut errors = Vec::new();
    let mut checked = 0;
    for line in GOLDEN.lines() {
        let Some(rest) = line.strip_prefix("f ") else {
            continue;
        };
        let (point, qt) = rest.split_once(' ').unwrap();
        let c = char::from_u32(u32::from_str_radix(point, 16).unwrap()).unwrap();
        assert!(
            !has(body.bytes(), body.index, c),
            "{c} is in the client's own face"
        );
        let ours = names
            .iter()
            .zip(&families)
            .find(|(name, _)| {
                let data = &fonts.font_data[*name];
                has(data.bytes(), data.index, c)
            })
            .map_or("(bundled)", |(_, family)| family.as_str());
        checked += 1;
        if ours != qt {
            errors.push(format!("{c} U+{point}: Qt {qt}, window {ours}"));
        }
    }
    assert!(checked > 40, "{checked} symbols in the golden file");
    assert!(errors.is_empty(), "{}", errors.join("\n"));
}

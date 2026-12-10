//! Item 274: Japanese, Chinese and Korean text draws with the system's own
//! font, as Qt falls back through the system fonts.
//!
//! The window gets eframe's system font provider (the `system_fonts`
//! feature): when no installed font (Open Sans, the symbol fonts, egui's
//! own) has a character, the operating system's fallback picks one
//! (DirectWrite, CoreText or fontconfig, by script and system locale), the
//! file is memory-mapped and appended to the chain. Nothing is looked up
//! for text the bundled fonts cover, so Latin text measures as before.
//!
//! Here the provider is installed by hand on a headless context. A machine
//! with no CJK font at all (a bare CI image) shows boxes, as Qt does; the
//! test says so and checks the rest.

#![allow(
    clippy::disallowed_methods,
    reason = "a test asks fontconfig for fonts; no window runs here"
)]

use std::sync::Arc;

use eframe::egui::{self, FontFamily, FontId};

/// Labels as a show has them: a Japanese caption, a Chinese one, a Korean
/// one and a mixed Library clip name.
const LABELS: [&str; 4] = [
    "テロップ 1",
    "字幕：开场",
    "한국어 자막",
    "OPENER/タイトル_v2",
];

fn context(provider: bool) -> egui::Context {
    let ctx = egui::Context::default();
    ctx.set_fonts(caspar_ui::theme::fonts());
    if provider {
        ctx.add_font_provider(Arc::new(
            egui_system_font_provider::SystemFontProvider::new().with_locale(Some("ja")),
        ));
    }
    let mut out = ctx.run_ui(Default::default(), |_ui| {});
    out.textures_delta.clear();
    ctx
}

/// Lays `text` out the way a label does, in a frame, and returns its width.
fn width(ctx: &egui::Context, text: &str) -> f32 {
    let mut width = 0.0;
    let mut out = ctx.run_ui(Default::default(), |ui| {
        let galley = ui.painter().layout_no_wrap(
            text.to_string(),
            FontId::new(12.0, FontFamily::Proportional),
            egui::Color32::WHITE,
        );
        width = galley.size().x;
    });
    out.textures_delta.clear();
    width
}

fn missing(ctx: &egui::Context, text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_whitespace())
        .filter(|&c| {
            !ctx.fonts_mut(|f| f.has_glyph(&FontId::new(12.0, FontFamily::Proportional), c))
        })
        .collect()
}

/// The fontconfig language each label needs a font for.
const LANGUAGES: [&str; 4] = ["ja", "zh-cn", "ko", "ja"];

/// Whether this machine has a font for `lang`: fontconfig's answer on
/// Linux. Windows and macOS have one for each.
fn system_has(lang: &str) -> bool {
    if !cfg!(target_os = "linux") {
        return true;
    }
    std::process::Command::new("fc-list")
        .arg(format!(":lang={lang}"))
        .output()
        .is_ok_and(|out| !out.stdout.is_empty())
}

#[test]
fn bundled_fonts_alone_have_no_cjk() {
    let ctx = context(false);
    for label in LABELS {
        width(&ctx, label);
    }
    assert_eq!(missing(&ctx, "テロップ"), "テロップ");
    assert_eq!(missing(&ctx, "한국어"), "한국어");
}

#[test]
fn cjk_labels_draw_with_a_system_font() {
    let ctx = context(true);
    for (label, lang) in LABELS.into_iter().zip(LANGUAGES) {
        if !system_has(lang) {
            eprintln!("no {lang} font on this machine: {label:?} draws as boxes, as in Qt");
            continue;
        }
        // Laying the text out asks the provider for what is missing.
        width(&ctx, label);
        assert_eq!(missing(&ctx, label), "", "{label}");
    }
}

#[test]
fn latin_text_measures_as_before() {
    let text = "Opening titles - CG1080I50 (main) 00:00:10:00";
    let plain = width(&context(false), text);
    let with_provider = context(true);
    // CJK first, so the system font is in the chain before the Latin text.
    width(&with_provider, LABELS[0]);
    assert_eq!(width(&with_provider, text), plain);
}

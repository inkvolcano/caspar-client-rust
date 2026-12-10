//! Text laid out as Qt 6.5 lays it out on Windows at 100 % (GDI): every glyph
//! advances a whole number of pixels and nothing is kerned (EL-12a in
//! docs/egui-limits.md, `epaint::text::whole_pixel` in `third_party/`).
//!
//! The oracle is Qt itself on a Windows 11 PC: `oracle/text_render/windows.ps1`
//! drew `tests/visual/text/samples.txt` with the client's Open Sans and wrote
//! each sample's advance and `QFontMetrics::elidedText` at 60 % of it to
//! `docs/visual/text/windows-capture/qt-windows-1-*.txt` (PR #356). This test
//! lays the same samples out with the client's fonts and checks:
//!
//! - every width is Qt's to the pixel (the line with "→" within 2 px: Qt on
//!   Windows draws that arrow from a system fallback font the client does not
//!   ship);
//! - egui's own elision (`TextWrapping::truncate`, what `Label::truncate` and
//!   the ops dialogs use) cuts every sample where Qt does, Qt's tie rule
//!   included;
//! - with the setting off, egui's fractional, kerned widths come back.

use eframe::egui::{
    self,
    epaint::text::whole_pixel,
    text::{LayoutJob, TextWrapping},
    Color32, FontId,
};

use caspar_ui::theme::{self, Weight};

const SAMPLES: &str = include_str!("../../../tests/visual/text/samples.txt");
const QT: &str = include_str!("../../../docs/visual/text/windows-capture/qt-windows-1-Flat.txt");

struct Sample {
    font: FontId,
    text: String,
    qt_width: f32,
    qt_elided: String,
}

fn samples() -> Vec<Sample> {
    let lines = SAMPLES
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'));
    let qt = QT.lines().filter(|l| !l.is_empty());
    let out: Vec<Sample> = lines
        .zip(qt)
        .map(|(sample, qt)| {
            let mut f = sample.splitn(3, '|');
            let px: f32 = f.next().unwrap().parse().unwrap();
            let face = f.next().unwrap();
            let text = f.next().unwrap().to_string();
            let (weight, italic) = match face {
                "Bold" => (Weight::Bold, false),
                "Semibold" => (Weight::Semibold, false),
                "Light" => (Weight::Light, false),
                "Italic" => (theme::body_weight(), true),
                _ => (theme::body_weight(), false),
            };
            let cols: Vec<&str> = qt.split('\t').collect();
            Sample {
                font: FontId::new(px, theme::family(weight, italic)),
                text,
                qt_width: cols[0].parse().unwrap(),
                qt_elided: cols[7].to_string(),
            }
        })
        .collect();
    assert_eq!(out.len(), 16, "samples.txt and the Qt capture line up");
    out
}

fn context() -> egui::Context {
    let ctx = egui::Context::default();
    ctx.set_fonts(theme::fonts());
    // Hinted, as the client draws on Windows (theme::font_hinting).
    ctx.all_styles_mut(|style| style.visuals.text_options.font_hinting = true);
    let mut out = ctx.run_ui(Default::default(), |_ui| {});
    out.textures_delta.clear();
    ctx
}

fn width(ctx: &egui::Context, s: &Sample) -> f32 {
    ctx.fonts_mut(|f| {
        f.layout_no_wrap(s.text.clone(), s.font.clone(), Color32::WHITE)
            .size()
            .x
    })
}

/// egui's own elision at Qt's elision width (`text_render.cpp`: 60 % of the
/// advance, in whole pixels).
fn elided(ctx: &egui::Context, s: &Sample) -> String {
    let mut job = LayoutJob::simple_singleline(s.text.clone(), s.font.clone(), Color32::WHITE);
    job.wrap = TextWrapping::truncate_at_width((s.qt_width * 0.6).trunc());
    let galley = ctx.fonts_mut(|f| f.layout_job(job));
    galley
        .rows
        .iter()
        .flat_map(|r| r.glyphs.iter().map(|g| g.chr))
        .collect()
}

// One test: the setting is global to the process.
#[test]
fn gdi_widths_and_elision_match_qt_on_windows() {
    let samples = samples();
    let ctx = context();

    whole_pixel::set_whole_pixel_advances(true);
    let mut failures = Vec::new();
    for s in &samples {
        let w = width(&ctx, s);
        let tolerance = if s.text.contains('→') { 2.0 } else { 0.0 };
        if (w - s.qt_width).abs() > tolerance || w.fract() != 0.0 {
            failures.push(format!("width {w} vs Qt {}: {}", s.qt_width, s.text));
        }
        let e = elided(&ctx, s);
        if e != s.qt_elided {
            failures.push(format!("elided {e:?} vs Qt {:?}", s.qt_elided));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));

    // No kerning: a kerned pair is as wide as its two letters apart.
    let font = FontId::new(14.0, theme::family(theme::body_weight(), false));
    let w = |text: &str| {
        ctx.fonts_mut(|f| {
            f.layout_no_wrap(text.into(), font.clone(), Color32::WHITE)
                .size()
                .x
        })
    };
    for pair in ["To", "Te", "AV", "Wo"] {
        let (a, b) = pair.split_at(1);
        assert_eq!(w(pair), w(a) + w(b), "{pair} is not kerned under GDI");
    }

    // Off again (other platforms, scaled screens): fractions and kerning.
    whole_pixel::set_whole_pixel_advances(false);
    let fractional = samples
        .iter()
        .filter(|s| width(&ctx, s).fract() != 0.0)
        .count();
    assert!(fractional >= 12, "only {fractional} fractional widths");
    assert!(w("To") < w("T") + w("o"), "Open Sans kerns To");
}

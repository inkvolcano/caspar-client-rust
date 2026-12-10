//! The whole window drawn at 100%, 150% and 200%: Qt 6 lays a window out in
//! device-independent pixels, so the same window size gives the same layout
//! at any scale, only sharper. egui's points are the same unit, so every
//! piece of text must land in the same place (to within pixel rounding) and
//! none may go missing at a higher scale.
//!
//! This renders the real shell (demo rundown, schema-default layout) without
//! a window and compares the text it paints. Screenshots of the same thing
//! on a real X server: tools/screens/shots.sh.

use caspar_ui::config::Config;
use caspar_ui::{CasparApp, Options};
use eframe::egui::{Context, Pos2, RawInput, Rect, Shape, Vec2, ViewportId};
use std::collections::BTreeMap;

const WINDOW: Vec2 = Vec2::new(1460.0, 950.0);

/// Every text the shell paints, with where (in points), after a few frames.
fn texts_at(pixels_per_point: f32) -> BTreeMap<String, Vec<(Rect, bool)>> {
    let ctx = Context::default();
    let cc = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = CasparApp::new(
        &cc,
        Options {
            config: Some(Config::schema_defaults()),
            demo: true,
            ..Default::default()
        },
    );
    let mut frame = eframe::Frame::_new_kittest();
    let mut texts = BTreeMap::new();
    for _ in 0..4 {
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, WINDOW)),
            ..Default::default()
        };
        let info = input.viewports.entry(ViewportId::ROOT).or_default();
        info.native_pixels_per_point = Some(pixels_per_point);
        info.monitor_size = Some(Vec2::new(1920.0, 1080.0));
        info.inner_rect = Some(Rect::from_min_size(Pos2::ZERO, WINDOW));
        let mut out = ctx.run_ui(input, |ui| {
            eframe::App::logic(&mut app, ui.ctx(), &mut frame);
            eframe::App::ui(&mut app, ui, &mut frame)
        });
        out.textures_delta.clear();
        assert_eq!(out.pixels_per_point, pixels_per_point);
        texts.clear();
        for clipped in &out.shapes {
            collect(&clipped.shape, clipped.clip_rect, &mut texts);
        }
    }
    texts
}

/// How far inside its clip a text must be to count as surely visible: a
/// panel cut by the window's bottom edge can show a row at one scale and
/// hide it at another, as rows drift by up to [`DRIFT`] points.
const EDGE: f32 = DRIFT + 1.0;

/// The most a text may move between scales (see the test). The panels that
/// size to what they drew (Server Status, Activity) are a few points taller
/// at 150 %, each of their text rows rounded up to whole device pixels, and
/// as in Qt's box layout they keep that height (their minimum is what they
/// drew), so the panels under them move down by the sum: 5 points for the
/// Trigger Banks under a two-server Server Status.
const DRIFT: f32 = 6.0;

/// Whether a text is well inside its clip ([`EDGE`]): every place it was
/// drawn.
fn inside(rects: &[(Rect, bool)]) -> bool {
    rects.iter().all(|(_, inner)| *inner)
}

fn collect(shape: &Shape, clip: Rect, texts: &mut BTreeMap<String, Vec<(Rect, bool)>>) {
    match shape {
        Shape::Vec(shapes) => shapes.iter().for_each(|s| collect(s, clip, texts)),
        Shape::Text(t) => {
            let text = t.galley.text().trim().to_string();
            let rect = t.galley.rect.translate(t.pos.to_vec2());
            // Only what is actually visible: the middle of the text inside
            // its clip, so a line cut by the window's edge does not count at
            // one scale and not the other for a fraction of a point.
            if !text.is_empty() && clip.contains(rect.center()) {
                let inner = clip.shrink(EDGE).contains(rect.center());
                texts.entry(text).or_default().push((rect, inner));
            }
        }
        _ => {}
    }
}

#[test]
fn the_window_lays_out_the_same_at_100_150_and_200_percent() {
    // No X server or compositor: the window falls back to the monitor size
    // egui reports, the same in points at every scale.
    for var in ["DISPLAY", "WAYLAND_DISPLAY", "WAYLAND_SOCKET"] {
        std::env::remove_var(var);
    }
    let base = texts_at(1.0);
    assert!(
        base.len() > 40,
        "the shell painted only {} texts: {:?}",
        base.len(),
        base.keys().collect::<Vec<_>>()
    );
    for scale in [1.5f32, 2.0] {
        let scaled = texts_at(scale);
        // A text at the very edge of a cut panel may show at one scale
        // only; anything further in must show at both.
        let missing: Vec<_> = base
            .iter()
            .filter(|(k, r)| inside(r) && !scaled.contains_key(*k))
            .map(|(k, _)| k)
            .collect();
        assert!(missing.is_empty(), "{scale}: missing {missing:?}");
        let extra: Vec<_> = scaled
            .iter()
            .filter(|(k, r)| inside(r) && !base.contains_key(*k))
            .map(|(k, _)| k)
            .collect();
        assert!(extra.is_empty(), "{scale}: new texts {extra:?}");
        let mut worst = (0.0f32, String::new());
        for (text, rects) in &base {
            let Some(other) = scaled.get(text) else {
                continue;
            };
            if !(inside(rects) && inside(other)) {
                continue;
            }
            assert_eq!(
                rects.len(),
                other.len(),
                "{scale}: {text:?} drawn a different number of times"
            );
            for ((a, _), (b, _)) in rects.iter().zip(other) {
                let moved = (a.min - b.min).length();
                if moved > worst.0 {
                    worst = (moved, text.clone());
                }
                // Glyph advances are rounded to whole device pixels, so a
                // long line can come out a little narrower or wider.
                let width_change = (a.width() - b.width()).abs();
                assert!(
                    width_change <= 2.0 + a.width() * 0.03,
                    "{scale}: {text:?} is {} wide at 100% and {} here",
                    a.width(),
                    b.width()
                );
            }
        }
        eprintln!(
            "{scale}: {} texts, most moved {:?} by {}",
            scaled.len(),
            worst.1,
            worst.0
        );
        // Every row snaps to whole device pixels on its own, so the further
        // down a panel a text sits, the more it can drift. The Server Status
        // and Activity panels are sized to what they drew, so the panels
        // under them move with their rounding too.
        assert!(
            worst.0 <= DRIFT,
            "{scale}: {:?} moved {} points",
            worst.1,
            worst.0
        );
    }
}

//! The theme against what the original paints: golden files written by
//! `oracle/theme/build.sh`, which runs the C++ client's own Global.h,
//! ChannelBadge.h and stylesheets through Qt 6.

use caspar_ui::color::Rgba;
use caspar_ui::theme::channel::{from_hsl_f, name_rgb, ChannelColors};
use caspar_ui::theme::{semantic, Palette, Theme};

fn golden(name: &str) -> String {
    let path = format!("{}/tests/golden/theme/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

#[test]
fn from_hsl_f_matches_qcolor() {
    let mut checked = 0;
    for line in golden("hsl.golden").lines() {
        let f: Vec<&str> = line.split(' ').collect();
        let (h, s, l): (f64, f64, f64) = (
            f[0].parse().unwrap(),
            f[1].parse().unwrap(),
            f[2].parse().unwrap(),
        );
        let want = Rgba::opaque(
            f[3].parse().unwrap(),
            f[4].parse().unwrap(),
            f[5].parse().unwrap(),
        );
        assert_eq!(from_hsl_f(h, s, l), want, "fromHslF({h}, {s}, {l})");
        checked += 1;
    }
    assert!(checked > 3000);
}

#[test]
fn channel_badges_match_the_original() {
    let text = golden("channels.golden");
    let mut checked = 0;
    let mut it = text.lines();
    while let Some(line) = it.next() {
        let f: Vec<&str> = line.split(' ').collect();
        let colors = ChannelColors {
            angle: f[0].parse().unwrap(),
            offset: f[1].parse().unwrap(),
            saturation: f[2].parse().unwrap(),
            lightness: f[3].parse().unwrap(),
        };
        let ch: i32 = f[4].parse().unwrap();
        let hue: f64 = f[5].parse().unwrap();
        assert_eq!(colors.hue(ch), hue, "hue({ch}) with {colors:?}");
        assert_eq!(
            name_rgb(colors.badge(ch)),
            f[6],
            "badge({ch}) with {colors:?}"
        );
        assert_eq!(
            name_rgb(colors.active(ch)),
            f[7],
            "active({ch}) with {colors:?}"
        );

        let style = it.next().unwrap();
        let (prefix, css) = style.split_at(format!("style {ch} ").len());
        assert_eq!(prefix, format!("style {ch} "));
        assert_eq!(colors.badge_style(ch, ch % 2 == 1), css);
        checked += 1;
    }
    assert_eq!(checked, 4 * 64);
}

#[test]
fn semantic_constants_match_global_h() {
    let text = golden("semantic.golden");
    let mut lines = text.lines();
    for c in semantic::ALL {
        assert_eq!(
            lines.next(),
            Some(format!("{}={}", c.constant, c.value).as_str())
        );
    }
    assert_eq!(
        lines.next(),
        Some(
            format!(
                "Stylesheet::DEFAULT_BORDER_COLOR={}",
                semantic::DEFAULT_BORDER_COLOR
            )
            .as_str()
        )
    );
    assert_eq!(lines.next(), None);
}

/// `c` composited over `under` the way Qt's raster engine blends a
/// translucent fill (8-bit source-over).
fn over(c: Rgba, under: Rgba) -> [i32; 3] {
    let a = i32::from(c.a);
    let mix = |s: u8, d: u8| (i32::from(s) * a + i32::from(d) * (255 - a) + 127) / 255;
    [mix(c.r, under.r), mix(c.g, under.g), mix(c.b, under.b)]
}

// difference: ui/gradients-egui-widgets-flat
#[test]
fn palettes_match_what_qt_paints() {
    let nothing = Rgba::new(0, 0, 0, 0);
    for theme in Theme::ALL {
        let p: Palette = theme.palette();
        let sheet = Theme::stylesheet_for(theme, "Linux");
        let text = golden(&format!("{}.golden", theme.name()));
        for line in text.lines() {
            let f: Vec<&str> = line.split(' ').collect();
            let qt = [
                f[1].parse::<i32>().unwrap(),
                f[2].parse().unwrap(),
                f[3].parse().unwrap(),
            ];
            // The widget each field was sampled from, the colour under it in
            // the grab, and the rule whose brush may be a gradient.
            let (ours, under, rule) = match f[0] {
                "window" => (p.window, nothing, "QWidget"),
                "dialog" => (p.dialog, nothing, "QDialog"),
                "selection" => (p.selection, p.base, "QTreeWidget::item:selected"),
                "base" => (p.base, nothing, "QTreeWidget"),
                "line_edit" => (p.line_edit, nothing, "QLineEdit"),
                "button" => (p.button, nothing, "QPushButton"),
                "tab_selected" => (p.tab_selected, nothing, "QTabBar::tab:selected"),
                "tab" => (p.tab, nothing, "QTabBar::tab"),
                "menu" => (p.menu, nothing, "QMenu"),
                "scroll_handle" => (p.scroll_handle, nothing, "QScrollBar::handle:vertical"),
                other => panic!("unknown field {other}"),
            };
            let got = if ours.a == 0 {
                [0, 0, 0]
            } else {
                over(ours, under)
            };
            // A gradient is sampled one pixel off its exact middle; a solid
            // fill has to be exact.
            let gradient = sheet
                .fill(rule, "background-color")
                .is_some_and(|fill| fill.is_gradient());
            let tolerance = if gradient { 1 } else { 0 };
            for i in 0..3 {
                assert!(
                    (got[i] - qt[i]).abs() <= tolerance,
                    "{} {}: ours {got:?}, Qt painted {qt:?}",
                    theme.name(),
                    f[0]
                );
            }
        }
    }
}

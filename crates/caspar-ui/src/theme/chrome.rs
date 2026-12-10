//! The theme's scroll bars, tooltips and item-view rows for
//! [`caspar_common::qt_chrome`], read from the same `QScrollBar`,
//! `QToolTip` and `QTreeWidget::item` rules the original applies.
//!
//! What the sheets leave to Qt (the tip label's palette, Fusion's hover and
//! focus panels in item views) is the value `oracle/qt_chrome` measured;
//! each says so.

use caspar_common::qt_chrome::{BarLook, Brush, Chrome, QtBox, RowLook, TipLook};
use eframe::egui::Color32;

use super::qss::{Fill, Stylesheet};
use super::{Palette, Theme};
use crate::color::{Rgba, ToColor32 as _};

fn rgba(c: Rgba) -> [u8; 4] {
    [c.r, c.g, c.b, c.a]
}

fn brush(fill: Option<Fill>) -> Brush {
    match fill {
        None => Brush::None,
        Some(Fill::Solid(c)) if c.a == 0 => Brush::None,
        Some(Fill::Solid(c)) => Brush::Solid(rgba(c)),
        Some(Fill::Linear { start, end, stops }) => Brush::Linear {
            start,
            end,
            stops: stops.into_iter().map(|(p, c)| (p, rgba(c))).collect(),
        },
    }
}

/// Every declaration for any of `selectors`, in the order Qt cascades them.
fn declarations<'a>(sheet: &'a Stylesheet, selectors: &[&str]) -> Vec<(&'a str, &'a str)> {
    let wanted: Vec<String> = selectors
        .iter()
        .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect();
    let mut out = Vec::new();
    for rule in &sheet.rules {
        if rule.selectors.iter().any(|s| wanted.contains(s)) {
            for (k, v) in &rule.declarations {
                out.push((k.as_str(), v.as_str()));
            }
        }
    }
    out
}

/// The box `selectors` describe (least specific first).
pub fn qt_box(sheet: &Stylesheet, selectors: &[&str]) -> QtBox {
    let mut b = QtBox::default();
    let mut solid = false;
    let mut fill = None;
    for (k, v) in declarations(sheet, selectors) {
        let px = || super::qss::parse_px(v).unwrap_or(0.0);
        match k {
            "background-color" | "background" => fill = super::qss::parse_fill(v),
            "border-style" => solid = v.trim() == "solid",
            "border-color" => {
                if let Some(c) = qtcompat::color::from_style_sheet(v) {
                    b.border_color = rgba(c);
                }
            }
            "border-width" => b.border = [px(); 4],
            "border-top-width" => b.border[0] = px(),
            "border-right-width" => b.border[1] = px(),
            "border-bottom-width" => b.border[2] = px(),
            "border-left-width" => b.border[3] = px(),
            "border-radius" => b.radius = px(),
            _ => {}
        }
    }
    if !solid {
        b.border = [0.0; 4];
    }
    b.fill = brush(fill);
    b
}

fn bar_look(sheet: &Stylesheet, vertical: bool) -> BarLook {
    let o = if vertical { "vertical" } else { "horizontal" };
    let bar_sel = format!("QScrollBar:{o}");
    let bar = qt_box(sheet, &["QScrollBar", &bar_sel]);
    let page = qt_box(
        sheet,
        &["QScrollBar::add-page", &format!("QScrollBar::add-page:{o}")],
    );
    let handle_sel = format!("QScrollBar::handle:{o}");
    let handle = qt_box(sheet, &["QScrollBar::handle", &handle_sel]);
    let (size_prop, min_prop) = if vertical {
        ("width", "min-height")
    } else {
        ("height", "min-width")
    };
    let extent = sheet.px(&bar_sel, size_prop).unwrap_or(16.0);
    let along = if vertical {
        handle.border[0] + handle.border[2]
    } else {
        handle.border[1] + handle.border[3]
    };
    let handle_min = sheet.px(&handle_sel, min_prop).unwrap_or(0.0) + along;
    // The hidden arrows are as long as the bar is thick plus the bar's
    // border across it (16 + 1 in Flat, 12 in Curve and Light), measured.
    let across = if vertical {
        bar.border[1] + bar.border[3]
    } else {
        bar.border[0] + bar.border[2]
    };
    BarLook {
        extent,
        arrow: extent + across,
        bar,
        page,
        handle,
        handle_min,
    }
}

/// Fusion's focus panel (fill at the top, fill at the bottom, outline) on
/// the theme's view background, as `oracle/qt_chrome` measured it (Qt 6.4):
/// Fusion paints it from the palette's highlight, which no sheet sets.
fn focus_panel(theme: Theme) -> (Color32, Color32, Color32) {
    match theme {
        Theme::Flat => (
            Color32::from_gray(25),
            Color32::from_gray(25),
            Color32::from_gray(18),
        ),
        Theme::Curve => (
            Color32::from_gray(61),
            Color32::from_gray(57),
            Color32::from_gray(57),
        ),
        Theme::Light => (
            Color32::from_rgb(251, 253, 254),
            Color32::from_rgb(242, 244, 247),
            Color32::from_rgb(210, 214, 222),
        ),
    }
}

/// The colour a translucent rule paints over `under`.
fn over(c: Rgba, under: Rgba) -> Color32 {
    let a = f32::from(c.a) / 255.0;
    let m = |x: u8, y: u8| (f32::from(x) * a + f32::from(y) * (1.0 - a)).round() as u8;
    Color32::from_rgb(m(c.r, under.r), m(c.g, under.g), m(c.b, under.b))
}

/// The look of a theme's scroll bars, tooltips and rows.
pub fn chrome(theme: Theme, palette: &Palette, font_px: f32) -> Chrome {
    chrome_from(theme, theme.stylesheet(), palette, font_px)
}

/// [`chrome`] from a given sheet (another platform's, in tests).
pub fn chrome_from(theme: Theme, sheet: &Stylesheet, palette: &Palette, font_px: f32) -> Chrome {
    let tip_px = sheet.px("QToolTip", "font-size").unwrap_or(11.0);
    let base = palette.base;
    let sel = sheet
        .fill("QTreeWidget::item:selected", "background-color")
        .map_or(palette.selection, |f| f.representative());
    let table_sel = sheet
        .fill("QTableWidget::item:selected", "background-color")
        .map_or(sel, |f| f.representative());
    let (top, bottom, line) = focus_panel(theme);
    Chrome {
        scroll_v: bar_look(sheet, true),
        scroll_h: bar_look(sheet, false),
        tip: TipLook::platform(tip_px),
        rows: RowLook {
            tree_hover: None,
            list_hover: Some(top),
            selection: over(sel, base),
            table_selection: over(table_sel, base),
            selected_text: sheet
                .color("QTreeWidget::item:selected", "color")
                .map_or(palette.selected_text.to_color32(), |c| c.to_color32()),
            focus_fill_top: top,
            focus_fill_bottom: bottom,
            focus_line: line,
            // Qt's line height for the font: round(1.0688 px) + round(0.293 px)
            row_height: (font_px * 1.0688).round() + (font_px * 0.293).round(),
        },
    }
}

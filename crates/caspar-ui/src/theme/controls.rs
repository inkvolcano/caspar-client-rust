//! The theme's spin boxes, combo boxes, check boxes and push buttons, read
//! from its style sheet for [`caspar_widgets`].
//!
//! Qt matches a type selector against subclasses too, so a `QSpinBox` takes
//! the `QWidget` rule's `border-color` and `border-radius` unless its own rule
//! sets them; the lookups below fall back the same way.

use caspar_widgets::{
    Brush, ButtonStyle, ControlStyle, FieldStyle, IndicatorStyle, SliderStyle, SubButtonStyle,
};
use eframe::egui::Color32;

use crate::color::ToColor32;

use super::qss::{Fill, Stylesheet};
use super::Theme;

/// The brush a `background-color` paints: `None` for transparent. A
/// gradient becomes its colours at the widget's top and bottom edge (the
/// sheets only use vertical two-stop gradients for controls).
pub fn brush(fill: &Fill) -> Option<Brush> {
    match fill {
        Fill::Solid(c) => (c.a > 0).then(|| Brush::Solid((*c).to_color32())),
        Fill::Linear { start, end, .. } => {
            let t = |y: f32| {
                let axis = [end[0] - start[0], end[1] - start[1]];
                let len2 = axis[0] * axis[0] + axis[1] * axis[1];
                if len2 <= f32::EPSILON {
                    0.0
                } else {
                    (((0.5 - start[0]) * axis[0] + (y - start[1]) * axis[1]) / len2).clamp(0.0, 1.0)
                }
            };
            Some(Brush::Vertical {
                top: fill.at(t(0.0)).to_color32(),
                bottom: fill.at(t(1.0)).to_color32(),
            })
        }
    }
}

fn fill_of(sheet: &Stylesheet, selector: &str) -> Option<Brush> {
    sheet
        .fill(selector, "background-color")
        .as_ref()
        .and_then(brush)
}

fn colour(sheet: &Stylesheet, selectors: &[&str], property: &str, fallback: Color32) -> Color32 {
    selectors
        .iter()
        .find_map(|s| sheet.color(s, property))
        .map_or(fallback, |c| c.to_color32())
}

fn px(sheet: &Stylesheet, selectors: &[&str], property: &str) -> Option<f32> {
    selectors.iter().find_map(|s| sheet.px(s, property))
}

/// A field (`QSpinBox`, `QComboBox`).
fn field(sheet: &Stylesheet, widget: &str) -> FieldStyle {
    FieldStyle {
        background: fill_of(sheet, widget),
        hover_background: fill_of(sheet, &format!("{widget}:hover")),
        disabled_background: fill_of(sheet, &format!("{widget}:disabled")),
        border: colour(
            sheet,
            &[widget, "QWidget"],
            "border-color",
            Color32::TRANSPARENT,
        ),
        radius: px(sheet, &[widget, "QWidget"], "border-radius").unwrap_or(0.0),
        padding_left: px(sheet, &[widget], "padding-left").unwrap_or(0.0),
    }
}

/// The controls of `theme`.
pub fn control_style(theme: Theme) -> ControlStyle {
    from_stylesheet(theme.stylesheet(), theme)
}

/// The controls a style sheet describes. `theme` only decides the arrow and
/// tick colour on Light (see DIFFERENCES.md).
pub fn from_stylesheet(sheet: &Stylesheet, theme: Theme) -> ControlStyle {
    let spin = field(sheet, "QSpinBox");
    let up = "QSpinBox::up-button";
    let down = "QSpinBox::down-button";
    let spin_buttons = SubButtonStyle {
        background: fill_of(sheet, up),
        hover_background: fill_of(sheet, &format!("{up}:hover")),
        border: colour(
            sheet,
            &[up, "QSpinBox", "QWidget"],
            "border-color",
            spin.border,
        ),
        left_line: px(sheet, &[up], "border-left-width").unwrap_or(0.0) > 0.0,
        middle_line: px(sheet, &[up], "border-bottom-width").unwrap_or(0.0) > 0.0
            || px(sheet, &[down], "border-top-width").unwrap_or(0.0) > 0.0,
    };
    let combo = field(sheet, "QComboBox");
    let dd = "QComboBox::drop-down";
    let drop_down = SubButtonStyle {
        background: fill_of(sheet, dd),
        hover_background: fill_of(sheet, &format!("{dd}:hover")),
        border: colour(
            sheet,
            &[dd],
            "border-left-color",
            colour(sheet, &[dd], "border-color", combo.border),
        ),
        left_line: px(sheet, &[dd], "border-left-width").unwrap_or(0.0) > 0.0,
        middle_line: false,
    };
    let text = colour(sheet, &["QWidget"], "color", Color32::WHITE);
    // The original images are near white, and Light's indicator and fields
    // are white: drawn as they are they would not show (the C++ CMake builds
    // never style Light at all, known issue 51). Light draws them in its text
    // colour instead.
    let image_tint = if theme == Theme::Light {
        text
    } else {
        Color32::WHITE
    };
    let ind = ["QCheckBox::indicator", "*::indicator"];
    let indicator = IndicatorStyle {
        background: colour(sheet, &ind, "background-color", Color32::TRANSPARENT),
        border: colour(sheet, &ind, "border-color", Color32::TRANSPARENT),
        hover_border: sheet
            .color("QCheckBox::indicator:hover", "border-color")
            .map(|c| c.to_color32()),
        tick: image_tint,
    };
    let pb = "QPushButton";
    let min_h = px(sheet, &[pb], "min-height");
    let max_h = px(sheet, &[pb], "max-height");
    let button = ButtonStyle {
        background: fill_of(sheet, pb),
        hover_background: fill_of(sheet, "QPushButton:hover"),
        pressed_background: fill_of(sheet, "QPushButton:pressed"),
        disabled_background: fill_of(sheet, "QPushButton:disabled"),
        border: colour(
            sheet,
            &[pb, "QWidget"],
            "border-color",
            Color32::TRANSPARENT,
        ),
        hover_border: sheet
            .color("QPushButton:hover", "border-color")
            .map(|c| c.to_color32()),
        radius: px(sheet, &[pb, "QWidget"], "border-radius").unwrap_or(0.0),
        padding_x: px(sheet, &[pb], "padding-left").unwrap_or(0.0),
        padding_top: px(sheet, &[pb], "padding-top").unwrap_or(0.0),
        padding_bottom: px(sheet, &[pb], "padding-bottom").unwrap_or(0.0),
        content_height: match (min_h, max_h) {
            (Some(a), Some(b)) if a == b => Some(a),
            _ => None,
        },
        min_width: px(sheet, &[pb], "min-width").unwrap_or(0.0),
    };
    let slider = SliderStyle {
        groove: fill_of(sheet, "QSlider::groove"),
        groove_border: colour(
            sheet,
            &["QSlider::groove"],
            "border-color",
            Color32::TRANSPARENT,
        ),
        sub_page: fill_of(sheet, "QSlider::sub-page"),
        add_page: fill_of(sheet, "QSlider::add-page"),
        page_border: colour(
            sheet,
            &["QSlider::sub-page"],
            "border-color",
            Color32::TRANSPARENT,
        ),
        radius: px(sheet, &["QSlider::groove"], "border-radius").unwrap_or(0.0),
        groove_height: px(sheet, &["QSlider::groove:horizontal"], "height").unwrap_or(3.0),
        handle: fill_of(sheet, "QSlider::handle"),
        handle_hover: fill_of(sheet, "QSlider::handle:hover"),
        handle_border: colour(
            sheet,
            &["QSlider::handle"],
            "border-color",
            Color32::TRANSPARENT,
        ),
        handle_hover_border: sheet
            .color("QSlider::handle:hover", "border-color")
            .map(|c| c.to_color32()),
        handle_width: px(sheet, &["QSlider::handle:horizontal"], "width").unwrap_or(6.0),
        handle_margin: -px(sheet, &["QSlider::handle:horizontal"], "margin-top").unwrap_or(-6.0),
    };
    ControlStyle {
        spin,
        spin_buttons,
        combo,
        drop_down,
        indicator,
        button,
        slider,
        arrow: image_tint,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flat_reads_as_the_widgets_default() {
        assert_eq!(control_style(Theme::Flat), ControlStyle::flat());
    }

    #[test]
    fn curve_has_gradient_buttons_and_lined_drop_downs() {
        let c = control_style(Theme::Curve);
        assert_eq!(
            c.button.background,
            Some(Brush::Vertical {
                top: Color32::from_rgb(80, 80, 80),
                bottom: Color32::from_rgb(60, 60, 60),
            })
        );
        assert!(c.drop_down.left_line);
        assert_eq!(c.drop_down.border, Color32::from_rgb(42, 42, 42));
        assert!(c.spin_buttons.left_line && c.spin_buttons.middle_line);
        assert_eq!(c.spin.radius, 2.0);
        assert_eq!(c.indicator.background, Color32::from_rgb(55, 55, 55));
        assert_eq!(c.indicator.hover_border, None);
        assert_eq!(c.button.content_height, None);
    }

    #[test]
    fn light_draws_its_images_dark() {
        let c = control_style(Theme::Light);
        assert_eq!(c.indicator.background, Color32::WHITE);
        assert_eq!(c.arrow, Color32::from_rgb(34, 34, 34));
        assert_eq!(c.spin.background, Some(Brush::Solid(Color32::WHITE)));
    }
}

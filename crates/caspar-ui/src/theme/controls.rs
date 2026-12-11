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
use super::states::{look, Kind, State};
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

/// `fill`, or `None` where it is what the control already has (the style
/// keeps `None` for "no rule of its own").
fn changed(fill: Option<Brush>, already: Option<Brush>) -> Option<Brush> {
    (fill != already).then_some(fill).flatten()
}

/// The fill of `kind` in `state` by Qt's cascade; `None` is transparent.
fn state_fill(sheet: &Stylesheet, kind: Kind, state: State) -> Option<Brush> {
    look(sheet, kind, state).background.as_ref().and_then(brush)
}

/// A field (`QSpinBox`, `QComboBox`). The state fills come from the
/// cascade: Curve's spin box has no `:disabled` rule, so it keeps its fill.
fn field(sheet: &Stylesheet, widget: &str, kind: Kind) -> FieldStyle {
    let n = State::NORMAL;
    let background = state_fill(sheet, kind, n);
    FieldStyle {
        background,
        hover_background: changed(state_fill(sheet, kind, n.hovered()), background),
        disabled_background: state_fill(sheet, kind, n.disabled()),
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

/// The controls under Windows high contrast: every colour from the system
/// palette, as `theme::apply` does for the rest of the window (fills the
/// window colour, borders and arrows the text colour, hover the highlight,
/// disabled text GrayText), so their text stays readable whatever theme is
/// chosen (ui/windows-high-contrast-followed). Geometry stays the theme's.
pub fn from_palette(theme: Theme, palette: &super::Palette) -> ControlStyle {
    let fill = Some(Brush::Solid(palette.window.to_color32()));
    let face = Some(Brush::Solid(palette.button.to_color32()));
    let text = palette.text.to_color32();
    let highlight = palette.selection.to_color32();
    let mut style = control_style(theme);
    for field in [&mut style.spin, &mut style.combo] {
        field.background = fill;
        field.hover_background = None;
        field.disabled_background = None;
        field.border = text;
    }
    for sub in [&mut style.spin_buttons, &mut style.drop_down] {
        sub.background = None;
        sub.hover_background = None;
        sub.border = text;
    }
    style.indicator.background = palette.window.to_color32();
    style.indicator.border = text;
    style.indicator.hover_border = Some(highlight);
    style.indicator.tick = text;
    style.button.background = face;
    style.button.hover_background = None;
    style.button.pressed_background = None;
    style.button.disabled_background = None;
    style.button.border = text;
    style.button.hover_border = Some(highlight);
    style.arrow = text;
    style.disabled_text = palette.disabled.to_color32();
    style.focus = Some(highlight);
    style
}

/// The controls a style sheet describes. `theme` only decides the arrow and
/// tick colour on Light (see DIFFERENCES.md).
pub fn from_stylesheet(sheet: &Stylesheet, theme: Theme) -> ControlStyle {
    let spin = field(sheet, "QSpinBox", Kind::SpinBox);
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
    let combo = field(sheet, "QComboBox", Kind::ComboBox);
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
    let push_fill = state_fill(sheet, Kind::PushButton, State::NORMAL);
    let push_hover = changed(
        state_fill(sheet, Kind::PushButton, State::NORMAL.hovered()),
        push_fill,
    );
    let min_h = px(sheet, &[pb], "min-height");
    let max_h = px(sheet, &[pb], "max-height");
    let button = ButtonStyle {
        background: push_fill,
        hover_background: push_hover,
        pressed_background: changed(
            state_fill(sheet, Kind::PushButton, State::NORMAL.pressed()),
            push_hover.or(push_fill),
        ),
        disabled_background: state_fill(sheet, Kind::PushButton, State::NORMAL.disabled()),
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
    let disabled_text = look(sheet, Kind::PushButton, State::NORMAL.disabled())
        .text
        .to_color32();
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
        disabled_text,
        focus: None,
    }
}

#[cfg(test)]
mod tests {
    /// The combo box paints its open list state (`:on`) with the hover fill:
    /// in every sheet the cascade gives the two the same fill.
    #[test]
    fn an_open_combo_box_is_filled_as_a_hovered_one() {
        for theme in [Theme::Flat, Theme::Curve, Theme::Light] {
            let sheet = theme.stylesheet();
            let open = look(sheet, Kind::ComboBox, State::NORMAL.on()).background;
            let hover = look(sheet, Kind::ComboBox, State::NORMAL.hovered()).background;
            assert_eq!(open, hover, "{theme:?}");
        }
    }

    // difference: ui/windows-high-contrast-followed
    #[test]
    fn high_contrast_controls_take_the_system_colours() {
        use super::super::high_contrast::{BLACK, WHITE};
        for theme in [Theme::Flat, Theme::Curve, Theme::Light] {
            for system in [WHITE, BLACK] {
                let palette = system.palette();
                let style = from_palette(theme, &palette);
                let window = palette.window.to_color32();
                let text = palette.text.to_color32();
                for field in [&style.spin, &style.combo] {
                    assert_eq!(field.background, Some(Brush::Solid(window)), "{theme:?}");
                    assert_eq!(field.border, text);
                }
                assert_eq!(style.disabled_text, palette.disabled.to_color32());
                assert_eq!(style.focus, Some(palette.selection.to_color32()));
                assert_eq!(style.arrow, text);
                assert_eq!(style.indicator.tick, text);
                assert_eq!(palette.disabled_alpha(), 0.5);
            }
        }
    }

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

    /// Every state the controls paint is what Qt's cascade gives
    /// (`states::look`, checked against Qt by tests/control_states.rs).
    #[test]
    fn every_state_is_the_cascades() {
        use crate::theme::states::{look, Kind, State};
        let n = State::NORMAL;
        let fill = |f: Option<Fill>| f.as_ref().and_then(brush);
        let border = |b: Option<crate::color::Rgba>| b.map(|c| c.to_color32());
        for theme in [Theme::Curve, Theme::Flat, Theme::Light] {
            let sheet = theme.stylesheet();
            let c = control_style(theme);
            let name = theme.name();
            let push = |s| look(sheet, Kind::PushButton, s);
            assert_eq!(c.button.background, fill(push(n).background), "{name}");
            assert_eq!(
                c.button.hover_background.or(c.button.background),
                fill(push(n.hovered()).background),
                "{name} hover"
            );
            assert_eq!(
                c.button
                    .pressed_background
                    .or(c.button.hover_background)
                    .or(c.button.background),
                fill(push(n.pressed()).background),
                "{name} pressed"
            );
            assert_eq!(
                c.button.disabled_background,
                fill(push(n.disabled()).background)
            );
            assert_eq!(Some(c.button.border), border(push(n).border), "{name}");
            assert_eq!(
                Some(c.button.hover_border.unwrap_or(c.button.border)),
                border(push(n.hovered()).border),
                "{name} hover border"
            );
            assert_eq!(Some(c.button.border), border(push(n.disabled()).border));
            assert_eq!(c.disabled_text, push(n.disabled()).text.to_color32());

            let combo = |s| look(sheet, Kind::ComboBox, s);
            assert_eq!(c.combo.background, fill(combo(n).background), "{name}");
            assert_eq!(
                c.combo.hover_background.or(c.combo.background),
                fill(combo(n.hovered()).background),
                "{name} combo hover"
            );
            assert_eq!(
                c.combo.disabled_background,
                fill(combo(n.disabled()).background)
            );
            assert_eq!(Some(c.combo.border), border(combo(n).border), "{name}");

            let spin = |s| look(sheet, Kind::SpinBox, s);
            assert_eq!(c.spin.background, fill(spin(n).background), "{name}");
            assert_eq!(
                c.spin.disabled_background,
                fill(spin(n.disabled()).background)
            );
            let button = |s| look(sheet, Kind::SpinButton, s);
            assert_eq!(
                c.spin_buttons.background,
                fill(button(n).background),
                "{name}"
            );
            assert_eq!(
                c.spin_buttons
                    .hover_background
                    .or(c.spin_buttons.background),
                fill(button(n.hovered()).background),
                "{name} spin button hover"
            );
            // Pressed is the hover look in every theme (the pointer is on it).
            assert_eq!(
                fill(button(n.pressed()).background),
                fill(button(n.hovered()).background),
                "{name} spin button pressed"
            );

            let ind = |s| look(sheet, Kind::CheckIndicator, s);
            assert_eq!(Some(c.indicator.border), border(ind(n).border), "{name}");
            for s in [n.hovered(), n.pressed(), n.on().hovered()] {
                assert_eq!(
                    Some(c.indicator.hover_border.unwrap_or(c.indicator.border)),
                    border(ind(s).border),
                    "{name} indicator {s:?}"
                );
            }
            assert_eq!(None, fill(ind(n.disabled()).background), "{name}");
        }
    }

    #[test]
    fn light_draws_its_images_dark() {
        let c = control_style(Theme::Light);
        assert_eq!(c.indicator.background, Color32::WHITE);
        assert_eq!(c.arrow, Color32::from_rgb(34, 34, 34));
        assert_eq!(c.spin.background, Some(Brush::Solid(Color32::WHITE)));
    }
}

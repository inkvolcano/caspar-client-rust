//! The look of the controls, as the theme's style sheet gives it.

use std::sync::Arc;

use egui::{Color32, CornerRadius, Painter, Rect};

/// A `background-color`: one colour, or the top-to-bottom two-stop
/// `qlineargradient` Curve and Light paint buttons with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Brush {
    /// One colour.
    Solid(Color32),
    /// A vertical gradient, `top` at the top edge and `bottom` at the bottom.
    Vertical {
        /// The colour at the top edge.
        top: Color32,
        /// The colour at the bottom edge.
        bottom: Color32,
    },
}

impl Brush {
    /// Fills `rect` (corners rounded by `radius`; a gradient is drawn square,
    /// as the 2 px corners of the original hardly show).
    pub fn paint(&self, painter: &Painter, rect: Rect, radius: f32) {
        match *self {
            Brush::Solid(colour) => {
                painter.rect_filled(rect, CornerRadius::same(radius as u8), colour);
            }
            Brush::Vertical { top, bottom } => {
                let mut mesh = egui::Mesh::default();
                mesh.colored_vertex(rect.left_top(), top);
                mesh.colored_vertex(rect.right_top(), top);
                mesh.colored_vertex(rect.left_bottom(), bottom);
                mesh.colored_vertex(rect.right_bottom(), bottom);
                mesh.add_triangle(0, 1, 2);
                mesh.add_triangle(1, 3, 2);
                painter.add(egui::Shape::mesh(mesh));
            }
        }
    }

    /// The colour half way down: what a flat fill stands in for it.
    pub fn middle(&self) -> Color32 {
        match *self {
            Brush::Solid(c) => c,
            Brush::Vertical { top, bottom } => {
                egui::lerp(egui::Rgba::from(top)..=egui::Rgba::from(bottom), 0.5).into()
            }
        }
    }
}

/// The frame of a spin box or combo box (`QSpinBox`, `QComboBox`).
#[derive(Clone, Debug, PartialEq)]
pub struct FieldStyle {
    /// `background-color`; `None` is transparent.
    pub background: Option<Brush>,
    /// `:hover` (Curve and Light combo boxes); `None` keeps the background.
    pub hover_background: Option<Brush>,
    /// `:disabled`; every theme makes it transparent.
    pub disabled_background: Option<Brush>,
    /// `border-color`, 1 px.
    pub border: Color32,
    /// `border-radius`.
    pub radius: f32,
    /// `padding-left`, between the border and the text.
    pub padding_left: f32,
}

/// The arrow buttons of a spin box (`::up-button`, `::down-button`) or the
/// drop-down of a combo box (`::drop-down`), 16 px wide at the right.
#[derive(Clone, Debug, PartialEq)]
pub struct SubButtonStyle {
    /// `background-color`; `None` lets the field show through.
    pub background: Option<Brush>,
    /// `:hover`; `None` keeps the background.
    pub hover_background: Option<Brush>,
    /// The colour of the lines below.
    pub border: Color32,
    /// `border-left-width`: the line between the text and the buttons.
    pub left_line: bool,
    /// The line between the up and the down button (`border-bottom-width` of
    /// the up button, `border-top-width` of the down one).
    pub middle_line: bool,
}

/// A check box's indicator (`QCheckBox::indicator`, `*::indicator`).
#[derive(Clone, Debug, PartialEq)]
pub struct IndicatorStyle {
    /// `background-color`.
    pub background: Color32,
    /// `border-color`, 1 px around the 11 px box.
    pub border: Color32,
    /// `:hover { border-color }` (Flat only).
    pub hover_border: Option<Color32>,
    /// The `:checked` image's colour: the original's tick is white.
    pub tick: Color32,
}

/// A push button (`QPushButton`).
#[derive(Clone, Debug, PartialEq)]
pub struct ButtonStyle {
    /// `background-color`.
    pub background: Option<Brush>,
    /// `:hover { background-color }`.
    pub hover_background: Option<Brush>,
    /// `:pressed { background-color }`.
    pub pressed_background: Option<Brush>,
    /// `:disabled { background-color }`; `None` is transparent.
    pub disabled_background: Option<Brush>,
    /// `border-color`, 1 px.
    pub border: Color32,
    /// `:hover { border-color }`.
    pub hover_border: Option<Color32>,
    /// `border-radius`.
    pub radius: f32,
    /// `padding-left`/`-right`.
    pub padding_x: f32,
    /// `padding-top`.
    pub padding_top: f32,
    /// `padding-bottom`.
    pub padding_bottom: f32,
    /// `min-height`/`max-height` of the contents, where the sheet fixes it.
    pub content_height: Option<f32>,
    /// `min-width`, border box excluded.
    pub min_width: f32,
}

/// `QSlider` (horizontal): `::groove`, `::sub-page`, `::add-page`, `::handle`.
#[derive(Clone, Debug, PartialEq)]
pub struct SliderStyle {
    /// `::groove { background-color }`.
    pub groove: Option<Brush>,
    /// `::groove { border-color }`.
    pub groove_border: Color32,
    /// `::sub-page { background-color }`: the part left of the handle.
    pub sub_page: Option<Brush>,
    /// `::add-page { background-color }`: the part right of it.
    pub add_page: Option<Brush>,
    /// `::sub-page`/`::add-page { border-color }`.
    pub page_border: Color32,
    /// `border-radius` of the groove and pages.
    pub radius: f32,
    /// `::groove:horizontal { height }`, border excluded.
    pub groove_height: f32,
    /// `::handle { background-color }`; `None` is transparent.
    pub handle: Option<Brush>,
    /// `::handle:hover { background-color }`.
    pub handle_hover: Option<Brush>,
    /// `::handle { border-color }`.
    pub handle_border: Color32,
    /// `::handle:hover { border-color }`.
    pub handle_hover_border: Option<Color32>,
    /// `::handle:horizontal { width }`, border excluded.
    pub handle_width: f32,
    /// How far the handle stands out above and below the groove
    /// (`margin-top: -6px`).
    pub handle_margin: f32,
}

impl SliderStyle {
    /// Flat's `QSlider` rules.
    pub fn flat() -> Self {
        SliderStyle {
            groove: Some(Brush::Solid(grey(28))),
            groove_border: grey(65),
            sub_page: Some(Brush::Solid(Color32::from_rgb(70, 115, 195))),
            add_page: Some(Brush::Solid(grey(28))),
            page_border: grey(65),
            radius: 0.0,
            groove_height: 3.0,
            handle: Some(Brush::Solid(grey(45))),
            handle_hover: None,
            handle_border: grey(65),
            handle_hover_border: Some(Color32::from_rgb(70, 115, 195)),
            handle_width: 6.0,
            handle_margin: 6.0,
        }
    }
}

/// Everything the controls of one theme look like.
#[derive(Clone, Debug, PartialEq)]
pub struct ControlStyle {
    /// `QSpinBox`/`QDoubleSpinBox`.
    pub spin: FieldStyle,
    /// Their arrow buttons.
    pub spin_buttons: SubButtonStyle,
    /// `QComboBox`.
    pub combo: FieldStyle,
    /// Its drop-down.
    pub drop_down: SubButtonStyle,
    /// `QCheckBox::indicator`.
    pub indicator: IndicatorStyle,
    /// `QPushButton`.
    pub button: ButtonStyle,
    /// `QSlider`.
    pub slider: SliderStyle,
    /// The colour the arrow images are drawn in. The originals are near
    /// white; Light draws them in its text colour (see DIFFERENCES.md).
    pub arrow: Color32,
    /// `QWidget:disabled { color }`: the text of every disabled control.
    pub disabled_text: Color32,
    /// The 1 px frame round a control with keyboard focus; `None` is the
    /// selection stroke's colour (high contrast sets the highlight).
    pub focus: Option<Color32>,
}

impl Default for ControlStyle {
    fn default() -> Self {
        Self::flat()
    }
}

const fn grey(v: u8) -> Color32 {
    Color32::from_rgb(v, v, v)
}

impl ControlStyle {
    /// The Flat theme, the client's default, as its `Default.css` says.
    pub fn flat() -> Self {
        let field = FieldStyle {
            background: Some(Brush::Solid(grey(28))),
            hover_background: None,
            disabled_background: None,
            border: grey(65),
            radius: 0.0,
            padding_left: 0.0,
        };
        let none = SubButtonStyle {
            background: None,
            hover_background: None,
            border: grey(65),
            left_line: false,
            middle_line: false,
        };
        ControlStyle {
            spin: field.clone(),
            spin_buttons: none.clone(),
            combo: FieldStyle {
                padding_left: 5.0,
                ..field
            },
            drop_down: none,
            indicator: IndicatorStyle {
                background: grey(28),
                border: grey(65),
                hover_border: Some(Color32::from_rgb(70, 115, 195)),
                tick: Color32::WHITE,
            },
            button: ButtonStyle {
                background: Some(Brush::Solid(grey(35))),
                hover_background: None,
                pressed_background: None,
                disabled_background: None,
                border: grey(65),
                hover_border: Some(Color32::from_rgb(70, 115, 195)),
                radius: 0.0,
                padding_x: 10.0,
                padding_top: 3.0,
                padding_bottom: 4.0,
                content_height: Some(14.0),
                min_width: 55.0,
            },
            slider: SliderStyle::flat(),
            arrow: Color32::WHITE,
            disabled_text: grey(128),
            focus: None,
        }
    }
}

fn style_id() -> egui::Id {
    egui::Id::unique("caspar-widgets/style")
}

/// The frame drawn round a control with keyboard focus.
pub(crate) fn focus_stroke(ui: &egui::Ui, style: &ControlStyle) -> egui::Stroke {
    let selection = ui.visuals().selection.stroke;
    egui::Stroke::new(selection.width, style.focus.unwrap_or(selection.color))
}

/// Installs the style every control in `ctx` draws with.
pub fn set_style(ctx: &egui::Context, style: ControlStyle) {
    ctx.data_mut(|d| d.insert_temp(style_id(), Arc::new(style)));
}

/// The installed style, or [`ControlStyle::flat`].
pub fn style(ctx: &egui::Context) -> Arc<ControlStyle> {
    ctx.data_mut(|d| {
        d.get_temp_mut_or_insert_with(style_id(), || Arc::new(ControlStyle::flat()))
            .clone()
    })
}

/// The opacity a control of `ui` paints with once egui's fade of a disabled
/// `Ui` is taken off: Qt does not fade a disabled control, it paints it
/// with its `:disabled` rules (transparent fill, grey text, same border).
///
/// egui fades again each time a `Ui` inside a disabled one is disabled
/// (`add_enabled_ui(false, ..)`, `UiBuilder::disabled`), so the fade is
/// `disabled_alpha` to the power of how many scopes are disabled: that many
/// are taken off.
pub(crate) fn unfaded_opacity(ui: &egui::Ui) -> f32 {
    unfade(ui.opacity(), ui.is_enabled(), ui.visuals().disabled_alpha())
}

fn unfade(opacity: f32, enabled: bool, alpha: f32) -> f32 {
    if enabled || alpha >= 0.999 || opacity <= 0.0 {
        return opacity;
    }
    let alpha = alpha.max(0.01);
    let scopes = (opacity.ln() / alpha.ln()).round().max(1.0);
    (opacity / alpha.powf(scopes)).min(1.0)
}

/// `ui`'s painter without egui's disabled fade ([`unfaded_opacity`]).
pub(crate) fn qt_painter(ui: &egui::Ui) -> Painter {
    let mut painter = ui.painter().clone();
    painter.set_opacity(unfaded_opacity(ui));
    painter
}

/// The colour of a control's text: the `Ui`'s text colour, or
/// `QWidget:disabled { color }` when it is disabled.
pub(crate) fn text_colour(ui: &egui::Ui, style: &ControlStyle) -> Color32 {
    if ui.is_enabled() {
        control_text(ui)
    } else {
        style.disabled_text
    }
}

/// Draws a 1 px border inside `rect`, as Qt's `border-width: 1px` does.
pub(crate) fn border(painter: &Painter, rect: Rect, radius: f32, colour: Color32) {
    if colour.a() == 0 {
        return;
    }
    painter.rect_stroke(
        rect,
        CornerRadius::same(radius as u8),
        egui::Stroke::new(1.0, colour),
        egui::StrokeKind::Inside,
    );
}

/// Snaps a point to whole pixels.
pub(crate) fn snap(ui_or_painter_ppp: f32, p: egui::Pos2) -> egui::Pos2 {
    egui::emath::GuiRounding::round_to_pixels(p, ui_or_painter_ppp)
}

/// The colour a control's own text (a button's, a combo box's, a check box's)
/// is drawn in: the `QWidget` `color` of the theme, which is egui's
/// interactive text colour. Where a panel lets labels take another colour
/// than controls (the Inspector's `#treeWidgetInspector QLabel`, by
/// clearing `override_text_color` and colouring non-interactive text), the
/// controls keep the theme's text colour.
pub fn control_text(ui: &egui::Ui) -> egui::Color32 {
    ui.visuals()
        .override_text_color
        .unwrap_or_else(|| ui.visuals().widgets.inactive.text_color())
}

#[cfg(test)]
mod unfade_tests {
    use super::unfade;

    #[test]
    fn every_disabled_scope_is_taken_off() {
        assert_eq!(unfade(0.8, true, 0.5), 0.8);
        for scopes in 1..=4 {
            let faded = 0.5f32.powi(scopes);
            assert!((unfade(faded, false, 0.5) - 1.0).abs() < 1e-4, "{scopes}");
        }
        assert!((unfade(0.6 * 0.6, false, 0.6) - 1.0).abs() < 1e-4);
    }

    #[test]
    fn nested_disabled_scopes_paint_at_full_opacity() {
        let ctx = egui::Context::default();
        let mut seen = Vec::new();
        ctx.run_ui(Default::default(), |ui| {
            ui.add_enabled_ui(false, |ui| {
                ui.add_enabled_ui(false, |ui| seen.push(super::unfaded_opacity(ui)));
                seen.push(super::unfaded_opacity(ui));
            });
        })
        .textures_delta
        .clear();
        assert_eq!(seen.len(), 2);
        for s in seen {
            assert!((s - 1.0).abs() < 1e-4, "{s}");
        }
    }
}

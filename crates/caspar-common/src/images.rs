//! The original client's own pictures (`:/Graphics/Images/*.png`), embedded.
//!
//! Copied unchanged from `src/Widgets/Images` of the C++ client
//! (inkvolcano/casparcg-client at 073ece6, GPLv3 like this repository) into
//! `assets/images/`. Every panel and dialog that shows one of these where the
//! original sets a `QIcon`/`QPixmap` takes it from here, so each file is
//! embedded once. The rundown rows' larger images stay in
//! caspar-panel-rundown (only it uses them).
//!
//! Names are file names (`"Attention.png"`); the Qt resource path
//! (`":/Graphics/Images/Attention.png"`) is accepted too.

use crate::tool_tip::QtToolTip;
use std::collections::HashMap;

use egui::{ColorImage, Context, Id, Image, ImageSource, TextureHandle, TextureOptions, Vec2};

macro_rules! images {
    ($($name:literal),* $(,)?) => {
        /// Every embedded image: file name and PNG bytes.
        pub const IMAGES: &[(&str, &[u8])] = &[
            $((concat!($name, ".png"), include_bytes!(concat!("../assets/images/", $name, ".png")))),*
        ];
    };
}

images!(
    "Add",
    "AddHover",
    "AnchorSmall",
    "ArrowDown",
    "ArrowRight",
    "Attention",
    "AudioSmall",
    "BlendModeSmall",
    "BrightnessSmall",
    "ChromaSmall",
    "ClearSmall",
    "ClipSmall",
    "CommitSmall",
    "ContrastSmall",
    "CropSmall",
    "CustomCommandSmall",
    "DataSmall",
    "DeckLinkProducerSmall",
    "FadeToBlackSmall",
    "FileRecorderSmall",
    "FillSmall",
    "gatewaySmall",
    "GpiOutputSmall",
    "GridSmall",
    "HtmlSmall",
    "HttpGetSmall",
    "HttpPostSmall",
    "ImageScrollerSmall",
    "Import",
    "ImportHover",
    "Information",
    "KeyerSmall",
    "LevelsSmall",
    "MovieSmall",
    "NdiInputSmall",
    "OpacitySmall",
    "OscOutputSmall",
    "PerspectiveSmall",
    "PlayoutCommandSmall",
    "Preset",
    "PresetSmall",
    "RemoteTriggeringSmall",
    "Remove",
    "RemoveHover",
    "ResetSmall",
    "RotationSmall",
    "RouteChannelSmall",
    "RouteVideolayerSmall",
    "Rundown",
    "SaturationSmall",
    "SeparatorSmall",
    "ServerBig",
    "ServerSmall",
    "SnapshotSmall",
    "SolidColorSmall",
    "StillSmall",
    "TemplateSmall",
    "TestConnection",
    "VolumeSmall",
);

/// The file name in `name`, with the Qt resource prefix taken off.
fn file_name(name: &str) -> &str {
    name.strip_prefix(":/Graphics/Images/").unwrap_or(name)
}

/// The PNG bytes of image `name`, or `None` when it is not embedded.
pub fn bytes(name: &str) -> Option<&'static [u8]> {
    let name = file_name(name);
    IMAGES.iter().find(|(n, _)| *n == name).map(|(_, b)| *b)
}

/// The image as an egui source for hosts that install egui's image loaders
/// (`egui_extras::install_image_loaders`), as the shell does.
pub fn source(name: &str) -> Option<ImageSource<'static>> {
    let (file, bytes) = IMAGES.iter().find(|(n, _)| *n == file_name(name))?;
    Some(ImageSource::Bytes {
        uri: format!("bytes://caspar-images/{file}").into(),
        bytes: egui::load::Bytes::Static(bytes),
    })
}

/// Decodes PNG bytes into an egui image.
pub fn decode(bytes: &[u8]) -> Option<ColorImage> {
    let image = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
        .ok()?
        .to_rgba8();
    let size = [image.width() as usize, image.height() as usize];
    Some(ColorImage::from_rgba_unmultiplied(size, image.as_raw()))
}

#[derive(Clone, Default)]
struct Cache(HashMap<&'static str, Option<TextureHandle>>);

/// The texture of image `name`, decoded the first time this context asks for
/// it. Needs no image loaders, so it also works in headless tests.
pub fn texture(ctx: &Context, name: &str) -> Option<TextureHandle> {
    let (file, bytes) = IMAGES.iter().find(|(n, _)| *n == file_name(name))?;
    let id = Id::NULL.with("caspar-common-images");
    if let Some(found) = ctx.data(|d| d.get_temp::<Cache>(id).and_then(|c| c.0.get(file).cloned()))
    {
        return found;
    }
    let handle = decode(bytes).map(|image| {
        ctx.load_texture(
            format!("caspar-image-{file}"),
            image,
            TextureOptions::LINEAR,
        )
    });
    ctx.data_mut(|d| {
        d.get_temp_mut_or_default::<Cache>(id)
            .0
            .insert(file, handle.clone())
    });
    handle
}

/// Image `name` at its own pixel size in points, as a `QLabel` pixmap or a
/// `QIcon` at its natural size shows it.
pub fn image(ctx: &Context, name: &str) -> Option<Image<'static>> {
    let texture = texture(ctx, name)?;
    let size = texture.resolution_vec2();
    Some(Image::new((texture.id(), size)).fit_to_exact_size(size))
}

/// Image `name` scaled to `size` points (a `QIcon` drawn at a menu's or a
/// tree's icon size).
pub fn image_sized(ctx: &Context, name: &str, size: Vec2) -> Option<Image<'static>> {
    let texture = texture(ctx, name)?;
    Some(Image::new((texture.id(), size)).fit_to_exact_size(size))
}

/// Paints image `name` into `rect` (nothing when it is not embedded).
pub fn paint(painter: &egui::Painter, name: &str, rect: egui::Rect) {
    if let Some(texture) = texture(painter.ctx(), name) {
        painter.image(
            texture.id(),
            rect,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );
    }
}

/// A menu entry with the original's `QIcon` in front of the text, like
/// `QMenu::addAction(QIcon(...), text)`. Falls back to plain text when the
/// image is not embedded.
pub fn menu_button(ui: &mut egui::Ui, enabled: bool, icon: &str, text: &str) -> egui::Response {
    // QMenu draws action icons at the style's small icon size (16 px).
    match image_sized(ui.ctx(), icon, Vec2::splat(16.0)) {
        Some(image) => ui.add_enabled(enabled, egui::Button::image_and_text(image, text)),
        None => ui.add_enabled(enabled, egui::Button::new(text)),
    }
}

/// How [`tool_button`] draws its box: Qt style sheet `background-color`,
/// `:hover` `background-color`, `border` and `border-radius`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ToolButtonLook {
    /// The box colour.
    pub fill: egui::Color32,
    /// The box colour under the mouse.
    pub hover_fill: egui::Color32,
    /// The border.
    pub border: egui::Stroke,
    /// Corner radius.
    pub rounding: f32,
}

impl ToolButtonLook {
    /// The look of the theme's ordinary buttons.
    pub fn from_visuals(visuals: &egui::Visuals) -> Self {
        ToolButtonLook {
            fill: visuals.widgets.inactive.weak_bg_fill,
            hover_fill: visuals.widgets.hovered.weak_bg_fill,
            border: visuals.widgets.inactive.bg_stroke,
            rounding: 2.0,
        }
    }
}

/// A `QToolButton` whose style sheet sets `image: url(...)` and, on
/// `:hover`, another image: the picture centred at its own size in a box of
/// `size`. `tip` is its tool tip and, as in Qt (a tool button with no text),
/// the name screen readers hear. A disabled button draws its picture faded.
pub fn tool_button(
    ui: &mut egui::Ui,
    enabled: bool,
    size: Vec2,
    image: &str,
    hover_image: &str,
    tip: &str,
    look: ToolButtonLook,
) -> egui::Response {
    tool_button_sensed(ui, enabled, true, size, image, hover_image, tip, look)
}

/// [`tool_button`] for a button whose `.ui` sets `focusPolicy` to
/// `Qt::NoFocus`: clicks work but Tab passes over it.
pub fn no_focus_tool_button(
    ui: &mut egui::Ui,
    enabled: bool,
    size: Vec2,
    image: &str,
    hover_image: &str,
    tip: &str,
    look: ToolButtonLook,
) -> egui::Response {
    tool_button_sensed(ui, enabled, false, size, image, hover_image, tip, look)
}

#[allow(clippy::too_many_arguments)]
fn tool_button_sensed(
    ui: &mut egui::Ui,
    enabled: bool,
    focusable: bool,
    size: Vec2,
    image: &str,
    hover_image: &str,
    tip: &str,
    look: ToolButtonLook,
) -> egui::Response {
    let sense = match (enabled, focusable) {
        (false, _) => egui::Sense::hover(),
        (true, true) => egui::Sense::click(),
        (true, false) => egui::Sense::CLICK,
    };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    let tip_text = tip.to_string();
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, &tip_text));
    if ui.is_rect_visible(rect) {
        let hovered = enabled && response.hovered();
        let painter = ui.painter();
        painter.rect(
            rect,
            look.rounding,
            if hovered { look.hover_fill } else { look.fill },
            look.border,
            egui::StrokeKind::Inside,
        );
        let name = if hovered { hover_image } else { image };
        if let Some(texture) = texture(ui.ctx(), name) {
            let picture = egui::Rect::from_center_size(rect.center(), texture.resolution_vec2());
            let tint = if enabled {
                egui::Color32::WHITE
            } else {
                egui::Color32::from_white_alpha(110)
            };
            painter.image(
                texture.id(),
                picture,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                tint,
            );
        }
    }
    response.qt_tooltip(tip)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_image_decodes() {
        for (name, bytes) in IMAGES {
            let image = decode(bytes).unwrap_or_else(|| panic!("{name} does not decode"));
            // The tree branch arrows are the only small pictures.
            let small = name.starts_with("Arrow");
            assert!(
                small || (image.width() >= 12 && image.height() >= 13),
                "{name}"
            );
        }
    }

    #[test]
    fn resource_paths_and_file_names_both_find_an_image() {
        assert!(bytes(":/Graphics/Images/Attention.png").is_some());
        assert!(bytes("Attention.png").is_some());
        assert!(bytes("Missing.png").is_none());
        assert!(source(":/Graphics/Images/MovieSmall.png").is_some());
    }

    #[test]
    fn a_texture_is_decoded_once_per_context_at_its_own_size() {
        let ctx = Context::default();
        let first = texture(&ctx, "RemoteTriggeringSmall.png").expect("embedded");
        assert_eq!(first.resolution(), [12, 13]);
        let again = texture(&ctx, ":/Graphics/Images/RemoteTriggeringSmall.png").expect("embedded");
        assert_eq!(first.id(), again.id());
    }

    #[test]
    fn a_tool_button_draws_its_picture_centred_and_is_named_by_its_tip() {
        let ctx = Context::default();
        let mut clicked = None;
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let look = ToolButtonLook::from_visuals(ui.visuals());
            let r = tool_button(
                ui,
                true,
                egui::vec2(33.0, 22.0),
                "Add.png",
                "AddHover.png",
                "Add CasparCG Server",
                look,
            );
            clicked = Some(r.rect);
        });
        output.textures_delta.clear();
        let rect = clicked.unwrap();
        let pictures: Vec<egui::Rect> = output
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Mesh(m) if m.texture_id != egui::TextureId::default() => {
                    Some(m.calc_bounds())
                }
                _ => None,
            })
            .collect();
        assert_eq!(
            pictures,
            vec![egui::Rect::from_center_size(
                rect.center(),
                egui::vec2(16.0, 16.0)
            )]
        );
    }
}

//! The rows' images: the original's own PNGs (`src/Widgets/Images`, copied
//! unchanged into `assets/icons/`), decoded once per egui context.
//!
//! Which image a row shows is what its `Rundown*Widget.ui` sets on
//! `labelIcon` (gateways set theirs in code, by entry or exit), and the
//! status icons are the ones on `frameStatus` and
//! `RundownWidgetHelper::gpiConnectedPixmap`/`gpiDisconnectedPixmap`.

use std::collections::HashMap;

use egui::{ColorImage, Context, Id, TextureHandle, TextureOptions};

macro_rules! images {
    ($($name:literal),* $(,)?) => {
        /// Every image, by its file stem.
        pub const IMAGES: &[(&str, &[u8])] = &[
            $(($name, include_bytes!(concat!("../assets/icons/", $name, ".png")))),*
        ];
    };
}

images!(
    "Anchor",
    "Audio",
    "AutoPlayGroup",
    "AutoPlayItem",
    "BlendMode",
    "Brightness",
    "Chroma",
    "Clear",
    "Clip",
    "Close",
    "CloseHover",
    "Commit",
    "Contrast",
    "Crop",
    "CustomCommand",
    "DeckLinkProducer",
    "Disconnected",
    "FadeToBlack",
    "FileRecorder",
    "Fill",
    "GpiConnected",
    "GpiDisconnected",
    "GpiOutput",
    "Grid",
    "Group",
    "Html",
    "HttpGet",
    "HttpPost",
    "ImageScroller",
    "Levels",
    "LoopIconOverlay",
    "Mask",
    "Movie",
    "NdiInput",
    "Opacity",
    "OscOutput",
    "Perspective",
    "PlayoutCommand",
    "RemoteTriggeringSmall",
    "Reset",
    "Rotation",
    "RouteChannel",
    "RouteVideolayer",
    "Saturation",
    "Snapshot",
    "SolidColor",
    "Still",
    "Template",
    "Volume",
    "gateway_entry",
    "gateway_exit",
);

/// The image on a row of `item_type` (`labelIcon`), or `None` where the
/// original shows none (the separator).
pub fn type_icon(item_type: &str, gateway_exit: bool) -> Option<&'static str> {
    Some(match item_type {
        "MOVIE" => "Movie",
        "STILL" => "Still",
        "AUDIO" => "Audio",
        "TEMPLATE" => "Template",
        "GROUP" => "Group",
        "IMAGESCROLLER" => "ImageScroller",
        "HTML" => "Html",
        "DECKLINKINPUT" => "DeckLinkProducer",
        "NDIINPUT" => "NdiInput",
        "FILERECORDER" => "FileRecorder",
        "SOLIDCOLOR" => "SolidColor",
        "ROUTECHANNEL" => "RouteChannel",
        "ROUTEVIDEOLAYER" => "RouteVideolayer",
        "BLENDMODE" => "BlendMode",
        "BRIGHTNESS" => "Brightness",
        "CONTRAST" => "Contrast",
        "SATURATION" => "Saturation",
        "LEVELS" => "Levels",
        "CHROMAKEY" => "Chroma",
        "KEYER" => "Mask",
        "OPACITY" => "Opacity",
        "VOLUME" => "Volume",
        "FILL" => "Fill",
        "CLIP" => "Clip",
        "CROP" => "Crop",
        "PERSPECTIVE" => "Perspective",
        "ROTATION" => "Rotation",
        "ANCHOR" => "Anchor",
        "GRID" => "Grid",
        "COMMIT" => "Commit",
        "RESET" => "Reset",
        "CLEAROUTPUT" | "STOPAUTOLOOPS" => "Clear",
        "FADETOBLACK" => "FadeToBlack",
        "PRINT" => "Snapshot",
        "CUSTOMCOMMAND" | "SHELLCOMMAND" => "CustomCommand",
        "PLAYOUTCOMMAND" => "PlayoutCommand",
        "GPIOUTPUT" => "GpiOutput",
        "OSCOUTPUT" => "OscOutput",
        "HTTPGET" => "HttpGet",
        "HTTPPOST" => "HttpPost",
        "AUTOPLAYGATEWAY" | "FOCUSGATEWAY" | "COMMANDGATEWAY" if gateway_exit => "gateway_exit",
        "AUTOPLAYGATEWAY" | "FOCUSGATEWAY" | "COMMANDGATEWAY" => "gateway_entry",
        _ => return None,
    })
}

#[derive(Clone, Default)]
struct Cache(HashMap<&'static str, Option<TextureHandle>>);

/// The texture of image `name` (a stem from [`IMAGES`]), decoded the first
/// time it is asked for in this context.
pub fn texture(ctx: &Context, name: &'static str) -> Option<TextureHandle> {
    let id = Id::NULL.with("caspar-panel-rundown-icons");
    // Looked up in place: every icon of every row in view asks here each
    // frame, and `get_temp` would copy the whole table each time.
    if let Some(found) =
        ctx.data_mut(|d| d.get_temp_mut_or_default::<Cache>(id).0.get(name).cloned())
    {
        return found;
    }
    let handle = IMAGES
        .iter()
        .find(|(n, _)| *n == name)
        .and_then(|(_, bytes)| decode(bytes))
        .map(|image| {
            ctx.load_texture(
                format!("rundown-icon-{name}"),
                image,
                TextureOptions::LINEAR,
            )
        });
    ctx.data_mut(|d| {
        d.get_temp_mut_or_default::<Cache>(id)
            .0
            .insert(name, handle.clone())
    });
    handle
}

fn decode(bytes: &[u8]) -> Option<ColorImage> {
    let image = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
        .ok()?
        .to_rgba8();
    let size = [image.width() as usize, image.height() as usize];
    Some(ColorImage::from_rgba_unmultiplied(size, image.as_raw()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_image_decodes() {
        for (name, bytes) in IMAGES {
            let image = decode(bytes).unwrap_or_else(|| panic!("{name} does not decode"));
            // The tab icon is the original's 12 x 13.
            let least = if *name == "RemoteTriggeringSmall" {
                12
            } else {
                16
            };
            assert!(image.width() >= least && image.height() >= least, "{name}");
        }
    }

    /// The 46 types of the compatibility corpus (`defaults.xml`).
    const ITEM_TYPES: [&str; 46] = [
        "BLENDMODE",
        "BRIGHTNESS",
        "CONTRAST",
        "CLIP",
        "CHROMAKEY",
        "DECKLINKINPUT",
        "NDIINPUT",
        "FILERECORDER",
        "FILL",
        "GRID",
        "GPIOUTPUT",
        "KEYER",
        "LEVELS",
        "AUDIO",
        "MOVIE",
        "STILL",
        "OPACITY",
        "SATURATION",
        "TEMPLATE",
        "VOLUME",
        "COMMIT",
        "IMAGESCROLLER",
        "SEPARATOR",
        "PRINT",
        "CLEAROUTPUT",
        "SOLIDCOLOR",
        "CUSTOMCOMMAND",
        "OSCOUTPUT",
        "PLAYOUTCOMMAND",
        "FADETOBLACK",
        "PERSPECTIVE",
        "ROTATION",
        "ANCHOR",
        "CROP",
        "HTTPGET",
        "HTTPPOST",
        "RESET",
        "HTML",
        "ROUTECHANNEL",
        "ROUTEVIDEOLAYER",
        "AUTOPLAYGATEWAY",
        "FOCUSGATEWAY",
        "COMMANDGATEWAY",
        "STOPAUTOLOOPS",
        "SHELLCOMMAND",
        "GROUP",
    ];

    #[test]
    fn every_type_but_the_separator_has_an_image() {
        for t in ITEM_TYPES {
            let icon = type_icon(t, false);
            if t == "SEPARATOR" {
                assert_eq!(icon, None);
            } else {
                let name = icon.unwrap_or_else(|| panic!("{t} has no image"));
                assert!(IMAGES.iter().any(|(n, _)| *n == name), "{t}: {name}");
            }
        }
    }
}

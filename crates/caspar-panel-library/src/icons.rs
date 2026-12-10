//! The tree icons, embedded: the original's `:/Graphics/Images/*Small.png`
//! resources, copied unchanged from `src/Widgets/Images` of the C++ client
//! (same licence, GPLv3). The host must install egui's image loaders
//! (`egui_extras::install_image_loaders`), as the shell does.

/// The image for a Qt resource path such as `:/Graphics/Images/AudioSmall.png`.
pub fn source(resource: &str) -> Option<egui::ImageSource<'static>> {
    let name = resource.strip_prefix(":/Graphics/Images/")?;
    let bytes: &'static [u8] = match name {
        "AnchorSmall.png" => include_bytes!("../assets/images/AnchorSmall.png"),
        "AudioSmall.png" => include_bytes!("../assets/images/AudioSmall.png"),
        "BlendModeSmall.png" => include_bytes!("../assets/images/BlendModeSmall.png"),
        "BrightnessSmall.png" => include_bytes!("../assets/images/BrightnessSmall.png"),
        "ChromaSmall.png" => include_bytes!("../assets/images/ChromaSmall.png"),
        "ClearSmall.png" => include_bytes!("../assets/images/ClearSmall.png"),
        "ClipSmall.png" => include_bytes!("../assets/images/ClipSmall.png"),
        "CommitSmall.png" => include_bytes!("../assets/images/CommitSmall.png"),
        "ContrastSmall.png" => include_bytes!("../assets/images/ContrastSmall.png"),
        "CropSmall.png" => include_bytes!("../assets/images/CropSmall.png"),
        "CustomCommandSmall.png" => include_bytes!("../assets/images/CustomCommandSmall.png"),
        "DataSmall.png" => include_bytes!("../assets/images/DataSmall.png"),
        "DeckLinkProducerSmall.png" => include_bytes!("../assets/images/DeckLinkProducerSmall.png"),
        "FadeToBlackSmall.png" => include_bytes!("../assets/images/FadeToBlackSmall.png"),
        "FileRecorderSmall.png" => include_bytes!("../assets/images/FileRecorderSmall.png"),
        "FillSmall.png" => include_bytes!("../assets/images/FillSmall.png"),
        "GpiOutputSmall.png" => include_bytes!("../assets/images/GpiOutputSmall.png"),
        "GridSmall.png" => include_bytes!("../assets/images/GridSmall.png"),
        "HtmlSmall.png" => include_bytes!("../assets/images/HtmlSmall.png"),
        "HttpGetSmall.png" => include_bytes!("../assets/images/HttpGetSmall.png"),
        "HttpPostSmall.png" => include_bytes!("../assets/images/HttpPostSmall.png"),
        "ImageScrollerSmall.png" => include_bytes!("../assets/images/ImageScrollerSmall.png"),
        "KeyerSmall.png" => include_bytes!("../assets/images/KeyerSmall.png"),
        "LevelsSmall.png" => include_bytes!("../assets/images/LevelsSmall.png"),
        "MovieSmall.png" => include_bytes!("../assets/images/MovieSmall.png"),
        "NdiInputSmall.png" => include_bytes!("../assets/images/NdiInputSmall.png"),
        "OpacitySmall.png" => include_bytes!("../assets/images/OpacitySmall.png"),
        "OscOutputSmall.png" => include_bytes!("../assets/images/OscOutputSmall.png"),
        "PerspectiveSmall.png" => include_bytes!("../assets/images/PerspectiveSmall.png"),
        "PlayoutCommandSmall.png" => include_bytes!("../assets/images/PlayoutCommandSmall.png"),
        "PresetSmall.png" => include_bytes!("../assets/images/PresetSmall.png"),
        "Preset.png" => include_bytes!("../assets/images/Preset.png"),
        "ResetSmall.png" => include_bytes!("../assets/images/ResetSmall.png"),
        "RotationSmall.png" => include_bytes!("../assets/images/RotationSmall.png"),
        "RouteChannelSmall.png" => include_bytes!("../assets/images/RouteChannelSmall.png"),
        "RouteVideolayerSmall.png" => include_bytes!("../assets/images/RouteVideolayerSmall.png"),
        "SaturationSmall.png" => include_bytes!("../assets/images/SaturationSmall.png"),
        "SeparatorSmall.png" => include_bytes!("../assets/images/SeparatorSmall.png"),
        "SnapshotSmall.png" => include_bytes!("../assets/images/SnapshotSmall.png"),
        "SolidColorSmall.png" => include_bytes!("../assets/images/SolidColorSmall.png"),
        "StillSmall.png" => include_bytes!("../assets/images/StillSmall.png"),
        "TemplateSmall.png" => include_bytes!("../assets/images/TemplateSmall.png"),
        "VolumeSmall.png" => include_bytes!("../assets/images/VolumeSmall.png"),
        "gatewaySmall.png" => include_bytes!("../assets/images/gatewaySmall.png"),
        _ => return None,
    };
    Some(egui::ImageSource::Bytes {
        uri: format!("bytes://caspar-library/{name}").into(),
        bytes: egui::load::Bytes::Static(bytes),
    })
}

#[cfg(test)]
mod tests {
    // difference: panel-library/icons
    #[test]
    fn every_resource_the_rows_use_is_embedded() {
        for row in &crate::panel::Tree::tools().rows {
            if !row.icon.is_empty() {
                assert!(super::source(row.icon).is_some(), "{}", row.icon);
            }
        }
        for name in [
            ":/Graphics/Images/AudioSmall.png",
            ":/Graphics/Images/MovieSmall.png",
            ":/Graphics/Images/StillSmall.png",
            ":/Graphics/Images/TemplateSmall.png",
            ":/Graphics/Images/DataSmall.png",
            ":/Graphics/Images/PresetSmall.png",
        ] {
            assert!(super::source(name).is_some(), "{name}");
        }
        assert!(super::source(":/Graphics/Images/Nope.png").is_none());
    }
}

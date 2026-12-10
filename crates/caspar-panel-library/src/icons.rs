//! The tree icons, embedded: the original's `:/Graphics/Images/*Small.png`
//! resources, copied unchanged from `src/Widgets/Images` of the C++ client
//! (same licence, GPLv3), embedded once in `caspar_common::images`. The host must install egui's image loaders
//! (`egui_extras::install_image_loaders`), as the shell does.

/// The image for a Qt resource path such as `:/Graphics/Images/AudioSmall.png`.
/// The files live in caspar-common (`caspar_common::images`), shared with the
/// rundown's menus and the dialogs.
pub fn source(resource: &str) -> Option<egui::ImageSource<'static>> {
    resource.strip_prefix(":/Graphics/Images/")?;
    caspar_common::images::source(resource)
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

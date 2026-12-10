//! Fixed Qt sizes that grow with the font size setting.
//!
//! The original lays rows, headers and spin boxes out at fixed pixel heights
//! (`setFixedSize(45, 22)`, 20 px tree rows), which hold its 12 px default
//! font. The Rust client keeps those sizes at the default and lets them grow
//! once the font needs more room, so larger fonts (Settings > General >
//! Font size) are not cut off (item 121, docs/accessibility-contrast.md).

/// `fixed`, or the body text's line height plus `padding` when that is more.
pub fn height(ui: &egui::Ui, fixed: f32, padding: f32) -> f32 {
    fixed.max((ui.text_style_height(&egui::TextStyle::Body) + padding).ceil())
}

/// A fixed `width x height` box (a spin box, a button) that keeps its shape:
/// when the height has to grow for the text, the width grows by the same
/// factor.
pub fn size(ui: &egui::Ui, fixed: egui::Vec2, padding: f32) -> egui::Vec2 {
    let h = height(ui, fixed.y, padding);
    egui::vec2((fixed.x * h / fixed.y).round(), h)
}

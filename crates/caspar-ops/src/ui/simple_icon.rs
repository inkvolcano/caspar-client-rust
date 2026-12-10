//! `SimpleIconDialog`: the icon picker Simple Mode's Set Icon... opens.
//!
//! Source: src/Widgets/SimpleIconDialog.cpp.

use egui::{RichText, Ui};

/// The curated glyphs: playout, sport, status. Plain text, so they travel in
/// the rundown XML.
pub const ICONS: [&str; 36] = [
    "\u{25b6}",
    "\u{25a0}",
    "\u{23ed}",
    "\u{23f8}",
    "\u{21ba}",
    "\u{2716}",
    "\u{26bd}",
    "\u{1f7e8}",
    "\u{1f7e5}",
    "\u{1f9e4}",
    "\u{1f455}",
    "\u{1f3c6}",
    "\u{1f4ca}",
    "\u{1f4cb}",
    "\u{1f4e3}",
    "\u{1f4fa}",
    "\u{1f3ac}",
    "\u{1f3a5}",
    "\u{23f1}",
    "\u{23f3}",
    "\u{1f501}",
    "\u{1f514}",
    "\u{26a0}",
    "\u{2757}",
    "\u{2714}",
    "\u{2728}",
    "\u{2b50}",
    "\u{1f534}",
    "\u{1f7e2}",
    "\u{1f535}",
    "\u{1f170}",
    "\u{1f171}",
    "\u{2139}",
    "\u{1f522}",
    "\u{1f4cd}",
    "\u{1f3af}",
];
/// Icons in each row of the picker.
pub const ICONS_PER_ROW: usize = 6;
/// The custom field's `setMaxLength(4)`: four UTF-16 units.
pub const CUSTOM_MAX_LENGTH: usize = 4;

/// How the icon picker closed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IconChoice {
    /// The icon, trimmed; empty for none.
    Chosen(String),
    /// Cancelled.
    Cancelled,
}

/// The Simple Mode icon picker.
pub struct SimpleIconDialog {
    /// The icon set when the dialog opened.
    pub current: String,
    /// The custom icon text.
    pub custom: String,
}

/// An edit of `before` into `after` under `QLineEdit::setMaxLength(max)`:
/// when the result is too long, only the inserted text is cut, so what was
/// there stays (Qt truncates the insertion, not the existing text).
pub fn limit_insert(before: &str, after: &str, max: usize) -> String {
    let units = |s: &str| s.chars().map(char::len_utf16).sum::<usize>();
    if units(after) <= max {
        return after.to_string();
    }
    let b: Vec<char> = before.chars().collect();
    let a: Vec<char> = after.chars().collect();
    let prefix = b.iter().zip(&a).take_while(|(x, y)| x == y).count();
    let suffix = b[prefix..]
        .iter()
        .rev()
        .zip(a[prefix..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let head: String = a[..prefix].iter().collect();
    let tail: String = a[a.len() - suffix..].iter().collect();
    let inserted: String = a[prefix..a.len() - suffix].iter().collect();
    let room = max.saturating_sub(units(&head) + units(&tail));
    let kept = limit_utf16(&inserted, room);
    let out = format!("{head}{kept}{tail}");
    // Text that was already too long (set from outside) is cut from the end.
    limit_utf16(&out, max)
}

/// `QLineEdit::setMaxLength`: anything past the limit, in UTF-16 units, is cut.
pub fn limit_utf16(text: &str, max: usize) -> String {
    let mut out = String::new();
    let mut units = 0;
    for c in text.chars() {
        units += c.len_utf16();
        if units > max {
            break;
        }
        out.push(c);
    }
    out
}

impl SimpleIconDialog {
    /// The window title, for the host's window.
    pub const TITLE: &'static str = "Select Icon";

    /// A picker opened on the current icon.
    pub fn new(current_icon: &str) -> Self {
        SimpleIconDialog {
            current: current_icon.to_string(),
            custom: limit_utf16(current_icon, CUSTOM_MAX_LENGTH),
        }
    }

    /// `getIcon`.
    pub fn icon(&self) -> String {
        self.custom.trim().to_string()
    }

    /// Draws the dialog; `Some` when it closed.
    pub fn ui(&mut self, ui: &mut Ui) -> Option<IconChoice> {
        let mut choice = None;
        egui::Grid::new("icon grid")
            .spacing([4.0, 4.0])
            .show(ui, |ui| {
                for (i, glyph) in ICONS.iter().enumerate() {
                    let current = *glyph == self.current;
                    let button = egui::Button::new(RichText::new(*glyph).size(20.0))
                        .min_size(egui::vec2(44.0, 44.0))
                        .stroke(if current {
                            egui::Stroke::new(2.0, egui::Color32::from_rgb(0x50, 0xc8, 0x78))
                        } else {
                            egui::Stroke::new(
                                1.0,
                                egui::Color32::from_rgba_unmultiplied(80, 80, 80, 200),
                            )
                        });
                    if ui.add(button).clicked() {
                        self.custom = glyph.to_string();
                        choice = Some(IconChoice::Chosen(self.icon()));
                    }
                    if (i + 1) % ICONS_PER_ROW == 0 {
                        ui.end_row();
                    }
                }
            });
        ui.horizontal(|ui| {
            ui.label("Custom:");
            let before = self.custom.clone();
            if ui
                .add(egui::TextEdit::singleline(&mut self.custom).hint_text("text or emoji"))
                .changed()
            {
                self.custom = limit_insert(&before, &self.custom, CUSTOM_MAX_LENGTH);
            }
            if ui.button("No Icon").clicked() {
                self.custom.clear();
                choice = Some(IconChoice::Chosen(String::new()));
            }
        });
        // SimpleIconDialog: QDialogButtonBox(Ok | Cancel), the custom field first.
        let spec = caspar_common::button_box::ButtonBoxSpec::new(&[
            caspar_common::button_box::StandardButton::Ok,
            caspar_common::button_box::StandardButton::Cancel,
        ]);
        let r = caspar_common::dialog::ButtonBox::new(&spec)
            .field_first(true)
            .show(ui);
        if r.accepted {
            choice = Some(IconChoice::Chosen(self.icon()));
        } else if r.rejected {
            choice = Some(IconChoice::Cancelled);
        }
        choice
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_are_six_rows_of_six() {
        assert_eq!(ICONS.len(), 36);
        assert_eq!(ICONS[0], "\u{25b6}");
        assert_eq!(ICONS[35], "\u{1f3af}");
    }

    // difference: ops/simple-mode-icon-picker
    #[test]
    fn custom_icons_are_four_utf16_units_trimmed() {
        assert_eq!(limit_utf16("ABCDE", 4), "ABCD");
        // Two astral emoji are four units.
        assert_eq!(
            limit_utf16("\u{1f534}\u{1f535}\u{1f7e2}", 4),
            "\u{1f534}\u{1f535}"
        );
        let dialog = SimpleIconDialog::new(" GO ");
        assert_eq!(dialog.icon(), "GO");
        assert_eq!(SimpleIconDialog::new("TOOLONG").custom, "TOOL");
    }

    /// Typing into a full Custom field keeps what was there, as
    /// `setMaxLength(4)` truncates the insertion.
    #[test]
    fn typing_into_a_full_custom_field_keeps_it() {
        assert_eq!(limit_insert("GOAL", "XGOAL", 4), "GOAL");
        assert_eq!(limit_insert("GOA", "GOXYA", 4), "GOXA");
        assert_eq!(limit_insert("GO", "GOAL", 4), "GOAL");
        assert_eq!(limit_insert("GOAL", "GXL", 4), "GXL");
        assert_eq!(limit_insert("GO", "G\u{1f534}\u{1f535}O", 4), "G\u{1f534}O");
    }
}

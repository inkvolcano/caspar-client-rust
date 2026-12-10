//! About, Help, What's New and the Simple Mode icon picker.
//!
//! Source: src/Widgets/AboutDialog.{cpp,ui}, HelpDialog.{cpp,ui},
//! WhatsNewDialog.cpp, SimpleIconDialog.cpp.

use egui::{RichText, Ui};

use crate::host::SettingsBackend;

/// What the About dialog shows about this build.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BuildInfo {
    /// Major version.
    pub major: u32,
    /// Minor version.
    pub minor: u32,
    /// Revision.
    pub revision: u32,
    /// Build time stamp.
    pub build_timestamp: String,
    /// Build revision.
    pub build_revision: String,
    /// Database version.
    pub database_version: String,
    /// The toolkit line: the original names its Qt; this names egui.
    pub toolkit: String,
    /// Pointer width in bits.
    pub pointer_bits: u32,
}

impl BuildInfo {
    /// This crate's build, with the version given by the client.
    pub fn current(major: u32, minor: u32, revision: u32, database_version: &str) -> Self {
        BuildInfo {
            major,
            minor,
            revision,
            build_timestamp: option_env!("CASPAR_BUILD_TIMESTAMP")
                .unwrap_or("")
                .to_string(),
            build_revision: option_env!("CASPAR_BUILD_REVISION")
                .unwrap_or("")
                .to_string(),
            database_version: database_version.to_string(),
            toolkit: "egui".to_string(),
            pointer_bits: usize::BITS,
        }
    }

    /// The five lines under the logo.
    pub fn lines(&self) -> [String; 5] {
        [
            format!(
                "CasparCG Client {}.{}.{}",
                self.major, self.minor, self.revision
            ),
            format!("Based on {} ({} bit)", self.toolkit, self.pointer_bits),
            format!("Built on {}", self.build_timestamp),
            format!("From revision {}", self.build_revision),
            format!("Database revision {}", self.database_version),
        ]
    }
}

/// Where the About dialog's licence link goes.
pub const LICENSE_URL: &str = "https://raw.githubusercontent.com/CasparCG/Client/main/LICENSE";
/// Where the About dialog's website link goes.
pub const WEBSITE_URL: &str = "http://casparcg.com/";

/// The trademark line NDI's licence asks for in an application's About box,
/// with the link to ndi.video it asks for beside it. The original's About box
/// has neither (DIFFERENCES.md).
pub const NDI_TRADEMARK: &str = "NDI® is a registered trademark of Vizrt NDI AB.";
/// Where [`NDI_TRADEMARK`] links to.
pub const NDI_URL: &str = "https://ndi.video/";

/// The About window's title, for the host's window (`AboutDialog.ui`).
pub const ABOUT_TITLE: &str = "About";

/// Returns true when OK is pressed.
pub fn about_ui(ui: &mut Ui, info: &BuildInfo) -> bool {
    let lines = info.lines();
    ui.heading(&lines[0]);
    for line in &lines[1..] {
        ui.label(line);
    }
    ui.add_space(8.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.label("CasparCG Client is distributed under the GNU General Public License GPLv3 or higher, see ");
        ui.hyperlink_to("LICENSE", LICENSE_URL);
        ui.label(" for details.");
    });
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.label("More information is available at ");
        ui.hyperlink_to("casparcg.com", WEBSITE_URL);
        ui.label(".");
    });
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.label(format!("{NDI_TRADEMARK} See "));
        ui.hyperlink_to("ndi.video", NDI_URL);
        ui.label(".");
    });
    ui.add_space(8.0);
    ok_row(ui)
}

/// The `.ui` dialogs' lone OK: right-aligned, `Qt::NoFocus` (so Enter does
/// nothing), Alt+O presses it and Esc closes the dialog. True when closed.
pub fn ok_row(ui: &mut Ui) -> bool {
    let row = caspar_common::button_box::FixedRow::new()
        .stretch()
        .no_focus_button("&OK");
    let r = caspar_common::dialog::fixed_row(ui, &row, &|_| true, true, false);
    r.clicked.is_some() || r.rejected
}

/// The keys the Help dialog lists, as the original's text.
pub const HELP_TEXT: &str = include_str!("help.txt");

/// Returns true when OK is pressed.
pub fn help_ui(ui: &mut Ui) -> bool {
    egui::ScrollArea::vertical()
        .max_height(480.0)
        .show(ui, |ui| {
            let mut text = HELP_TEXT;
            ui.add(
                egui::TextEdit::multiline(&mut text)
                    .desired_width(f32::INFINITY)
                    .font(egui::TextStyle::Monospace),
            );
        });
    ok_row(ui)
}

// ── What's New ───────────────────────────────────────────────

/// A block of the change list as the egui view draws it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
    /// A heading of this level.
    Heading(u8, String),
    /// A paragraph.
    Paragraph(String),
    /// A list item.
    Item(String),
}

/// The change list (CHANGES.html) in blocks egui can draw: headings,
/// paragraphs and list items, with every other tag dropped and entities
/// decoded. The original shows the HTML in a QTextBrowser.
pub fn html_blocks(html: &str) -> Vec<Block> {
    let body = match (html.find("<body"), html.rfind("</body>")) {
        (Some(start), Some(end)) if start < end => {
            let open_end = html[start..]
                .find('>')
                .map(|i| start + i + 1)
                .unwrap_or(start);
            &html[open_end..end]
        }
        _ => html,
    };
    let mut blocks = Vec::new();
    let mut current: Option<(u8, String)> = None; // (kind: 0 p, 1-6 h, 9 li)
    let mut text = String::new();
    let mut rest = body;
    let flush = |blocks: &mut Vec<Block>, kind: Option<u8>, text: &mut String| {
        let line = crate::qt::simplified(&decode_entities(text));
        text.clear();
        if line.is_empty() {
            return;
        }
        blocks.push(match kind {
            Some(h @ 1..=6) => Block::Heading(h, line),
            Some(9) => Block::Item(line),
            _ => Block::Paragraph(line),
        });
    };
    while !rest.is_empty() {
        if let Some(stripped) = rest.strip_prefix('<') {
            let end = stripped.find('>').map(|i| i + 1).unwrap_or(stripped.len());
            let tag = stripped[..end.saturating_sub(1)]
                .trim()
                .to_ascii_lowercase();
            rest = &stripped[end.min(stripped.len())..];
            let name: String = tag
                .trim_start_matches('/')
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric())
                .collect();
            let kind = match name.as_str() {
                "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                    Some(name[1..].parse::<u8>().unwrap_or(3))
                }
                "li" => Some(9),
                "p" | "div" | "ul" | "ol" | "br" | "tr" | "table" => Some(0),
                _ => None,
            };
            if let Some(kind) = kind {
                flush(&mut blocks, current.as_ref().map(|c| c.0), &mut text);
                current = if tag.starts_with('/') || name == "br" {
                    None
                } else {
                    Some((kind, String::new()))
                };
            }
            continue;
        }
        let next = rest.find('<').unwrap_or(rest.len());
        text.push_str(&rest[..next]);
        rest = &rest[next..];
    }
    flush(&mut blocks, current.map(|c| c.0), &mut text);
    blocks
}

fn decode_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let after = &rest[at..];
        let Some(end) = after.find(';').filter(|e| *e <= 10) else {
            out.push('&');
            rest = &after[1..];
            continue;
        };
        let entity = &after[1..end];
        let decoded = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" | "#39" => Some('\''),
            "nbsp" => Some('\u{a0}'),
            "mdash" => Some('\u{2014}'),
            "ndash" => Some('\u{2013}'),
            "rarr" => Some('\u{2192}'),
            "middot" => Some('\u{b7}'),
            _ => entity
                .strip_prefix("#x")
                .and_then(|h| u32::from_str_radix(h, 16).ok())
                .or_else(|| entity.strip_prefix('#').and_then(|d| d.parse().ok()))
                .and_then(char::from_u32),
        };
        match decoded {
            Some(c) => {
                out.push(c);
                rest = &after[end + 1..];
            }
            None => {
                out.push('&');
                rest = &after[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// The What's New window: the change list and "Don't show on startup".
pub struct WhatsNewDialog {
    /// Whether "hide on startup" is ticked.
    pub hide_on_startup: bool,
    /// The change list.
    pub blocks: Vec<Block>,
    /// Each block's height at a width, measured once, so a frame lays out
    /// only the blocks in view. The list is long (CHANGES.html is over
    /// 300 KB): laying all of it out every frame kept about 50 MB of text
    /// layouts alive while the window was open (tests/leaks).
    heights: Option<(f32, Vec<f32>)>,
}

impl WhatsNewDialog {
    /// The window title, for the host's window.
    pub const TITLE: &'static str = "What's New";

    /// `html` is CHANGES.html, or `None` when it could not be read.
    pub fn new(backend: &dyn SettingsBackend, html: Option<&str>) -> Self {
        let blocks = match html {
            Some(html) => html_blocks(html),
            None => vec![Block::Paragraph("Could not load changes.".into())],
        };
        WhatsNewDialog {
            hide_on_startup: backend.config("HideWhatsNew") == "true",
            blocks,
            heights: None,
        }
    }

    /// `showOnStartupIfEnabled`.
    pub fn show_on_startup(backend: &dyn SettingsBackend) -> bool {
        backend.config("HideWhatsNew") != "true"
    }

    /// OK: the tick is saved. Only OK saves it.
    pub fn accept(&self, backend: &mut dyn SettingsBackend) {
        backend.set_config(
            "HideWhatsNew",
            if self.hide_on_startup {
                "true"
            } else {
                "false"
            },
        );
    }

    /// Returns true when OK is pressed (and the setting saved).
    pub fn ui(&mut self, ui: &mut Ui, backend: &mut dyn SettingsBackend) -> bool {
        let mut ok = false;
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.hide_on_startup, "Don't show on startup");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("OK").clicked() {
                    ok = true;
                }
            });
        });
        if ok {
            self.accept(backend);
        }
        let blocks = &self.blocks;
        let heights = &mut self.heights;
        egui::ScrollArea::vertical().show_viewport(ui, |ui, viewport| {
            let width = ui.available_width();
            let gap = ui.spacing().item_spacing.y;
            let origin = ui.max_rect().min;
            if heights.as_ref().is_none_or(|(at, _)| *at != width) {
                // Each block laid out once, unseen, for its height.
                let measured = blocks
                    .iter()
                    .map(|block| {
                        let rect =
                            egui::Rect::from_min_size(origin, egui::vec2(width, f32::INFINITY));
                        let mut child =
                            ui.new_child(egui::UiBuilder::new().max_rect(rect).invisible());
                        draw_block(&mut child, block);
                        child.min_rect().height()
                    })
                    .collect();
                *heights = Some((width, measured));
            }
            let Some((_, heights)) = heights.as_ref() else {
                return;
            };
            let mut top = 0.0;
            for (block, height) in blocks.iter().zip(heights) {
                let bottom = top + height;
                if bottom >= viewport.min.y && top <= viewport.max.y {
                    let rect = egui::Rect::from_min_size(
                        origin + egui::vec2(0.0, top),
                        egui::vec2(width, *height),
                    );
                    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                        draw_block(ui, block)
                    });
                }
                top = bottom + gap;
            }
            // The whole list's height, so the scroll bar is right.
            ui.expand_to_include_rect(egui::Rect::from_min_size(
                origin,
                egui::vec2(width, (top - gap).max(0.0)),
            ));
        });
        ok
    }
}

/// One block of the change list.
fn draw_block(ui: &mut Ui, block: &Block) {
    match block {
        Block::Heading(level, text) => {
            let size = match level {
                1 => 22.0,
                2 => 18.0,
                _ => 15.0,
            };
            ui.add_space(6.0);
            ui.label(RichText::new(text).strong().size(size));
        }
        Block::Paragraph(text) => {
            ui.label(text);
        }
        Block::Item(text) => {
            ui.horizontal_wrapped(|ui| {
                ui.label("\u{2022}");
                ui.label(text);
            });
        }
    }
}

// ── Simple Mode icon ─────────────────────────────────────────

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
            if ui
                .add(egui::TextEdit::singleline(&mut self.custom).hint_text("text or emoji"))
                .changed()
            {
                self.custom = limit_utf16(&self.custom, CUSTOM_MAX_LENGTH);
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
    use crate::mock::MemoryBackend;

    // difference: panel-settings/about-says-based-egui-where-original
    #[test]
    fn about_lines_follow_the_original() {
        let info = BuildInfo {
            major: 2,
            minor: 4,
            revision: 316,
            build_timestamp: "2026-12-10".into(),
            build_revision: "abc123".into(),
            database_version: "262".into(),
            toolkit: "egui".into(),
            pointer_bits: 64,
        };
        assert_eq!(
            info.lines(),
            [
                "CasparCG Client 2.4.316".to_string(),
                "Based on egui (64 bit)".to_string(),
                "Built on 2026-12-10".to_string(),
                "From revision abc123".to_string(),
                "Database revision 262".to_string(),
            ]
        );
    }

    // difference: panel-settings/about-adds-line-under-casparcg-com
    #[test]
    fn about_carries_the_ndi_trademark_line() {
        // The wording NDI's SDK licence prescribes, and the link it asks for.
        assert_eq!(
            NDI_TRADEMARK,
            "NDI\u{ae} is a registered trademark of Vizrt NDI AB."
        );
        assert_eq!(NDI_URL, "https://ndi.video/");
    }

    #[test]
    fn help_lists_the_default_keys() {
        assert!(HELP_TEXT.starts_with("Default keys."));
        assert!(HELP_TEXT.contains("F1\nFunction: Stop\n"));
        assert!(HELP_TEXT.ends_with("Description: Show this help dialog."));
    }

    #[test]
    fn whats_new_saves_its_tick_only_on_ok() {
        let mut backend = MemoryBackend::new();
        assert!(WhatsNewDialog::show_on_startup(&backend));
        let mut dialog = WhatsNewDialog::new(&backend, None);
        assert_eq!(
            dialog.blocks,
            vec![Block::Paragraph("Could not load changes.".into())]
        );
        dialog.hide_on_startup = true;
        assert!(backend.writes.is_empty());
        dialog.accept(&mut backend);
        assert_eq!(backend.config("HideWhatsNew"), "true");
        assert!(!WhatsNewDialog::show_on_startup(&backend));
        assert!(WhatsNewDialog::new(&backend, Some("")).hide_on_startup);
    }

    // difference: panel-settings/what-s-new-renders-release-notes
    #[test]
    fn change_list_html_becomes_blocks() {
        let html = "<html><head><title>x</title></head><body><h1>Changes</h1>\n<h2>Build 316</h2><ul><li>Reset Section &amp; restart notes</li>\n<li>Search &mdash; every row</li></ul><p>Plain <b>bold</b>\ntext&#33;</p></body></html>";
        assert_eq!(
            html_blocks(html),
            vec![
                Block::Heading(1, "Changes".into()),
                Block::Heading(2, "Build 316".into()),
                Block::Item("Reset Section & restart notes".into()),
                Block::Item("Search \u{2014} every row".into()),
                Block::Paragraph("Plain bold text!".into()),
            ]
        );
    }

    #[test]
    fn icons_are_six_rows_of_six() {
        assert_eq!(ICONS.len(), 36);
        assert_eq!(ICONS[0], "\u{25b6}");
        assert_eq!(ICONS[35], "\u{1f3af}");
    }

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
}

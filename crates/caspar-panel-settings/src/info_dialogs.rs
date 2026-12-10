//! About, Help, What's New and the Simple Mode icon picker.
//!
//! Source: src/Widgets/AboutDialog.{cpp,ui}, HelpDialog.{cpp,ui},
//! WhatsNewDialog.cpp, SimpleIconDialog.cpp.

use egui::{Pos2, Rect, RichText, Ui, Vec2};

use crate::change_list::{self, Document, Layout};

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

/// The What's New window (`WhatsNewDialog.cpp`): "Don't show on startup" and
/// OK in a row above a `QTextBrowser` showing CHANGES.html, laid out as
/// [`change_list`] says Qt lays it out.
pub struct WhatsNewDialog {
    /// Whether "hide on startup" is ticked.
    pub hide_on_startup: bool,
    /// The change list.
    pub doc: Document,
    /// Where every block goes at the browser's width, worked out once per
    /// width: a frame then lays out only the blocks in view. The list is
    /// long (CHANGES.html is over 300 KB): keeping every block's text
    /// layout alive kept about 50 MB while the window was open (tests/leaks).
    layout: Option<Layout>,
    /// Where the browser scrolls to next frame (a document y).
    jump: Option<Jump>,
    /// What the window adds round its inside (title bar, frame), measured
    /// in its first frame, and the frames it has been drawn in.
    chrome: Vec2,
    frames: u32,
    /// The inside as last drawn.
    inside: Rect,
    /// The browser's view width when it differed from the layout's.
    view_width: Option<f32>,
}

/// A scroll asked for, done once the layout is known.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Jump {
    Block(usize),
    End,
}

/// `QVBoxLayout`'s margins and spacing in the dialog (the style's 11 and 6).
const MARGIN: f32 = 11.0;
const SPACING: f32 = 6.0;
/// The OK button's size, and the checkbox's, as the C++ dialog lays them out.
const OK_SIZE: Vec2 = Vec2::new(77.0, 23.0);
const CHECK_SIZE: Vec2 = Vec2::new(144.0, 18.0);
/// How long a frame may spend laying the list out.
const LAYOUT_SLICE: std::time::Duration = std::time::Duration::from_millis(8);

impl WhatsNewDialog {
    /// The window title, for the host's window.
    pub const TITLE: &'static str = "What's New";
    /// `resize(700, 740)`: the dialog's inside.
    pub const SIZE: Vec2 = Vec2::new(700.0, 740.0);

    /// `html` is CHANGES.html, or `None` when it could not be read.
    pub fn new(backend: &dyn SettingsBackend, html: Option<&str>) -> Self {
        let doc = match html {
            Some(html) => change_list::parse(html),
            None => Document::plain("Could not load changes."),
        };
        WhatsNewDialog {
            hide_on_startup: backend.config("HideWhatsNew") == "true",
            doc,
            layout: None,
            jump: None,
            chrome: Vec2::ZERO,
            frames: 0,
            inside: Rect::NOTHING,
            view_width: None,
        }
    }

    /// Follows a link in the list: an in-page one (`#id`) scrolls to its
    /// block, as the original's QTextBrowser does; a web address opens in the
    /// browser (`setOpenExternalLinks(true)`). Returns false for an in-page
    /// link with no such anchor.
    pub fn follow(&mut self, ctx: &egui::Context, href: &str) -> bool {
        if href.starts_with('#') {
            match self.doc.target(href) {
                Some(index) => {
                    self.jump = Some(Jump::Block(index));
                    ctx.request_repaint();
                    true
                }
                None => false,
            }
        } else {
            ctx.open_url(egui::OpenUrl::new_tab(href));
            true
        }
    }

    /// Where the inside (the original's 700 x 740) was last drawn.
    pub fn inside_rect(&self) -> Rect {
        self.inside
    }

    /// Whether the whole list is laid out (it is, a slice per frame, after
    /// the window opens or changes width).
    pub fn laid_out(&self) -> bool {
        self.layout.as_ref().is_some_and(|l| l.done(&self.doc))
    }

    /// Scrolls to the end of the list next frame.
    pub fn scroll_to_end(&mut self) {
        self.jump = Some(Jump::End);
    }

    /// The block an in-page link goes to (`#rust-client`), if any.
    pub fn anchor(&self, href: &str) -> Option<usize> {
        self.doc.target(href)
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

    /// The dialog as the original `exec()`s it: its own window, 700 x 740
    /// inside, centred on the main window, keeping the main window's keys
    /// while it is up. Returns true once it is closed: OK (the tick saved),
    /// Esc or the title bar's close (`reject`: not saved).
    pub fn show(&mut self, ctx: &egui::Context, backend: &mut dyn SettingsBackend) -> bool {
        caspar_common::dialog::mark_exec(ctx);
        let mut open = true;
        let mut closed = false;
        let id = egui::Id::unique(Some(Self::TITLE));
        let outer = Self::SIZE + self.chrome;
        let mut window = egui::Window::new(Self::TITLE)
            .id(id)
            .collapsible(false)
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .default_size(outer)
            .min_size(Vec2::new(2.0 * MARGIN + CHECK_SIZE.x + OK_SIZE.x, 120.0) + self.chrome)
            .frame(egui::Frame::window(&ctx.global_style()).inner_margin(0.0))
            .open(&mut open);
        // egui sizes a window from the outside (title bar included); the
        // original's 700 x 740 is the inside. The first frame measures what
        // the title bar and frame add, the second sets the size from it.
        if self.frames < 2 {
            window = window.fixed_size(outer);
        }
        window.show(ctx, |ui| {
            let active = caspar_common::dialog::window_is_active(ui, id);
            if active && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                closed = true;
            }
            if self.ui(ui, backend) {
                closed = true;
            }
        });
        if self.frames == 0 {
            if let Some(rect) = ctx.memory(|m| m.area_rect(id)) {
                self.chrome = (rect.size() - self.inside.size()).max(Vec2::ZERO);
                ctx.request_repaint();
            }
        }
        self.frames = self.frames.saturating_add(1);
        closed || !open
    }

    /// Returns true when OK is pressed (and the setting saved).
    pub fn ui(&mut self, ui: &mut Ui, backend: &mut dyn SettingsBackend) -> bool {
        let whole = ui.available_rect_before_wrap();
        self.inside = whole;
        ui.allocate_rect(whole, egui::Sense::hover());
        let origin = whole.min;
        // Top bar: checkbox on left, OK on right.
        let row_top = origin.y + MARGIN;
        let check = Rect::from_min_size(
            Pos2::new(
                origin.x + MARGIN,
                row_top + ((OK_SIZE.y - CHECK_SIZE.y) / 2.0).ceil(),
            ),
            CHECK_SIZE,
        );
        ui.put(
            check,
            egui::Checkbox::new(&mut self.hide_on_startup, "Don't show on startup"),
        );
        let ok_rect = Rect::from_min_size(
            Pos2::new(whole.max.x - MARGIN - OK_SIZE.x, row_top),
            OK_SIZE,
        );
        let mut ok = ui.put(ok_rect, egui::Button::new("OK")).clicked();
        // `setDefault(true)`: Enter presses OK.
        let id = ui.scope_id().with("whats-new-browser");
        if caspar_common::dialog::window_is_active(ui, ui.layer_id().id)
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter))
        {
            ok = true;
        }
        let browser = Rect::from_min_max(
            Pos2::new(origin.x + MARGIN, row_top + OK_SIZE.y + SPACING),
            Pos2::new(whole.max.x - MARGIN, whole.max.y - MARGIN),
        );
        self.browser(ui, browser, id);
        if ok {
            self.accept(backend);
        }
        ok
    }

    /// The `QTextBrowser`: a 1 px frame round the page, scrolling both ways.
    fn browser(&mut self, ui: &mut Ui, rect: Rect, id: egui::Id) {
        let painter = ui.painter();
        painter.rect_filled(rect, 0.0, change_list::PAGE);
        painter.rect_stroke(
            rect,
            0.0,
            egui::Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color),
            egui::StrokeKind::Inside,
        );
        let inner = rect.shrink(1.0);
        // The page's width is the scroll area's view less the vertical bar
        // (one drawn over the view is kept clear too), as last drawn.
        let scroll_style = ui.spacing().scroll;
        let bar = if scroll_style.floating {
            scroll_style.bar_width + scroll_style.bar_outer_margin
        } else {
            scroll_style.allocated_width()
        };
        let viewport = self
            .view_width
            .or_else(|| self.layout.as_ref().map(|l| l.width))
            .unwrap_or(inner.width() - bar)
            .max(1.0);
        if self.layout.as_ref().is_none_or(|l| l.width != viewport) {
            self.layout = Some(Layout::start(viewport));
        }
        // A slice of the list each frame until it is all laid out, more
        // while a jump waits for its block.
        if let Some(layout) = self.layout.as_mut() {
            if !layout.done(&self.doc) {
                layout.advance(ui, &self.doc, LAYOUT_SLICE);
                ui.ctx().request_repaint();
            }
        }
        let Some(layout) = self.layout.as_ref() else {
            return;
        };
        let ready = |jump: Jump| match jump {
            Jump::Block(index) => index < layout.placed.len(),
            Jump::End => layout.done(&self.doc),
        };
        let mut scroll = egui::ScrollArea::both()
            .id_salt(id)
            .auto_shrink([false, false]);
        match self.jump.take_if(|jump| ready(*jump)) {
            Some(Jump::Block(index)) => {
                if let Some(placed) = layout.placed.get(index) {
                    scroll = scroll.vertical_scroll_offset(placed.y);
                }
            }
            Some(Jump::End) => scroll = scroll.vertical_scroll_offset(layout.size.y),
            None => {}
        }
        let doc = &self.doc;
        let mut clicked: Option<String> = None;
        let mut seen = viewport;
        ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
            scroll.show_viewport(ui, |ui, view| {
                // A floating bar is drawn over the view: keep the page
                // out from under it, as Qt's bar takes its own room.
                let scroll = ui.spacing().scroll;
                let over = if scroll.floating {
                    scroll.bar_width + scroll.bar_outer_margin
                } else {
                    0.0
                };
                seen = ui.clip_rect().width() - over;
                let origin = ui.max_rect().min;
                let page = Rect::from_min_size(origin, layout.size);
                let response = ui.allocate_rect(page, egui::Sense::click());
                let pointer = response.hover_pos();
                let mut hovered = None;
                for index in layout.visible(view.min.y, view.max.y) {
                    if let Some(href) = change_list::paint(ui, doc, layout, index, origin, pointer)
                    {
                        hovered = Some(href);
                    }
                }
                if let Some(href) = hovered {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    if response.clicked() {
                        clicked = Some(href);
                    }
                }
            });
        });
        // The view turned out another width (the window was resized): lay
        // out again next frame.
        if (seen - viewport).abs() > 0.5 {
            self.view_width = Some(seen);
            ui.ctx().request_repaint();
        } else {
            self.view_width = None;
        }
        if let Some(href) = clicked {
            let ctx = ui.ctx().clone();
            self.follow(&ctx, &href);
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
        let texts: Vec<String> = dialog.doc.blocks.iter().map(|b| b.text()).collect();
        assert_eq!(texts, ["Could not load changes."]);
        dialog.hide_on_startup = true;
        assert!(backend.writes.is_empty());
        dialog.accept(&mut backend);
        assert_eq!(backend.config("HideWhatsNew"), "true");
        assert!(!WhatsNewDialog::show_on_startup(&backend));
        assert!(WhatsNewDialog::new(&backend, Some("")).hide_on_startup);
    }

    // difference: panel-settings/what-s-new-renders-release-notes
    #[test]
    fn change_list_keeps_links_and_anchors() {
        let html = "<body><div class=\"toc\"><b>Contents</b>\n<a href=\"#rust-client\">The Rust Client</a><br>\n<a href=\"#later\">Later</a></div>\n<h2 id=\"rust-client\">The Rust Client</h2>\n<p>See <a href=\"https://github.com/CasparCG/client/issues/271\">#271</a> and\n<a href=\"#later\">below</a>.</p><a name=\"later\"></a><h3>Later</h3></body>";
        let dialog = WhatsNewDialog::new(&MemoryBackend::new(), Some(html));
        let texts: Vec<String> = dialog.doc.blocks.iter().map(|b| b.text()).collect();
        assert_eq!(
            texts,
            [
                "Contents The Rust Client\nLater",
                "The Rust Client",
                "See #271 and below.",
                "Later",
            ]
        );
        assert_eq!(dialog.doc.blocks[0].links(), ["#rust-client", "#later"]);
        // Upper case kept: web addresses are case-sensitive.
        assert_eq!(
            dialog.doc.blocks[2].links(),
            ["https://github.com/CasparCG/client/issues/271", "#later"]
        );
        assert_eq!(dialog.anchor("#rust-client"), Some(1));
        assert_eq!(dialog.anchor("#later"), Some(3));
        assert_eq!(dialog.anchor("#nowhere"), None);
        assert_eq!(dialog.anchor("rust-client"), None);
    }

    #[test]
    fn every_in_page_link_of_the_shipped_change_list_lands() {
        let html = include_str!("../../../docs/user/CHANGES.html");
        let dialog = WhatsNewDialog::new(&MemoryBackend::new(), Some(html));
        let mut links = 0;
        for block in &dialog.doc.blocks {
            for href in block.links() {
                links += 1;
                if href.starts_with('#') {
                    assert!(dialog.anchor(href).is_some(), "{href} goes nowhere");
                } else {
                    assert!(href.starts_with("https://"), "{href}");
                }
            }
        }
        assert!(links > 100, "only {links} links found");
        // The contents' first line goes to the Rust client's section.
        let at = dialog.anchor("#rust-client").unwrap();
        assert_eq!(dialog.doc.blocks[at].text(), "The Rust Client");
    }

    // difference: panel-settings/what-s-new-renders-release-notes
    #[test]
    fn following_a_link_scrolls_or_opens() {
        let ctx = egui::Context::default();
        let html = "<body><p><a href=\"#b\">to b</a> <a href=\"https://ndi.video/\">ndi</a></p><h2 id=\"b\">B</h2></body>";
        let mut dialog = WhatsNewDialog::new(&MemoryBackend::new(), Some(html));
        assert!(dialog.follow(&ctx, "#b"));
        assert_eq!(dialog.jump, Some(Jump::Block(1)));
        assert!(!dialog.follow(&ctx, "#missing"));
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let ctx = ui.ctx().clone();
            dialog.follow(&ctx, "https://ndi.video/");
        });
        out.textures_delta.clear();
        let opened: Vec<&str> = out
            .platform_output
            .commands
            .iter()
            .filter_map(|c| match c {
                egui::OutputCommand::OpenUrl(u) => Some(u.url.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(opened, ["https://ndi.video/"]);
    }

    #[test]
    fn the_dialog_is_laid_out_like_the_original() {
        // WhatsNewDialog.cpp: resize(700, 740); the QVBoxLayout puts the
        // checkbox at (11, 13), OK at (612, 11) 77 x 23 and the browser at
        // (11, 40) 678 x 689 (tests/visual/whats-new, VISUAL_DUMP=1).
        let ctx = egui::Context::default();
        let mut dialog = WhatsNewDialog::new(&MemoryBackend::new(), Some("<body><p>x</p></body>"));
        let mut backend = MemoryBackend::new();
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, WhatsNewDialog::SIZE)),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| {
            dialog.ui(ui, &mut backend);
        });
        out.textures_delta.clear();
        let layout = dialog.layout.as_ref().expect("laid out");
        let scroll = ctx.global_style().spacing.scroll;
        let bar = if scroll.floating {
            scroll.bar_width + scroll.bar_outer_margin
        } else {
            scroll.allocated_width()
        };
        // The browser's inside, less the vertical bar.
        assert_eq!(layout.width, 678.0 - 2.0 - bar);
        assert_eq!(dialog.inside_rect().size(), WhatsNewDialog::SIZE);
        // The list is laid out a slice per frame, not all at once.
        let html = include_str!("../../../docs/user/CHANGES.html");
        let mut dialog = WhatsNewDialog::new(&backend, Some(html));
        let mut frames = 0;
        loop {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, WhatsNewDialog::SIZE)),
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                dialog.ui(ui, &mut backend);
            });
            out.textures_delta.clear();
            frames += 1;
            if dialog.layout.as_ref().unwrap().done(&dialog.doc) {
                break;
            }
            assert!(frames < 10_000);
        }
        assert!(frames > 1, "laid out in one frame");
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

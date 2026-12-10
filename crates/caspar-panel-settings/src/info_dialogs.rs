//! About, Help and What's New, plus the Simple Mode icon picker (ported in
//! caspar-ops, re-exported here).
//!
//! Source: src/Widgets/AboutDialog.{cpp,ui}, HelpDialog.{cpp,ui},
//! WhatsNewDialog.cpp.

use egui::{Pos2, Rect, Ui, Vec2};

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

/// AboutDialog.ui's size: fixed, the widgets at their `.ui` places.
pub const ABOUT_SIZE: [f32; 2] = [541.0, 278.0];

/// The original's `:/Graphics/Images/CasparCG.png`, shown at 128 px. The
/// host installs egui's image loaders (`egui_extras::install_image_loaders`).
pub const ABOUT_LOGO: &[u8] = include_bytes!("../assets/CasparCG.png");

/// Returns true when OK is pressed. Draws at AboutDialog.ui's absolute
/// geometry (the dialog has no layout): logo at (50, 18) 128x128, the five
/// lines at x 233 from y 19 (the first 20 px apart, then 15), the licence
/// text at (233, 119) 251 wide, OK at (233, 245) 75x22. Give it the whole
/// window with no margin.
pub fn about_ui(ui: &mut Ui, info: &BuildInfo) -> bool {
    let origin = ui.max_rect().min;
    let at = |x: f32, y: f32, w: f32, h: f32| {
        egui::Rect::from_min_size(origin + egui::vec2(x, y), egui::vec2(w, h))
    };
    ui.put(
        at(50.0, 18.0, 128.0, 128.0),
        egui::Image::from_bytes("bytes://caspar-about-logo.png", ABOUT_LOGO)
            .fit_to_exact_size(egui::vec2(128.0, 128.0)),
    );
    let lines = info.lines();
    let tops = [19.0, 39.0, 54.0, 69.0, 84.0];
    for (line, top) in lines.iter().zip(tops) {
        let mut row = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(at(233.0, top, 261.0, 16.0))
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        row.add(egui::Label::new(line).extend());
    }
    let licence = at(233.0, 119.0, 251.0, 121.0);
    let mut block = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(licence)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    block.spacing_mut().item_spacing.y = 0.0;
    block.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.label("CasparCG Client is distributed under the GNU General Public License GPLv3 or higher, see ");
        ui.hyperlink_to("LICENSE", LICENSE_URL);
        ui.label(" for details.");
    });
    block.add_space(15.0);
    block.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.label("More information is available at ");
        ui.hyperlink_to("casparcg.com", WEBSITE_URL);
        ui.label(".");
    });
    // The NDI line the original lacks (DIFFERENCES.md), small, beside OK
    // where the original has nothing.
    let mut ndi = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(at(316.0, 243.0, 215.0, 30.0))
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    ndi.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
    ndi.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.label(egui::RichText::new(format!("{NDI_TRADEMARK} See ")).small());
        ui.hyperlink_to(egui::RichText::new("ndi.video").small(), NDI_URL);
        ui.label(egui::RichText::new(".").small());
    });
    // "&OK" at (233, 245), Qt::NoFocus: Alt+O and a click close it, Esc too.
    let mut button = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(at(233.0, 245.0, 75.0, 22.0))
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    let row = caspar_common::button_box::FixedRow::new().no_focus_button("&OK");
    let r = caspar_common::dialog::fixed_row(&mut button, &row, &|_| true, true, false);
    r.clicked.is_some() || r.rejected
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

/// Returns true when OK is pressed. The text is a read-only
/// `QPlainTextEdit` in the window's own font (not a fixed-width one), filling
/// the dialog above the OK row.
pub fn help_ui(ui: &mut Ui) -> bool {
    // HelpDialog.ui's QVBoxLayout: the text view takes what the OK row
    // (23 px, 6 px above it) leaves.
    let button = caspar_common::dialog::push_button_metrics(ui.ctx()).map_or(23.0, |m| m.height);
    let ok_row_height = button + caspar_common::dialog::QT_LAYOUT_SPACING;
    egui::ScrollArea::vertical()
        .max_height((ui.available_height() - ok_row_height).max(60.0))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.add(
                caspar_common::text_field::TextField::multiline_read_only(HELP_TEXT)
                    .desired_width(f32::INFINITY)
                    .font(egui::TextStyle::Body),
            );
        });
    ui.add_space(caspar_common::dialog::QT_LAYOUT_SPACING - ui.spacing().item_spacing.y);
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
    /// The inside as last drawn.
    inside: Rect,
    /// The browser's view width when it differed from the layout's.
    view_width: Option<f32>,
    /// A link had the keyboard focus last frame: Enter is its, not OK's.
    link_focus: bool,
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
            inside: Rect::NOTHING,
            view_width: None,
            link_focus: false,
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

    /// Returns true when OK is pressed (and the setting saved).
    pub fn ui(&mut self, ui: &mut Ui, backend: &mut dyn SettingsBackend) -> bool {
        let whole = ui.available_rect_before_wrap();
        self.inside = whole;
        ui.allocate_rect(whole, egui::Sense::hover());
        let origin = whole.min;
        // WhatsNewDialog: the check box is first in the focus chain, so it
        // has the focus; OK is the default (setDefault), so Enter closes the
        // window (a QCheckBox does not take Enter: taken here first). A link
        // with the focus takes it instead (QTextBrowser follows it).
        let enter = !ui.ctx().any_popup_open()
            && !self.link_focus
            && caspar_common::dialog::window_is_active(ui, egui::Id::unique("What's New"))
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
        // Top bar: checkbox on left, OK on right.
        let row_top = origin.y + MARGIN;
        let check = Rect::from_min_size(
            Pos2::new(
                origin.x + MARGIN,
                row_top + ((OK_SIZE.y - CHECK_SIZE.y) / 2.0).ceil(),
            ),
            CHECK_SIZE,
        );
        caspar_common::os_window::focus_on_open(ui.put(
            check,
            egui::Checkbox::new(&mut self.hide_on_startup, "Don't show on startup"),
        ));
        let ok_rect = Rect::from_min_size(
            Pos2::new(whole.max.x - MARGIN - OK_SIZE.x, row_top),
            OK_SIZE,
        );
        let ok = ui.put(ok_rect, egui::Button::new("OK")).clicked() || enter;
        let id = ui.scope_id().with("whats-new-browser");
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
        let mut link_focus = false;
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
                ui.allocate_rect(page, egui::Sense::hover());
                let mut links = Vec::new();
                for index in layout.visible(view.min.y, view.max.y) {
                    for (n, link) in change_list::paint(ui, doc, layout, index, origin)
                        .into_iter()
                        .enumerate()
                    {
                        links.push((id.with((index, n)), link));
                    }
                }
                // Each piece of a link is a link: the pointer, Tab and
                // Enter follow it, and screen readers hear it.
                for (link_id, link) in links {
                    let response = ui.interact(link.rect, link_id, egui::Sense::click());
                    response.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::Role::Link, true, &link.text)
                    });
                    if response.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if response.gained_focus() {
                        response.scroll_to_me(None);
                    }
                    if response.has_focus() {
                        link_focus = true;
                        // QTextBrowser's focused link: a dotted frame.
                        ui.painter().rect_stroke(
                            link.rect,
                            0.0,
                            ui.visuals().selection.stroke,
                            egui::StrokeKind::Inside,
                        );
                    }
                    if response.clicked() {
                        clicked = Some(link.href);
                    }
                }
            });
        });
        self.link_focus = link_focus;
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

/// The Simple Mode icon picker lives with Simple Mode (caspar-ops), which
/// opens it from Set Icon...; it is re-exported here with the other dialogs.
pub use caspar_ops::ui::simple_icon::{
    limit_utf16, IconChoice, SimpleIconDialog, CUSTOM_MAX_LENGTH, ICONS, ICONS_PER_ROW,
};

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
    fn links_take_tab_and_enter_and_reach_screen_readers() {
        // QTextBrowser: Tab moves through the links, Enter follows the one
        // with the focus, and each is a link to accessibility.
        let html =
            "<body><p>See <a href=\"https://example.com/\">the <b>site</b></a> now.</p></body>";
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut dialog = WhatsNewDialog::new(&MemoryBackend::new(), Some(html));
        let mut backend = MemoryBackend::new();
        let mut pass = |dialog: &mut WhatsNewDialog, events: Vec<egui::Event>| {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, WhatsNewDialog::SIZE)),
                events,
                ..Default::default()
            };
            let mut ok = false;
            let mut out = ctx.run_ui(input, |ui| ok = dialog.ui(ui, &mut backend));
            out.textures_delta.clear();
            (ok, out)
        };
        let key = |key| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        let (_, out) = pass(&mut dialog, Vec::new());
        let update = out.platform_output.accesskit_update.expect("accesskit");
        let links: Vec<Option<String>> = update
            .nodes
            .iter()
            .filter(|(_, n)| n.role() == egui::Role::Link)
            .map(|(_, n)| n.label().map(str::to_owned))
            .collect();
        // "the" and "site" are two runs of one link: one link.
        assert_eq!(links, [Some("the site".to_owned())]);
        let mut tabs = 0;
        while !dialog.link_focus {
            pass(&mut dialog, vec![key(egui::Key::Tab)]);
            tabs += 1;
            assert!(tabs < 5, "Tab never reached the link");
        }
        let (ok, out) = pass(&mut dialog, vec![key(egui::Key::Enter)]);
        assert!(!ok, "Enter on a link is not OK");
        let opened: Vec<&str> = out
            .platform_output
            .commands
            .iter()
            .filter_map(|c| match c {
                egui::OutputCommand::OpenUrl(u) => Some(u.url.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(opened, ["https://example.com/"]);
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
}

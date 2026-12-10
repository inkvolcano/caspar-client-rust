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

/// AboutDialog.ui's size: fixed, the widgets at their `.ui` places.
pub const ABOUT_SIZE: [f32; 2] = [541.0, 278.0];

/// The original's `:/Graphics/Images/CasparCG.png`, shown at 128 px. The
/// host installs egui's image loaders (`egui_extras::install_image_loaders`).
pub const ABOUT_LOGO: &[u8] = include_bytes!("../assets/CasparCG.png");

/// The link colour `AboutDialog.ui`'s licence text sets on its spans
/// (`color:#4673c3; text-decoration: none`), in every theme.
pub const ABOUT_LINK_COLOR: egui::Color32 = egui::Color32::from_rgb(0x46, 0x73, 0xc3);

/// What the theme gives the About box: `#labelApplicationVersion
/// { font-size }` (13 px in every theme's Extended.css, 14 px in Flat's
/// Linux.css) over the window's font for the version line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AboutStyle {
    /// The first line's font size, px.
    pub version_px: f32,
}

/// Qt's line spacing for Open Sans at `px`: its ascent and descent
/// (2189 and 600 of 2048 units) each rounded up, no leading. 17 px at the
/// default 12 px, as the C++ About box's licence lines are.
pub fn open_sans_line_height(px: f32) -> f32 {
    (px * 2189.0 / 2048.0).ceil() + (px * 600.0 / 2048.0).ceil()
}

impl Default for AboutStyle {
    /// Flat on Linux at the default 12 px.
    fn default() -> Self {
        Self { version_px: 14.0 }
    }
}

/// Where a run of the licence text links to, and the run.
const LICENCE_RUNS: &[(&str, Option<&str>)] = &[
    (
        "CasparCG Client is distributed under the GNU General Public License GPLv3 or higher, see ",
        None,
    ),
    ("LICENSE", Some(LICENSE_URL)),
    (" for details.\n\nMore information is available at ", None),
    ("casparcg.com", Some(WEBSITE_URL)),
    (".", None),
];

/// `labelLicense`: one rich-text label 251 px wide, word-wrapped, its two
/// paragraphs an empty one apart, the links coloured and not underlined
/// (`openExternalLinks`: a click opens the browser).
fn licence_job(ui: &Ui, width: f32, line_height: f32) -> egui::text::LayoutJob {
    let font = egui::TextStyle::Body.resolve(ui.style());
    let mut job = egui::text::LayoutJob::default();
    for (text, link) in LICENCE_RUNS {
        job.append(
            text,
            0.0,
            egui::TextFormat {
                font_id: font.clone(),
                line_height: Some(line_height),
                color: if link.is_some() {
                    ABOUT_LINK_COLOR
                } else {
                    egui::Color32::PLACEHOLDER
                },
                ..Default::default()
            },
        );
    }
    // QTextLayout lets the space a line breaks at hang past the edge;
    // egui counts it. "…GPLv3 or higher," is 250.5 px of the label's 251
    // with Open Sans 12 px: without the space's width it would wrap early.
    let space = ui.fonts_mut(|f| f.glyph_width(&font, ' '));
    job.wrap.max_width = width + space;
    job
}

/// The licence label's two links: each run's index in [`LICENCE_RUNS`]
/// and its URL.
fn licence_links() -> impl Iterator<Item = (usize, &'static str)> {
    LICENCE_RUNS
        .iter()
        .enumerate()
        .filter_map(|(i, (_, link))| link.map(|l| (i, l)))
}

/// Returns true when OK is pressed. Draws at AboutDialog.ui's absolute
/// geometry (the dialog has no layout): logo at (50, 18) 128x128, the five
/// lines at x 233 from y 19 (the first 20 px apart, then 15), the licence
/// text at (233, 119) 251 wide, OK at (233, 245) 75x22. Give it the whole
/// window with no margin.
pub fn about_ui(ui: &mut Ui, info: &BuildInfo, style: AboutStyle) -> bool {
    let origin = ui.max_rect().min;
    let at = |x: f32, y: f32, w: f32, h: f32| {
        egui::Rect::from_min_size(origin + egui::vec2(x, y), egui::vec2(w, h))
    };
    // `scaledContents`: QLabel scales the 512 px picture to its 128 px box
    // smoothly (Qt::SmoothTransformation); mipmaps keep egui's downscale
    // from aliasing the same way, at 100 % and at 250 %.
    ui.put(
        at(50.0, 18.0, 128.0, 128.0),
        egui::Image::from_bytes("bytes://caspar-about-logo.png", ABOUT_LOGO)
            .texture_options(
                egui::TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear)),
            )
            .fit_to_exact_size(egui::vec2(128.0, 128.0)),
    );
    let lines = info.lines();
    let tops = [19.0, 39.0, 54.0, 69.0, 84.0];
    let text_color = ui.visuals().text_color();
    for (index, (line, top)) in lines.iter().zip(tops).enumerate() {
        // A QLabel centres its line in its 16 px box (AlignVCenter), also
        // the larger version line, which then reaches above it.
        let mut font = egui::TextStyle::Body.resolve(ui.style());
        if index == 0 {
            font.size = style.version_px;
        }
        let galley = ui
            .painter()
            .layout_no_wrap(line.clone(), font, egui::Color32::PLACEHOLDER);
        let rect = at(233.0, top, 261.0, 16.0);
        // Qt: the line's box (ascent + descent, each rounded up) centred
        // with integer arithmetic, the baseline its ascent below its top.
        let qt_height = open_sans_line_height(font_px(index, style, ui));
        let qt_ascent = (font_px(index, style, ui) * 2189.0 / 2048.0).ceil();
        let baseline = rect.top() + ((16.0 - qt_height) / 2.0).trunc() + qt_ascent;
        let egui_baseline = galley
            .rows
            .first()
            .and_then(|r| r.glyphs.first().map(|g| r.pos.y + g.pos.y))
            .unwrap_or(0.0);
        ui.painter().galley(
            egui::pos2(rect.left(), baseline - egui_baseline),
            galley,
            text_color,
        );
    }
    let body = egui::TextStyle::Body.resolve(ui.style()).size;
    licence_label(
        ui,
        at(233.0, 119.0, 251.0, 121.0),
        open_sans_line_height(body),
    );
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
    // "&OK" at (233, 245), 75x22, Qt::NoFocus: a click and Alt+O close the
    // dialog, Esc too (QDialog::reject); Enter does nothing.
    let ok = ui.put(
        at(233.0, 245.0, 75.0, 22.0),
        egui::Button::new("OK").sense(egui::Sense::CLICK),
    );
    let keys = ui.input_mut(|i| {
        i.consume_key(egui::Modifiers::ALT, egui::Key::O)
            || i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)
    });
    ok.clicked() || keys
}

/// The font size of the About box's line `index` (the first is the
/// version line).
fn font_px(index: usize, style: AboutStyle, ui: &Ui) -> f32 {
    if index == 0 {
        style.version_px
    } else {
        egui::TextStyle::Body.resolve(ui.style()).size
    }
}

/// Draws [`licence_job`] in `rect`, the links clickable with a pointing
/// hand as `TextBrowserInteraction` makes them.
fn licence_label(ui: &mut Ui, rect: egui::Rect, line_height: f32) {
    let job = licence_job(ui, rect.width(), line_height);
    let galley = ui.fonts_mut(|f| f.layout_job(job));
    let text_color = ui.visuals().text_color();
    for (run, url) in licence_links() {
        // The run's characters, from where the runs before it end.
        let start: usize = LICENCE_RUNS[..run]
            .iter()
            .map(|(t, _)| t.chars().count())
            .sum();
        let end = start + LICENCE_RUNS[run].0.chars().count();
        let first = galley.pos_from_cursor(egui::text::CCursor::new(start));
        let last = galley.pos_from_cursor(egui::text::CCursor::new(end));
        // A link is short enough to stay on one line here.
        let bounds = egui::Rect::from_min_max(first.min, egui::pos2(last.max.x, first.max.y));
        if !bounds.is_positive() {
            continue;
        }
        let id = ui.scope_id().with(("about-link", run));
        let response = ui
            .interact(
                bounds.translate(rect.min.to_vec2()),
                id,
                egui::Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        response
            .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Link, true, LICENCE_RUNS[run].0));
        if response.clicked() {
            ui.ctx().open_url(egui::OpenUrl::new_tab(url));
        }
    }
    ui.painter_at(rect).galley(rect.min, galley, text_color);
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

/// A run of a block's text: plain, or a link to `href`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    /// The text, whitespace simplified as in the block.
    pub text: String,
    /// Where the run links to: `#id` in the change list or a web address.
    pub href: Option<String>,
}

/// The change list parsed for the What's New window.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChangeList {
    /// The blocks, in order.
    pub blocks: Vec<Block>,
    /// Each block's text in runs, only for blocks that hold a link (empty
    /// for the rest, which are drawn as one label).
    pub spans: Vec<Vec<Span>>,
    /// `id`/`name` attribute -> the block it marks (the next block that
    /// starts at or after the tag carrying it).
    pub anchors: std::collections::HashMap<String, usize>,
}

impl ChangeList {
    /// The block an in-page link such as `#rust-client` goes to.
    pub fn target(&self, href: &str) -> Option<usize> {
        self.anchors.get(href.strip_prefix('#')?).copied()
    }
}

/// The change list (CHANGES.html) in blocks egui can draw: headings,
/// paragraphs and list items, with every other tag dropped and entities
/// decoded. The original shows the HTML in a QTextBrowser.
pub fn html_blocks(html: &str) -> Vec<Block> {
    change_list(html).blocks
}

/// The value of attribute `name` in a tag's inside (`a href="x"`), as
/// written (not lower-cased).
fn attribute(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let mut from = 0;
    while let Some(at) = lower[from..].find(name).map(|i| i + from) {
        from = at + name.len();
        let before_ok = at > 0 && lower.as_bytes()[at - 1].is_ascii_whitespace();
        let rest = lower[from..].trim_start();
        if !before_ok || !rest.starts_with('=') {
            continue;
        }
        let value_at = tag.len() - rest.len() + 1;
        let value = tag[value_at..].trim_start();
        let (quote, body) = match value.chars().next() {
            Some(q @ ('"' | '\'')) => (Some(q), &value[1..]),
            _ => (None, value),
        };
        let end = match quote {
            Some(q) => body.find(q).unwrap_or(body.len()),
            None => body
                .find(|c: char| c.is_ascii_whitespace() || c == '/')
                .unwrap_or(body.len()),
        };
        return Some(decode_entities(&body[..end]));
    }
    None
}

/// Whitespace runs to one space, keeping one at either end if there was
/// one, so runs joined together read as the simplified whole.
fn collapse(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut space = false;
    for c in text.chars() {
        if qtcompat::qchar::is_space(c) {
            space = true;
        } else {
            if space {
                out.push(' ');
                space = false;
            }
            out.push(c);
        }
    }
    if space {
        out.push(' ');
    }
    out
}

/// [`html_blocks`] with the links and anchors kept, for the window.
pub fn change_list(html: &str) -> ChangeList {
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
    let mut list = ChangeList::default();
    let mut pending_ids: Vec<String> = Vec::new();
    let mut current: Option<(u8, String)> = None; // (kind: 0 p, 1-6 h, 9 li)
                                                  // The block's raw text in runs; a run with an href is a link.
    let mut runs: Vec<(String, Option<String>)> = vec![(String::new(), None)];
    let mut rest = body;
    let flush = |list: &mut ChangeList,
                 pending_ids: &mut Vec<String>,
                 kind: Option<u8>,
                 runs: &mut Vec<(String, Option<String>)>| {
        let taken = std::mem::replace(runs, vec![(String::new(), None)]);
        let whole: String = taken.iter().map(|(t, _)| t.as_str()).collect();
        let line = qtcompat::string::simplified(&decode_entities(&whole));
        if line.is_empty() {
            return;
        }
        let mut spans = Vec::new();
        if taken
            .iter()
            .any(|(t, h)| h.is_some() && !t.trim().is_empty())
        {
            for (text, href) in &taken {
                let text = collapse(&decode_entities(text));
                if text.is_empty() {
                    continue;
                }
                match spans.last_mut() {
                    Some(Span {
                        text: last,
                        href: h,
                    }) if *h == *href => last.push_str(&text),
                    _ => spans.push(Span {
                        text,
                        href: href.clone(),
                    }),
                }
            }
            if let Some(first) = spans.first_mut() {
                first.text = first.text.trim_start().to_string();
            }
            if let Some(last) = spans.last_mut() {
                last.text = last.text.trim_end().to_string();
            }
            spans.retain(|s| !s.text.is_empty());
        }
        let index = list.blocks.len();
        for id in pending_ids.drain(..) {
            list.anchors.entry(id).or_insert(index);
        }
        list.blocks.push(match kind {
            Some(h @ 1..=6) => Block::Heading(h, line),
            Some(9) => Block::Item(line),
            _ => Block::Paragraph(line),
        });
        list.spans.push(spans);
    };
    while !rest.is_empty() {
        if let Some(stripped) = rest.strip_prefix('<') {
            let end = stripped.find('>').map(|i| i + 1).unwrap_or(stripped.len());
            let inside = stripped[..end.saturating_sub(1)].trim();
            let tag = inside.to_ascii_lowercase();
            rest = &stripped[end.min(stripped.len())..];
            let name: String = tag
                .trim_start_matches('/')
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric())
                .collect();
            let closing = tag.starts_with('/');
            let kind = match name.as_str() {
                "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                    Some(name[1..].parse::<u8>().unwrap_or(3))
                }
                "li" => Some(9),
                "p" | "div" | "ul" | "ol" | "br" | "tr" | "table" => Some(0),
                _ => None,
            };
            if let Some(kind) = kind {
                flush(
                    &mut list,
                    &mut pending_ids,
                    current.as_ref().map(|c| c.0),
                    &mut runs,
                );
                current = if closing || name == "br" {
                    None
                } else {
                    Some((kind, String::new()))
                };
            }
            if !closing {
                for attr in ["id", "name"] {
                    if let Some(id) = attribute(inside, attr) {
                        pending_ids.push(id);
                    }
                }
            }
            if name == "a" {
                let href = if closing {
                    None
                } else {
                    attribute(inside, "href")
                };
                runs.push((String::new(), href));
            }
            continue;
        }
        let next = rest.find('<').unwrap_or(rest.len());
        if let Some(run) = runs.last_mut() {
            run.0.push_str(&rest[..next]);
        }
        rest = &rest[next..];
    }
    flush(&mut list, &mut pending_ids, current.map(|c| c.0), &mut runs);
    // An id after the last block marks the end.
    let last = list.blocks.len().saturating_sub(1);
    for id in pending_ids {
        list.anchors.entry(id).or_insert(last);
    }
    list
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
    /// The blocks' links and the anchors in-page links go to.
    links: ChangeList,
    /// A block an in-page link was clicked to, scrolled to next frame.
    jump: Option<usize>,
}

impl WhatsNewDialog {
    /// The window title, for the host's window.
    pub const TITLE: &'static str = "What's New";

    /// `html` is CHANGES.html, or `None` when it could not be read.
    pub fn new(backend: &dyn SettingsBackend, html: Option<&str>) -> Self {
        let mut links = match html {
            Some(html) => change_list(html),
            None => ChangeList {
                blocks: vec![Block::Paragraph("Could not load changes.".into())],
                spans: vec![Vec::new()],
                ..ChangeList::default()
            },
        };
        let blocks = std::mem::take(&mut links.blocks);
        WhatsNewDialog {
            hide_on_startup: backend.config("HideWhatsNew") == "true",
            blocks,
            heights: None,
            links,
            jump: None,
        }
    }

    /// Follows a link in the list: an in-page one (`#id`) scrolls to its
    /// block, as the original's QTextBrowser does; a web address opens in the
    /// browser. Returns false for an in-page link with no such anchor.
    pub fn follow(&mut self, ctx: &egui::Context, href: &str) -> bool {
        if href.starts_with('#') {
            match self.links.target(href) {
                Some(index) => {
                    self.jump = Some(index);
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

    /// The block an in-page link goes to (`#rust-client`), if any.
    pub fn anchor(&self, href: &str) -> Option<usize> {
        self.links.target(href)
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
        let spans = &self.links.spans;
        let mut clicked: Option<String> = None;
        let mut scroll = egui::ScrollArea::vertical();
        if let (Some(index), Some((_, measured))) = (self.jump, self.heights.as_ref()) {
            let gap = ui.spacing().item_spacing.y;
            let offset: f32 = measured.iter().take(index).map(|h| h + gap).sum();
            scroll = scroll.vertical_scroll_offset(offset);
            self.jump = None;
        }
        let heights = &mut self.heights;
        scroll.show_viewport(ui, |ui, viewport| {
            let width = ui.available_width();
            let gap = ui.spacing().item_spacing.y;
            let origin = ui.max_rect().min;
            if heights.as_ref().is_none_or(|(at, _)| *at != width) {
                // Each block laid out once, unseen, for its height.
                let measured = blocks
                    .iter()
                    .enumerate()
                    .map(|(i, block)| {
                        let rect =
                            egui::Rect::from_min_size(origin, egui::vec2(width, f32::INFINITY));
                        let mut child =
                            ui.new_child(egui::UiBuilder::new().max_rect(rect).invisible());
                        let runs = spans.get(i).map(Vec::as_slice).unwrap_or(&[]);
                        draw_block(&mut child, block, runs);
                        child.min_rect().height()
                    })
                    .collect();
                *heights = Some((width, measured));
            }
            let Some((_, heights)) = heights.as_ref() else {
                return;
            };
            let mut top = 0.0;
            for (i, (block, height)) in blocks.iter().zip(heights).enumerate() {
                let bottom = top + height;
                if bottom >= viewport.min.y && top <= viewport.max.y {
                    let rect = egui::Rect::from_min_size(
                        origin + egui::vec2(0.0, top),
                        egui::vec2(width, *height),
                    );
                    let runs = spans.get(i).map(Vec::as_slice).unwrap_or(&[]);
                    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                        if let Some(href) = draw_block(ui, block, runs) {
                            clicked = Some(href);
                        }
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
        if let Some(href) = clicked {
            let ctx = ui.ctx().clone();
            self.follow(&ctx, &href);
        }
        ok
    }
}

/// A block's text: one label, or its runs with the links clickable. Gives
/// the href of a link clicked this frame.
fn draw_text(ui: &mut Ui, text: RichText, runs: &[Span]) -> Option<String> {
    if runs.is_empty() {
        ui.label(text);
        return None;
    }
    let mut clicked = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for run in runs {
            match &run.href {
                Some(href) => {
                    let link = ui.link(run.text.as_str());
                    let link = if href.starts_with('#') {
                        link
                    } else {
                        link.on_hover_text(href.as_str())
                    };
                    if link.clicked() {
                        clicked = Some(href.clone());
                    }
                }
                None => {
                    ui.label(run.text.as_str());
                }
            }
        }
    });
    clicked
}

/// One block of the change list; the href of a link clicked in it.
fn draw_block(ui: &mut Ui, block: &Block, runs: &[Span]) -> Option<String> {
    match block {
        Block::Heading(level, text) => {
            let size = match level {
                1 => 22.0,
                2 => 18.0,
                _ => 15.0,
            };
            ui.add_space(6.0);
            ui.label(RichText::new(text).strong().size(size));
            None
        }
        Block::Paragraph(text) => draw_text(ui, RichText::new(text), runs),
        Block::Item(text) => {
            let mut clicked = None;
            ui.horizontal_wrapped(|ui| {
                ui.label("\u{2022}");
                clicked = draw_text(ui, RichText::new(text), runs);
            });
            clicked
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
    fn change_list_keeps_links_and_anchors() {
        let html = "<body><div class=\"toc\"><b>Contents</b>\n<a href=\"#rust-client\">The Rust Client</a><br>\n<a href=\"#later\">Later</a></div>\n<h2 id=\"rust-client\">The Rust Client</h2>\n<p>See <a href=\"https://github.com/CasparCG/client/issues/271\">#271</a> and\n<a href=\"#later\">below</a>.</p><a name=\"later\"></a><h3>Later</h3></body>";
        let list = change_list(html);
        assert_eq!(
            list.blocks,
            vec![
                Block::Paragraph("Contents The Rust Client".into()),
                Block::Paragraph("Later".into()),
                Block::Heading(2, "The Rust Client".into()),
                Block::Paragraph("See #271 and below.".into()),
                Block::Heading(3, "Later".into()),
            ]
        );
        let link = |text: &str, href: &str| Span {
            text: text.into(),
            href: Some(href.into()),
        };
        let plain = |text: &str| Span {
            text: text.into(),
            href: None,
        };
        assert_eq!(
            list.spans[0],
            vec![plain("Contents "), link("The Rust Client", "#rust-client")]
        );
        assert_eq!(list.spans[1], vec![link("Later", "#later")]);
        assert!(list.spans[2].is_empty(), "no link, one label");
        assert_eq!(
            list.spans[3],
            vec![
                plain("See "),
                // Upper case kept: web addresses are case-sensitive.
                link("#271", "https://github.com/CasparCG/client/issues/271"),
                plain(" and "),
                link("below", "#later"),
                plain("."),
            ]
        );
        assert_eq!(list.target("#rust-client"), Some(2));
        assert_eq!(list.target("#later"), Some(4));
        assert_eq!(list.target("#nowhere"), None);
        assert_eq!(list.target("rust-client"), None);
    }

    #[test]
    fn every_in_page_link_of_the_shipped_change_list_lands() {
        let html = include_str!("../../../docs/user/CHANGES.html");
        let dialog = WhatsNewDialog::new(&MemoryBackend::new(), Some(html));
        let mut links = 0;
        for runs in &dialog.links.spans {
            for href in runs.iter().filter_map(|r| r.href.as_deref()) {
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
        assert_eq!(
            dialog.blocks[at],
            Block::Heading(2, "The Rust Client".into())
        );
    }

    // difference: panel-settings/what-s-new-renders-release-notes
    #[test]
    fn following_a_link_scrolls_or_opens() {
        let ctx = egui::Context::default();
        let html = "<body><p><a href=\"#b\">to b</a> <a href=\"https://ndi.video/\">ndi</a></p><h2 id=\"b\">B</h2></body>";
        let mut dialog = WhatsNewDialog::new(&MemoryBackend::new(), Some(html));
        assert!(dialog.follow(&ctx, "#b"));
        assert_eq!(dialog.jump, Some(1));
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

//! About, Help and What's New, plus the Simple Mode icon picker (ported in
//! caspar-ops, re-exported here).
//!
//! Source: src/Widgets/AboutDialog.{cpp,ui}, HelpDialog.{cpp,ui},
//! WhatsNewDialog.cpp.

use caspar_common::qt_chrome::QtScrollArea as _;
use caspar_common::tool_tip::QtToolTip;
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
    let full: String = LICENCE_RUNS.iter().map(|(t, _)| *t).collect();
    let wrapped = ui.fonts_mut(|f| {
        qt_wrap(&full, width, |line| {
            f.layout_no_wrap(line.to_owned(), font.clone(), egui::Color32::WHITE)
                .size()
                .x
        })
    });
    let mut job = egui::text::LayoutJob::default();
    let mut from = 0;
    for (text, link) in LICENCE_RUNS {
        // The run's own text with Qt's line breaks in it (a break replaces
        // a space, so every run keeps its length).
        let to = from + text.len();
        let text = &wrapped[from..to];
        from = to;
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
    // The breaks are Qt's already.
    job.wrap.max_width = f32::INFINITY;
    job
}

/// `text` with the spaces QTextLayout breaks its lines at, in a label
/// `width` wide, made line breaks. A line takes the next word while the
/// line up to that word's end (without the spaces after it, which hang
/// past the edge) fits in `width`; egui's own wrap also counts the space
/// a line breaks at and lets the last word of a paragraph pass the edge
/// by up to a space's width. `measure` gives a line's width.
fn qt_wrap(text: &str, width: f32, mut measure: impl FnMut(&str) -> f32) -> String {
    let mut out = text.as_bytes().to_vec();
    let mut paragraph_start = 0;
    for paragraph in text.split('\n') {
        let mut line_start = paragraph_start;
        let mut at = paragraph_start;
        for word in paragraph.split(' ') {
            let word_start = at;
            let word_end = word_start + word.len();
            at = word_end + 1;
            if word.is_empty() || word_start == line_start {
                continue;
            }
            if measure(text[line_start..word_end].trim_end()) > width {
                out[word_start - 1] = b'\n';
                line_start = word_start;
            }
        }
        paragraph_start += paragraph.len() + 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| text.to_owned())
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
        // A Label, so a screen reader reads the line (QLabel's static
        // text); exactly the galley's size, so it sits where it is put.
        let pos = egui::pos2(rect.left(), baseline - egui_baseline);
        ui.put(
            egui::Rect::from_min_size(pos, galley.size()),
            egui::Label::new(galley),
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

/// Where each of the licence label's links is when the label is laid out
/// in `rect` as `galley`, with its URL.
fn licence_link_rects(
    galley: &egui::Galley,
    rect: egui::Rect,
) -> Vec<(usize, egui::Rect, &'static str)> {
    licence_links()
        .filter_map(|(run, url)| {
            // The run's characters, from where the runs before it end.
            let start: usize = LICENCE_RUNS[..run]
                .iter()
                .map(|(t, _)| t.chars().count())
                .sum();
            let end = start + LICENCE_RUNS[run].0.chars().count();
            // "casparcg.com" starts a line: the cursor where the line breaks
            // stands at the end of the line before unless it prefers the
            // next row, which left the link no area to click.
            let first = galley.pos_from_cursor(egui::text::CCursor {
                index: egui::text::CharIndex(start),
                prefer_next_row: true,
            });
            let last = galley.pos_from_cursor(egui::text::CCursor::new(end));
            // A link is short enough to stay on one line here.
            let bounds = egui::Rect::from_min_max(first.min, egui::pos2(last.max.x, first.max.y));
            bounds
                .is_positive()
                .then(|| (run, bounds.translate(rect.min.to_vec2()), url))
        })
        .collect()
}

/// Draws [`licence_job`] in `rect`, the links clickable with a pointing
/// hand as `TextBrowserInteraction` makes them.
fn licence_label(ui: &mut Ui, rect: egui::Rect, line_height: f32) {
    let job = licence_job(ui, rect.width(), line_height);
    let galley = ui.fonts_mut(|f| f.layout_job(job));
    // The QLabel is 121 px tall and clips what is longer (Settings > Font
    // size 15 and up), text and links, so nothing reaches OK below it.
    let mut label_ui = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    label_ui.set_clip_rect(rect.intersect(ui.clip_rect()));
    let ui = &mut label_ui;
    // Qt::TextBrowserInteraction: the text is read out and can be selected
    // and copied; the links are on top of it.
    ui.put(
        egui::Rect::from_min_size(rect.min, galley.size()),
        egui::Label::new(galley.clone()).selectable(true),
    );
    for (run, bounds, url) in licence_link_rects(&galley, rect) {
        let id = ui.scope_id().with(("about-link", run));
        let response = ui
            .interact(bounds, id, egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        response
            .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Link, true, LICENCE_RUNS[run].0));
        // The link Tab reached shows it, as QLabel marks its focused anchor.
        if response.has_focus() {
            ui.painter().rect_stroke(
                response.rect.expand(1.0),
                0.0,
                egui::Stroke::new(1.0, ABOUT_LINK_COLOR),
                egui::StrokeKind::Inside,
            );
        }
        if response.clicked() {
            ui.ctx().open_url(egui::OpenUrl::new_tab(url));
        }
    }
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
        .show_qt(ui, |ui| {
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
        // WhatsNewDialog: the check box is first in the focus chain, so it
        // has the focus; OK is the default (setDefault), so Enter closes the
        // window (a QCheckBox does not take Enter: taken here first).
        let enter = !ui.ctx().any_popup_open()
            && caspar_common::dialog::window_is_active(ui, egui::Id::unique("What's New"))
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
        ui.horizontal(|ui| {
            caspar_common::os_window::focus_on_open(caspar_widgets::checkbox(
                ui,
                &mut self.hide_on_startup,
                "Don't show on startup",
            ));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("OK").clicked() || enter {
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
                        link.qt_tooltip(href.as_str())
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

    /// Both of the licence label's links take a click and open their page
    /// (`openExternalLinks`), "casparcg.com" at the start of its line too.
    #[test]
    fn the_about_links_open_their_pages() {
        let ctx = egui::Context::default();
        let info = BuildInfo {
            major: 2,
            minor: 3,
            revision: 1,
            build_timestamp: "2026-12-10".into(),
            build_revision: "abc123".into(),
            database_version: "262".into(),
            toolkit: "egui".into(),
            pointer_bits: 64,
        };
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(541.0, 278.0));
        let frame = |events: Vec<egui::Event>| {
            let input = egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            };
            let mut links = Vec::new();
            let mut out = ctx.run_ui(input, |ui| {
                let origin = ui.max_rect().min;
                let rect = egui::Rect::from_min_size(
                    origin + egui::vec2(233.0, 119.0),
                    egui::vec2(251.0, 121.0),
                );
                let job = licence_job(ui, rect.width(), open_sans_line_height(12.0));
                let galley = ui.fonts_mut(|f| f.layout_job(job));
                links = licence_link_rects(&galley, rect);
                about_ui(ui, &info, AboutStyle::default());
            });
            out.textures_delta.clear();
            let opened: Vec<String> = out
                .platform_output
                .commands
                .iter()
                .filter_map(|c| match c {
                    egui::OutputCommand::OpenUrl(u) => Some(u.url.clone()),
                    _ => None,
                })
                .collect();
            (links, opened)
        };
        let (links, _) = frame(Vec::new());
        let urls: Vec<&str> = links.iter().map(|(_, _, url)| *url).collect();
        assert_eq!(urls, [LICENSE_URL, WEBSITE_URL]);
        for (_, rect, url) in links {
            let at = rect.center();
            let button = |pressed| egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            frame(vec![egui::Event::PointerMoved(at)]);
            frame(vec![button(true)]);
            let (_, opened) = frame(vec![button(false)]);
            assert_eq!(opened, [url.to_string()], "{rect:?}");
        }
    }

    /// At a large font the licence runs past its 121 px label: Qt clips
    /// it there, above OK, and a link below the edge takes no click.
    #[test]
    fn a_long_licence_is_clipped_to_its_label() {
        let ctx = egui::Context::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(541.0, 278.0));
        let input = egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        };
        let mut label = egui::Rect::NOTHING;
        let mut out = ctx.run_ui(input, |ui| {
            let origin = ui.max_rect().min;
            label = egui::Rect::from_min_size(
                origin + egui::vec2(233.0, 119.0),
                egui::vec2(251.0, 121.0),
            );
            ui.style_mut()
                .text_styles
                .insert(egui::TextStyle::Body, egui::FontId::proportional(18.0));
            licence_label(ui, label, open_sans_line_height(18.0));
        });
        out.textures_delta.clear();
        let mut clipped = false;
        for shape in &out.shapes {
            if let egui::Shape::Text(text) = &shape.shape {
                if text
                    .galley
                    .text()
                    .starts_with("CasparCG Client is distributed")
                {
                    assert!(text.galley.size().y > 121.0, "long enough to overflow");
                    assert!(
                        label.contains_rect(shape.clip_rect),
                        "{:?}",
                        shape.clip_rect
                    );
                    clipped = true;
                }
            }
        }
        assert!(clipped);
    }

    /// QTextLayout's breaks: only the spaces after a line's last word hang;
    /// a paragraph's last word that does not fit goes to the next line.
    /// Each character 1 px wide here.
    #[test]
    fn the_licence_breaks_where_qt_breaks_it() {
        let measure = |line: &str| line.chars().count() as f32;
        // "available at" is 12 wide: "casparcg.com." (13) does not fit
        // after it in 20, though egui's wrap at width + a space would keep
        // the line's last 1 px over the edge.
        assert_eq!(
            qt_wrap("available at casparcg.com.", 20.0, measure),
            "available at\ncasparcg.com."
        );
        // A line exactly as wide as the label keeps its word.
        assert_eq!(qt_wrap("abc def", 7.0, measure), "abc def");
        assert_eq!(qt_wrap("abc def", 6.0, measure), "abc\ndef");
        // Paragraphs are wrapped on their own; a word wider than the label
        // stays on its own line.
        assert_eq!(
            qt_wrap("ab cd\n\nverylongword x", 5.0, measure),
            "ab cd\n\nverylongword\nx"
        );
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
}

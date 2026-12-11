//! `src/Widgets/StatusBarWidget`: the newest status message on one line, the
//! last ten on demand.

use std::collections::VecDeque;

use egui::Color32;

use crate::style::rgba;
use caspar_core::events::StatusbarEvent as Statusbar;

/// Qt's arrow for a `QToolButton` with an arrow type (Fusion's
/// `PE_IndicatorArrowUp`/`Down`): an open chevron 8 px wide and 4 px high,
/// centred in `rect`.
fn paint_chevron(painter: &egui::Painter, rect: egui::Rect, up: bool, colour: Color32) {
    let c = rect.center();
    let (tip, ends) = if up { (-2.0, 2.0) } else { (2.0, -2.0) };
    painter.line(
        vec![
            egui::pos2(c.x - 3.5, c.y + ends),
            egui::pos2(c.x, c.y + tip),
            egui::pos2(c.x + 3.5, c.y + ends),
        ],
        egui::Stroke::new(1.5, colour),
    );
}

/// The status bar keeps this many messages.
pub const MAX_MESSAGES: usize = 10;

#[derive(Debug, Clone, PartialEq, Eq)]
/// One status bar message.
pub struct LogEntry {
    /// "HH:mm:ss".
    pub time: String,
    /// The message.
    pub message: String,
    /// Whether it is an error.
    pub is_error: bool,
}

/// Messages, newest first, and when the line clears.
#[derive(Debug, Clone, Default)]
pub struct StatusBarModel {
    log: VecDeque<LogEntry>,
    /// When the line clears; `None` while the newest message has no timeout.
    clear_at: Option<i64>,
    cleared: bool,
    /// How many messages ever arrived, the ones dropped from the log included.
    received: u64,
    /// Whether the history is shown.
    pub expanded: bool,
}

impl StatusBarModel {
    /// Takes a `StatusbarEvent` that arrived at `now`, stamped `time`.
    pub fn message(&mut self, event: &Statusbar, time: &str, now: i64) {
        self.log.push_front(LogEntry {
            time: time.to_string(),
            message: event.message.clone(),
            is_error: event.is_error,
        });
        self.log.truncate(MAX_MESSAGES);
        self.received += 1;
        self.cleared = false;
        // The newest message decides: its own timeout restarts the clock, and
        // one with no timeout stays until something replaces it.
        self.clear_at = (event.timeout > 0).then(|| now + event.timeout as i64);
    }

    /// The line as shown at `now`: the newest message until its timeout.
    pub fn current(&mut self, now: i64) -> Option<&LogEntry> {
        if self.clear_at.is_some_and(|at| now >= at) {
            self.clear_at = None;
            self.cleared = true;
        }
        if self.cleared {
            None
        } else {
            self.log.front()
        }
    }

    /// Every message kept, newest first.
    pub fn history(&self) -> impl Iterator<Item = &LogEntry> {
        self.log.iter()
    }

    /// How many messages ever arrived (the log keeps the newest only), so
    /// that a caller can tell which of [`history`](Self::history) are new.
    pub fn received(&self) -> u64 {
        self.received
    }

    /// When the line clears, if it will.
    pub fn clear_at(&self) -> Option<i64> {
        self.clear_at
    }
}

const TIME: Color32 = rgba(100, 100, 100, 180);
const ERROR: Color32 = Color32::from_rgb(0xff, 0x44, 0x44);
const LINE: Color32 = rgba(190, 190, 190, 200);
const HISTORY: Color32 = rgba(160, 160, 160, 180);

/// The label's fixed height (`currentLabel->setFixedHeight(20)`).
pub const LINE_HEIGHT: f32 = 20.0;

/// What a line shows of a message: the labels are `Qt::RichText`, so the
/// message is read as HTML, the way [`rich_text_plain`] reads it. Returns the
/// text after the time; it starts with the space the "  " between the two
/// collapses to, unless the message starts a new line.
pub fn shown_message(time: &str, message: &str) -> String {
    let html = format!("<span style='color: rgba(100,100,100,180);'>{time}</span>  {message}");
    let plain = rich_text_plain(&html);
    plain
        .strip_prefix(time)
        .map(str::to_string)
        .unwrap_or(plain)
}

/// The text Qt's rich-text label shows for `html` (`QTextDocument::setHtml`
/// then `toPlainText`), for what a status message can hold: tags are dropped
/// (an unclosed `<` takes the rest of the text with it), `<br>` breaks the
/// line, comments go, entities are decoded with Qt's table, and runs of white
/// space become one space. Block tags (`<p>`, `<div>`, lists, tables, `<pre>`)
/// and `<img>` are not laid out the way Qt does; no message sends them.
/// oracle/status_bar proves it against Qt.
pub fn rich_text_plain(html: &str) -> String {
    let chars: Vec<char> = html.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    let push = |out: &mut String, c: char| {
        // QTextHtmlParser collapses white space, but not a no-break space or a
        // paragraph separator.
        if c == '\u{2029}' {
            out.push('\n');
        } else if c.is_whitespace() && c != '\u{a0}' {
            if !(out.is_empty() || out.ends_with(' ') || out.ends_with('\n')) {
                out.push(' ');
            }
        } else {
            out.push(c);
        }
    };
    while i < chars.len() {
        match chars[i] {
            '<' => {
                if chars[i + 1..].starts_with(&['!', '-', '-']) {
                    let rest: String = chars[i + 4..].iter().collect();
                    i = match rest.find("-->") {
                        Some(end) => i + 4 + rest[..end].chars().count() + 3,
                        None => chars.len(),
                    };
                    continue;
                }
                let mut j = i + 1;
                let closing = chars.get(j) == Some(&'/');
                if closing {
                    j += 1;
                }
                let name_start = j;
                while j < chars.len() && chars[j].is_ascii_alphanumeric() {
                    j += 1;
                }
                let name: String = chars[name_start..j].iter().collect();
                let mut quote: Option<char> = None;
                while j < chars.len() {
                    let c = chars[j];
                    match quote {
                        Some(q) if c == q => quote = None,
                        Some(_) => {}
                        None if c == '\'' || c == '"' => quote = Some(c),
                        None if c == '>' => break,
                        None => {}
                    }
                    j += 1;
                }
                if !closing && name.eq_ignore_ascii_case("br") {
                    out.push('\n');
                }
                i = j + 1;
            }
            '&' => match entity(&chars[i + 1..]) {
                Some((decoded, used)) => {
                    for c in decoded {
                        push(&mut out, c);
                    }
                    i += 1 + used;
                }
                None => {
                    out.push('&');
                    i += 1;
                }
            },
            c => {
                push(&mut out, c);
                i += 1;
            }
        }
    }
    out
}

/// An entity after its `&`: what it stands for and how many characters it
/// took, `;` included. It must end in `;` or at the end of the text.
fn entity(rest: &[char]) -> Option<(Vec<char>, usize)> {
    let (value, len) = if rest.first() == Some(&'#') {
        let hex = matches!(rest.get(1), Some('x' | 'X'));
        let start = if hex { 2 } else { 1 };
        let digits: String = rest[start.min(rest.len())..]
            .iter()
            .take_while(|c| {
                if hex {
                    c.is_ascii_hexdigit()
                } else {
                    c.is_ascii_digit()
                }
            })
            .collect();
        if digits.is_empty() {
            return None;
        }
        // Qt reads it with toUInt: one that overflows is no entity.
        let value = u32::from_str_radix(&digits, if hex { 16 } else { 10 }).ok()?;
        (value, start + digits.len())
    } else {
        let name: String = rest
            .iter()
            .take_while(|c| c.is_ascii_alphanumeric())
            .collect();
        let found = crate::html_entities::ENTITIES
            .binary_search_by(|(n, _)| (*n).cmp(name.as_str()))
            .ok()?;
        (crate::html_entities::ENTITIES[found].1, name.len())
    };
    let len = match rest.get(len) {
        Some(';') => len + 1,
        None => len,
        Some(_) => return None,
    };
    // QChar's rules for a code point that is not a character.
    let decoded = if value > 0x10FFFF {
        vec!['\u{fffd}', '\u{fffd}']
    } else {
        vec![char::from_u32(value).unwrap_or('\u{fffd}')]
    };
    Some((decoded, len))
}

/// The shell's bold face when it has one (it loads "OpenSans-Bold"), else
/// the plain one.
fn bold_font(ui: &egui::Ui, size: f32) -> egui::FontId {
    let bold = egui::FontFamily::Name("OpenSans-Bold".into());
    if ui.fonts(|f| f.definitions().families.contains_key(&bold)) {
        egui::FontId::new(size, bold)
    } else {
        egui::FontId::proportional(size)
    }
}

/// The status bar.
#[derive(Default)]
pub struct StatusBar {
    /// The messages.
    pub model: StatusBarModel,
    /// How tall the panel's content was when last drawn.
    content_height: f32,
}

impl StatusBar {
    /// The height the panel's content asks for: the line alone, or with the
    /// history under it while expanded (the widget's fixed vertical size
    /// policy; its column gives it room).
    pub fn wanted_height(&self) -> f32 {
        if self.model.expanded {
            self.content_height.max(LINE_HEIGHT)
        } else {
            LINE_HEIGHT
        }
    }

    /// `now` in milliseconds since the epoch.
    pub fn ui(&mut self, ui: &mut egui::Ui, now: i64) {
        let top = ui.cursor().top();
        ui.spacing_mut().item_spacing.y = 0.0;
        let expanded = self.model.expanded;
        // Top row: the newest message, then the expand button.
        ui.horizontal(|ui| {
            ui.set_height(LINE_HEIGHT);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                // An auto-raise QToolButton, but the theme's QToolButton
                // rule gives it a frame anyway: a 20 px square with a 1 px
                // border and Qt's chevron arrow.
                let colors = caspar_common::panel_tabs::colors(ui.ctx());
                let (rect, arrow) =
                    ui.allocate_exact_size(egui::vec2(20.0, 20.0), egui::Sense::click());
                // The arrow is painted, so the button has no text to read out:
                // a button (the QToolButton) named for what it does.
                let name = if expanded { "Collapse" } else { "Expand" };
                arrow.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
                let border = if arrow.hovered() {
                    colors.button_hover_border
                } else {
                    colors.button_border
                };
                let painter = ui.painter();
                painter.rect_filled(rect, 0.0, colors.button_fill);
                painter.rect_stroke(
                    rect,
                    0.0,
                    egui::Stroke::new(1.0, border),
                    egui::StrokeKind::Inside,
                );
                paint_chevron(painter, rect, !expanded, ui.visuals().text_color());
                if arrow.clicked() {
                    self.model.expanded = !expanded;
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    // contentsMargins 4 + the label's padding 4.
                    ui.add_space(8.0);
                    ui.spacing_mut().item_spacing.x = 0.0;
                    if let Some(entry) = self.model.current(now).cloned() {
                        let message = shown_message(&entry.time, &entry.message);
                        // The error style's bold covers the whole label, time too.
                        let font = if entry.is_error {
                            bold_font(ui, 10.0)
                        } else {
                            egui::FontId::proportional(10.0)
                        };
                        let colour = if entry.is_error { ERROR } else { LINE };
                        // QLabel neither wraps nor elides here: the line is
                        // cut at the label's padding, mid-letter.
                        let mut job = egui::text::LayoutJob::default();
                        job.append(
                            &entry.time,
                            0.0,
                            egui::TextFormat::simple(font.clone(), TIME),
                        );
                        job.append(&message, 0.0, egui::TextFormat::simple(font, colour));
                        let galley = ui.fonts_mut(|f| f.layout_job(job));
                        let room = (ui.available_width() - 4.0).max(0.0);
                        let (rect, line) = ui.allocate_exact_size(
                            egui::vec2(room, LINE_HEIGHT),
                            egui::Sense::hover(),
                        );
                        // Painted, so named for screen readers as the QLabel is.
                        let spoken = format!("{}  {}", entry.time, message);
                        line.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::Role::Label, true, &spoken)
                        });
                        let at = egui::pos2(rect.left(), rect.center().y - galley.size().y / 2.0);
                        ui.painter()
                            .with_clip_rect(rect.intersect(ui.clip_rect()))
                            .galley(at, galley, colour);
                    }
                });
            });
        });
        // The history, newest first, under the line.
        if expanded {
            ui.add_space(0.0);
            egui::Frame::new()
                .inner_margin(egui::Margin {
                    left: 8,
                    right: 8,
                    top: 0,
                    bottom: 4,
                })
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    for entry in self.model.history() {
                        let message = shown_message(&entry.time, &entry.message);
                        let colour = if entry.is_error { ERROR } else { HISTORY };
                        let mut job = egui::text::LayoutJob::default();
                        let font = egui::FontId::proportional(10.0);
                        job.append(
                            &entry.time,
                            0.0,
                            egui::TextFormat::simple(font.clone(), TIME),
                        );
                        job.append(&message, 0.0, egui::TextFormat::simple(font, colour));
                        ui.add_space(1.0);
                        ui.add(egui::Label::new(job).wrap());
                        ui.add_space(1.0);
                    }
                });
        }
        self.content_height = ui.min_rect().bottom() - top;
        if let Some(at) = self.model.clear_at() {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis((at - now).max(0) as u64));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn msg(text: &str, timeout: i32, is_error: bool) -> Statusbar {
        Statusbar {
            message: text.into(),
            timeout,
            is_error,
        }
    }

    #[test]
    fn newest_first_ten_kept() {
        let mut m = StatusBarModel::default();
        for i in 0..12 {
            m.message(&msg(&i.to_string(), 0, false), "12:00:00", 0);
        }
        let all: Vec<_> = m.history().map(|e| e.message.clone()).collect();
        assert_eq!(all.len(), 10);
        assert_eq!(all[0], "11");
        assert_eq!(all[9], "2");
    }

    #[test]
    fn the_newest_messages_timeout_decides() {
        let mut m = StatusBarModel::default();
        m.message(&msg("first", 3000, false), "t", 0);
        m.message(&msg("second", 3000, true), "t", 2000);
        assert_eq!(
            m.current(3500).unwrap().message,
            "second",
            "not wiped by the first message's timer"
        );
        assert!(m.current(5000).is_none());
        assert_eq!(m.history().count(), 2, "history keeps it");

        m.message(&msg("sticky", 0, false), "t", 6000);
        assert_eq!(m.current(1_000_000).unwrap().message, "sticky");
    }

    // difference: panel-status/status-bar-messages-read-rich-text
    #[test]
    fn the_line_reads_the_message_as_rich_text() {
        assert_eq!(shown_message("12:00:00", "Saved a&amp;b"), " Saved a&b");
        assert_eq!(shown_message("12:00:00", "  two  spaces "), " two spaces ");
        assert_eq!(
            shown_message("12:00:00", "/tmp/a <c>.html"),
            " /tmp/a .html"
        );
        assert_eq!(shown_message("12:00:00", ""), " ");
    }

    #[test]
    fn the_panel_asks_for_room_only_while_expanded() {
        let bar = StatusBar {
            content_height: 120.0,
            ..StatusBar::default()
        };
        assert_eq!(bar.wanted_height(), LINE_HEIGHT);
        let mut bar = bar;
        bar.model.expanded = true;
        assert_eq!(bar.wanted_height(), 120.0);
    }
}

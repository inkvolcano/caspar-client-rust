//! `src/Widgets/HttpResponsePanelWidget`: the responses of HTTP GET/POST items
//! and, optionally, a line per playout action.

use caspar_common::qt_chrome::QtScrollArea as _;
use std::collections::VecDeque;

use egui::RichText;

use crate::style;

/// The oldest lines drop off the top past this many (`setMaximumBlockCount`).
pub const MAX_BLOCKS: usize = 2000;
/// A response body is shown up to this many UTF-16 units, then "...".
pub const BODY_SHOWN: usize = 500;

/// `onResponse`'s entry.
pub fn response_entry(
    timestamp: &str,
    method: &str,
    url: &str,
    status_code: i32,
    body: &str,
) -> String {
    let mut entry = format!("[{timestamp}] {method} {url} \u{2192} {status_code}");
    if !body.is_empty() {
        entry.push('\n');
        entry.push_str(qtcompat::string::left_utf16(body, BODY_SHOWN));
        if qtcompat::string::len_utf16(body) > BODY_SHOWN {
            entry.push_str("...");
        }
    }
    entry
}

/// `onPlayoutAction`'s entry.
pub fn playout_entry(
    timestamp: &str,
    action: &str,
    label: &str,
    device: &str,
    channel: i32,
    videolayer: i32,
) -> String {
    format!("[{timestamp}] {action}: {label} on {device} CH{channel}-L{videolayer}")
}

/// The log's text in its scroll area, scrolled to the bottom when `follow`:
/// to the end of the text as laid out this frame, so the offset stays in
/// range (an offset past the end makes egui rubber-band back over many
/// frames, showing nothing).
fn text_area(
    ui: &mut egui::Ui,
    text: &str,
    follow: bool,
) -> egui::scroll_area::ScrollAreaOutput<()> {
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show_qt(ui, |ui| {
            ui.add(egui::Label::new(RichText::new(text)).selectable(true));
            if follow {
                // Acted on at the end of this pass, so drawn from the next
                // frame, which is asked for at once.
                ui.scroll_to_cursor_animation(
                    Some(egui::Align::BOTTOM),
                    egui::style::ScrollAnimation::none(),
                );
                ui.ctx().request_repaint();
            }
        })
}

/// The log's text, a block (paragraph) at a time as `QPlainTextEdit` keeps it.
#[derive(Debug, Clone)]
pub struct HttpLog {
    blocks: VecDeque<String>,
    /// `HttpLogLastOnly`: each response replaces what was there.
    pub show_last_only: bool,
    /// `LogPlayoutActions`.
    pub log_playout_actions: bool,
    /// Counts the entries ever appended: each one scrolls the view to the
    /// bottom.
    appended: u64,
}

impl HttpLog {
    /// From the stored `HttpLogLastOnly` and `LogPlayoutActions`; empty is on.
    pub fn from_config(last_only: &str, log_playout_actions: &str) -> Self {
        HttpLog {
            blocks: VecDeque::new(),
            show_last_only: last_only.is_empty() || last_only == "true",
            log_playout_actions: log_playout_actions.is_empty() || log_playout_actions == "true",
            appended: 0,
        }
    }

    fn append(&mut self, entry: &str) {
        self.appended += 1;
        for line in entry.split('\n') {
            self.blocks.push_back(line.to_string());
        }
        while self.blocks.len() > MAX_BLOCKS {
            self.blocks.pop_front();
        }
    }

    /// Logs an HTTP response.
    pub fn response(
        &mut self,
        timestamp: &str,
        method: &str,
        url: &str,
        status_code: i32,
        body: &str,
    ) {
        if self.show_last_only {
            self.blocks.clear();
        }
        self.append(&response_entry(timestamp, method, url, status_code, body));
    }

    /// Logs a playout action (the as-run log), when that is on.
    pub fn playout_action(
        &mut self,
        timestamp: &str,
        action: &str,
        label: &str,
        device: &str,
        channel: i32,
        videolayer: i32,
    ) {
        if !self.log_playout_actions {
            return;
        }
        self.append(&playout_entry(
            timestamp, action, label, device, channel, videolayer,
        ));
    }

    /// Empties the log.
    pub fn clear(&mut self) {
        self.blocks.clear();
    }

    /// The log as one text.
    pub fn text(&self) -> String {
        self.blocks
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// How many entries were ever appended (`appendPlainText` calls).
    pub fn appended(&self) -> u64 {
        self.appended
    }

    /// How many entries the log holds.
    pub fn block_count(&self) -> usize {
        self.blocks.len()
    }
}

/// What the HTTP log panel asks of the rest of the client.
pub trait HttpLogHost {
    /// Saves setting `name` as `value`.
    fn save_setting(&mut self, name: &str, value: &str);
    /// `PanelHelper::setPanelCollapsed("HttpLog", ...)`.
    fn save_collapsed(&mut self, collapsed: bool);
}

/// The HTTP Log panel. Feed it with [`HttpLog::response`] and
/// [`HttpLog::playout_action`] as events arrive.
pub struct HttpLogPanel {
    /// The log.
    pub log: HttpLog,
    /// Whether the panel is collapsed.
    pub collapsed: bool,
    /// [`HttpLog::appended`] when the text was last drawn.
    drawn: u64,
}

impl HttpLogPanel {
    /// A panel over `log`.
    pub fn new(log: HttpLog, collapsed: bool) -> Self {
        HttpLogPanel {
            log,
            collapsed,
            drawn: 0,
        }
    }

    /// Draws the panel for one frame.
    pub fn ui(&mut self, ui: &mut egui::Ui, host: &mut dyn HttpLogHost) {
        style::panel_header(ui, "Http Log", |ui| {
            caspar_common::panel_layout_menu::ui::entries(ui, "HttpLog");
            if caspar_common::menu::entry(ui, "Clear Log").clicked() {
                self.log.clear();
            }
            let mut playout = self.log.log_playout_actions;
            if caspar_common::menu::toggle_entry(ui, &mut playout, "Log Playout Actions") {
                self.log.log_playout_actions = playout;
                host.save_setting("LogPlayoutActions", if playout { "true" } else { "false" });
            }
            caspar_common::menu::separator(ui);
            if caspar_common::menu::entry(ui, if self.collapsed { "Expand" } else { "Collapse" })
                .clicked()
            {
                self.collapsed = !self.collapsed;
                host.save_collapsed(self.collapsed);
            }
        });
        if self.collapsed {
            return;
        }
        // A read-only QPlainTextEdit: the style sheet's text-field background
        // and 1 px border, the body font (not monospace), wrapped lines.
        let visuals = ui.visuals();
        let field = egui::Frame::new()
            .fill(visuals.extreme_bg_color)
            .stroke(egui::Stroke::new(
                1.0,
                visuals.widgets.noninteractive.bg_stroke.color,
            ))
            .inner_margin(egui::Margin::same(4));
        // Every new entry scrolls to the bottom, wherever the operator had
        // scrolled to (`scrollBar->setValue(scrollBar->maximum())` after each
        // `appendPlainText`, item 424). Otherwise it stays where it is.
        let appended = self.log.appended();
        let follow = std::mem::replace(&mut self.drawn, appended) != appended;
        field.show(ui, |ui| text_area(ui, &self.log.text(), follow));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // difference: panel-status/http-log-lines-keep-n-from
    // Qt: HttpResponsePanelWidget appendPlainText + setValue(maximum), item 424
    #[test]
    fn every_new_entry_scrolls_to_the_bottom_even_when_scrolled_up() {
        let mut log = HttpLog::from_config("false", "true");
        for i in 0..60 {
            log.playout_action("12:00:00", "Play", &format!("clip {i}"), "Studio", 1, 10);
        }
        let ctx = egui::Context::default();
        ctx.all_styles_mut(|s| s.scroll_animation = egui::style::ScrollAnimation::none());
        let mut drawn = 0;
        let mut frame = |log: &HttpLog, events: Vec<egui::Event>| {
            let follow = std::mem::replace(&mut drawn, log.appended()) != log.appended();
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(300.0, 200.0),
                )),
                events,
                ..Default::default()
            };
            let mut at = (0.0, 0.0);
            let mut out = ctx.run_ui(input, |ui| {
                let shown = text_area(ui, &log.text(), follow);
                // Unclamped: an offset past the end shows nothing while
                // egui springs it back.
                at = (
                    shown.state.unclamped_offset().y,
                    shown.content_size.y - shown.inner_rect.height(),
                );
            });
            out.textures_delta.clear();
            at
        };
        frame(&log, Vec::new());
        let (offset, max) = frame(&log, Vec::new());
        assert!(max > 100.0 && (offset - max).abs() < 0.5, "{offset} {max}");
        // The operator scrolls up: it stays there while nothing comes in.
        let wheel = |y: f32| {
            vec![
                egui::Event::PointerMoved(egui::pos2(100.0, 100.0)),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, y),
                    phase: egui::TouchPhase::Move,
                    modifiers: egui::Modifiers::NONE,
                    source: egui::MouseWheelSource::Unknown,
                },
            ]
        };
        frame(&log, wheel(400.0));
        // egui spreads a wheel step over a few frames.
        for _ in 0..60 {
            frame(&log, Vec::new());
        }
        let (up, _) = frame(&log, Vec::new());
        assert!(up < offset - 100.0, "{up} {offset}");
        assert_eq!(frame(&log, Vec::new()).0, up);
        // A new entry: back at the bottom from the next frame on (never
        // past it, which egui would show as empty space), and it stays on
        // the last line.
        log.playout_action("12:00:01", "Stop", "clip", "Studio", 1, 10);
        let (offset, max) = frame(&log, Vec::new());
        assert!(offset <= max + 0.5, "{offset} {max}");
        for _ in 0..5 {
            let (again, max) = frame(&log, Vec::new());
            assert!((again - max).abs() < 0.5, "{again} {max}");
        }
    }

    #[test]
    fn entries() {
        assert_eq!(
            response_entry("09:00:01", "GET", "http://x/a%3Ab", 200, ""),
            "[09:00:01] GET http://x/a%3Ab \u{2192} 200"
        );
        let long = "x".repeat(501);
        let entry = response_entry("09:00:01", "POST", "u", 500, &long);
        assert_eq!(
            entry,
            format!("[09:00:01] POST u \u{2192} 500\n{}...", "x".repeat(500))
        );
        assert_eq!(
            response_entry("t", "GET", "u", 1, &"y".repeat(500)),
            format!("[t] GET u \u{2192} 1\n{}", "y".repeat(500))
        );
        assert_eq!(
            playout_entry("10:00:00", "PLAY", "Opener %2", "Main", 1, 20),
            "[10:00:00] PLAY: Opener %2 on Main CH1-L20"
        );
    }

    #[test]
    fn last_only_and_playout_switches() {
        let mut log = HttpLog::from_config("", "");
        assert!(log.show_last_only && log.log_playout_actions);
        log.response("t", "GET", "a", 200, "one\ntwo");
        log.response("t", "GET", "b", 200, "");
        assert_eq!(
            log.text(),
            "[t] GET b \u{2192} 200",
            "each response replaces the last"
        );
        log.playout_action("t", "STOP", "clip", "Main", 1, 10);
        assert_eq!(log.block_count(), 2);

        let mut log = HttpLog::from_config("false", "false");
        log.response("t", "GET", "a", 200, "body");
        log.response("t", "GET", "b", 200, "");
        log.playout_action("t", "STOP", "clip", "Main", 1, 10);
        assert_eq!(log.block_count(), 3);
    }

    #[test]
    fn the_oldest_lines_drop_off() {
        let mut log = HttpLog::from_config("false", "true");
        for i in 0..(MAX_BLOCKS + 5) {
            log.playout_action("t", "PLAY", &i.to_string(), "d", 1, 1);
        }
        assert_eq!(log.block_count(), MAX_BLOCKS);
        assert!(log.text().starts_with("[t] PLAY: 5 on"));
    }
}

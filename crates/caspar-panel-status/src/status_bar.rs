//! `src/Widgets/StatusBarWidget`: the newest status message on one line, the
//! last ten on demand.

use std::collections::VecDeque;

use egui::{Color32, RichText};

use crate::style::rgba;
use caspar_core::events::StatusbarEvent as Statusbar;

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

    /// When the line clears, if it will.
    pub fn clear_at(&self) -> Option<i64> {
        self.clear_at
    }
}

const TIME: Color32 = rgba(100, 100, 100, 180);
const ERROR: Color32 = Color32::from_rgb(0xff, 0x44, 0x44);

/// The status bar.
#[derive(Default)]
pub struct StatusBar {
    /// The messages.
    pub model: StatusBarModel,
}

impl StatusBar {
    /// `now` in milliseconds since the epoch.
    pub fn ui(&mut self, ui: &mut egui::Ui, now: i64) {
        let expanded = self.model.expanded;
        if expanded {
            for entry in self.model.history() {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(&entry.time).size(10.0).color(TIME));
                    let colour = if entry.is_error {
                        ERROR
                    } else {
                        rgba(160, 160, 160, 180)
                    };
                    ui.label(RichText::new(&entry.message).size(10.0).color(colour));
                });
            }
        }
        ui.horizontal(|ui| {
            ui.set_height(20.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let arrow = ui.add(
                    egui::Button::new("")
                        .frame(false)
                        .min_size(egui::vec2(20.0, 20.0)),
                );
                let icon = if expanded {
                    crate::icons::Icon::Down
                } else {
                    crate::icons::Icon::Up
                };
                crate::icons::paint(
                    ui.painter(),
                    arrow.rect.shrink(6.0),
                    icon,
                    ui.visuals().text_color(),
                );
                if arrow.clicked() {
                    self.model.expanded = !expanded;
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    if let Some(entry) = self.model.current(now).cloned() {
                        ui.label(RichText::new(entry.time).size(10.0).color(TIME));
                        let text = RichText::new(entry.message).size(10.0);
                        let text = if entry.is_error {
                            text.color(ERROR).strong()
                        } else {
                            text.color(rgba(190, 190, 190, 200))
                        };
                        ui.add(egui::Label::new(text).truncate());
                    }
                });
            });
        });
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
}

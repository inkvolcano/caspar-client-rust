//! `src/Widgets/ClockWidget`: one or two LCD clocks, each in a time zone of
//! its own.

use chrono::{DateTime, Offset, TimeZone, Timelike, Utc};
use egui::{Color32, RichText};

use crate::lcd;
use crate::style::{self, rgba};

/// A clock's zone, as `ClockTimezone1` / `ClockTimezone2` store it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zone {
    /// The system's zone ("Local").
    Local,
    /// A fixed offset from UTC in seconds ("UTC", "UTC+05:00", "UTC-9:00").
    Fixed(i32),
    /// A named zone ("Europe/Amsterdam").
    Named(chrono_tz::Tz),
}

impl Zone {
    /// Clock 1's zone: empty or "Local" is the system's.
    pub fn clock1(value: &str) -> Zone {
        if value.is_empty() || value == "Local" {
            Zone::Local
        } else {
            Zone::parse(value)
        }
    }

    /// Clock 2's zone: empty or "UTC" is UTC.
    pub fn clock2(value: &str) -> Zone {
        if value.is_empty() || value == "UTC" {
            Zone::Fixed(0)
        } else {
            Zone::parse(value)
        }
    }

    /// A `QTimeZone` id: "Local" as written by the menu, a UTC offset id, or an
    /// IANA name. An id Qt would not know falls back to UTC (Qt's invalid zone
    /// has no defined time; see PORTING.md).
    pub fn parse(value: &str) -> Zone {
        if value == "Local" {
            return Zone::Local;
        }
        if let Some(offset) = parse_utc_offset(value) {
            return Zone::Fixed(offset);
        }
        value
            .parse::<chrono_tz::Tz>()
            .map(Zone::Named)
            .unwrap_or(Zone::Fixed(0))
    }

    /// Seconds east of UTC at `now`.
    pub fn offset_at(&self, now: DateTime<Utc>) -> i32 {
        match self {
            Zone::Local => chrono::Local
                .offset_from_utc_datetime(&now.naive_utc())
                .fix()
                .local_minus_utc(),
            Zone::Fixed(seconds) => *seconds,
            Zone::Named(tz) => tz
                .offset_from_utc_datetime(&now.naive_utc())
                .fix()
                .local_minus_utc(),
        }
    }

    /// The time of day on this clock at `now`: hours, minutes, seconds.
    pub fn time_at(&self, now: DateTime<Utc>) -> (u32, u32, u32) {
        let local = now + chrono::Duration::seconds(self.offset_at(now) as i64);
        (local.hour(), local.minute(), local.second())
    }
}

/// "UTC", "UTC+05:00", "UTC-9:00", "UTC+5".
fn parse_utc_offset(value: &str) -> Option<i32> {
    let rest = value.strip_prefix("UTC")?;
    if rest.is_empty() {
        return Some(0);
    }
    let sign = match rest.chars().next()? {
        '+' => 1,
        '-' => -1,
        _ => return None,
    };
    let rest = &rest[1..];
    let (hours, minutes) = match rest.split_once(':') {
        Some((h, m)) => (h, m),
        None => (rest, "0"),
    };
    if hours.is_empty()
        || hours.len() > 2
        || !hours.chars().all(|c| c.is_ascii_digit())
        || !minutes.chars().all(|c| c.is_ascii_digit())
    {
        return None;
    }
    let hours: i32 = hours.parse().ok()?;
    let minutes: i32 = minutes.parse().ok()?;
    if hours > 14 || minutes > 59 {
        return None;
    }
    Some(sign * (hours * 3600 + minutes * 60))
}

/// `gmtOffsetString`: "UTC", "GMT+1", "GMT+5:30", "GMT-9".
pub fn gmt_offset_string(seconds: i32) -> String {
    if seconds == 0 {
        return "UTC".into();
    }
    let sign = if seconds > 0 { "+" } else { "-" };
    let abs = seconds.abs();
    let h = abs / 3600;
    let m = (abs % 3600) / 60;
    if m > 0 {
        format!("GMT{sign}{h}:{m:02}")
    } else {
        format!("GMT{sign}{h}")
    }
}

/// The time-zone menu after "Local": its label and the value it stores.
pub fn timezone_menu() -> Vec<(String, String)> {
    (-12..=14)
        .map(|offset: i32| {
            let label = if offset == 0 {
                "GMT 0".to_string()
            } else if offset > 0 {
                format!("GMT +{offset}")
            } else {
                format!("GMT {offset}")
            };
            // QString("UTC%1%2:00").arg(sign).arg(offset, 2, 10, '0'): "-9" is
            // already two wide, so negative hours are not padded.
            let id = format!("UTC{}{:02}:00", if offset >= 0 { "+" } else { "" }, offset);
            (label, id)
        })
        .collect()
}

/// The clock panel's settings.
#[derive(Debug, Clone, PartialEq)]
pub struct ClockSettings {
    /// The first clock's time zone.
    pub zone1: Zone,
    /// The second clock's time zone.
    pub zone2: Zone,
    /// Whether two clocks are shown.
    pub dual: bool,
    /// Whether two clocks are stacked rather than side by side.
    pub stacked: bool,
    /// Whether zone labels are shown.
    pub show_labels: bool,
    /// The first clock's colour.
    pub colour1: Color32,
    /// The second clock's colour.
    pub colour2: Color32,
    /// The text shadow's colour.
    pub shadow: Color32,
}

impl ClockSettings {
    /// From the stored ClockTimezone1, ClockTimezone2, ClockDualMode,
    /// ClockShowLabels and ClockStacked, and the colour cache (None for unset).
    pub fn from_config(
        tz1: &str,
        tz2: &str,
        dual: &str,
        show_labels: &str,
        stacked: &str,
        colours: [Option<Color32>; 3],
    ) -> Self {
        ClockSettings {
            zone1: Zone::clock1(tz1),
            zone2: Zone::clock2(tz2),
            dual: dual.is_empty() || dual == "true",
            show_labels: show_labels.is_empty() || show_labels == "true",
            stacked: stacked == "true",
            colour1: colours[0].unwrap_or(rgba(220, 220, 220, 230)),
            colour2: colours[1].unwrap_or(rgba(80, 200, 200, 220)),
            shadow: colours[2].unwrap_or(rgba(55, 55, 55, 255)),
        }
    }

    /// `expandedHeight`.
    pub fn expanded_height(&self) -> i32 {
        let mut h = style::panel::COMPACT_HEIGHT as i32 + 52;
        if self.show_labels {
            h += 14;
        }
        if self.dual && self.stacked {
            h += 52;
            if self.show_labels {
                h += 14;
            }
        }
        h + 2
    }
}

/// What the Clock panel asks of the rest of the client.
pub trait ClockHost {
    /// The time now.
    fn now_utc(&self) -> DateTime<Utc>;
    /// Saves setting `name` as `value`.
    fn save_setting(&mut self, name: &str, value: &str);
    /// Saves whether the panel is collapsed.
    fn save_collapsed(&mut self, collapsed: bool);
}

/// The Clock panel.
pub struct ClockPanel {
    /// The panel's settings.
    pub settings: ClockSettings,
    /// Whether the panel is collapsed.
    pub collapsed: bool,
}

impl ClockPanel {
    /// A panel with `settings`.
    pub fn new(settings: ClockSettings, collapsed: bool) -> Self {
        ClockPanel {
            settings,
            collapsed,
        }
    }

    fn zone_menu(&mut self, ui: &mut egui::Ui, host: &mut dyn ClockHost, index: u8) {
        let key = if index == 1 {
            "ClockTimezone1"
        } else {
            "ClockTimezone2"
        };
        let mut chosen: Option<(Zone, String)> = None;
        if ui.button("Local").clicked() {
            chosen = Some((Zone::Local, "Local".into()));
        }
        ui.separator();
        for (label, id) in timezone_menu() {
            if ui.button(label).clicked() {
                chosen = Some((Zone::parse(&id), id));
            }
        }
        if let Some((zone, value)) = chosen {
            if index == 1 {
                self.settings.zone1 = zone;
            } else {
                self.settings.zone2 = zone;
            }
            host.save_setting(key, &value);
        }
    }

    /// Draws the panel for one frame.
    pub fn ui(&mut self, ui: &mut egui::Ui, host: &mut dyn ClockHost) {
        ui.horizontal(|ui| {
            ui.strong("Clock");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                style::menu_button(ui, |ui| {
                    ui.menu_button("Clock 1 Timezone", |ui| self.zone_menu(ui, host, 1));
                    ui.menu_button("Clock 2 Timezone", |ui| self.zone_menu(ui, host, 2));
                    ui.separator();
                    if ui
                        .button(if self.collapsed { "Expand" } else { "Collapse" })
                        .clicked()
                    {
                        self.collapsed = !self.collapsed;
                        host.save_collapsed(self.collapsed);
                    }
                });
            });
        });
        if self.collapsed {
            return;
        }

        let now = host.now_utc();
        let s = self.settings.clone();
        let card = |ui: &mut egui::Ui, zone: Zone, colour: Color32| {
            ui.vertical_centered(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                if s.show_labels {
                    ui.label(
                        RichText::new(gmt_offset_string(zone.offset_at(now)))
                            .size(12.0)
                            .color(rgba(140, 140, 140, 200)),
                    );
                }
                let (h, m, sec) = zone.time_at(now);
                lcd::readout(
                    ui,
                    egui::vec2(130.0, 52.0),
                    &format!("{h:02}:{m:02}:{sec:02}"),
                    colour,
                    Some(("88:88:88", s.shadow)),
                );
            });
        };

        if s.stacked || !s.dual {
            card(ui, s.zone1, s.colour1);
            if s.dual {
                card(ui, s.zone2, s.colour2);
            }
        } else {
            // card1 | 1 px divider "color: rgba(60, 60, 60, 180)" | card2,
            // the cards sharing the width (stretch 1 each), each frame centred.
            let half = ((ui.available_width() - 1.0) / 2.0).max(130.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                let first = ui
                    .allocate_ui(egui::vec2(half, 0.0), |ui| {
                        ui.set_width(half);
                        card(ui, s.zone1, s.colour1)
                    })
                    .response
                    .rect;
                let (line, _) =
                    ui.allocate_exact_size(egui::vec2(1.0, first.height()), egui::Sense::hover());
                ui.painter().vline(
                    line.center().x,
                    line.y_range(),
                    egui::Stroke::new(1.0, rgba(60, 60, 60, 180)),
                );
                ui.allocate_ui(egui::vec2(half, 0.0), |ui| {
                    ui.set_width(half);
                    card(ui, s.zone2, s.colour2)
                });
            });
        }

        // Next whole second.
        let wait = 1000 - now.timestamp_subsec_millis().min(999) as u64;
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(wait));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offsets_read_as_the_original() {
        assert_eq!(gmt_offset_string(0), "UTC");
        assert_eq!(gmt_offset_string(3600), "GMT+1");
        assert_eq!(gmt_offset_string(19800), "GMT+5:30");
        assert_eq!(gmt_offset_string(-9 * 3600), "GMT-9");
        assert_eq!(gmt_offset_string(-(3 * 3600 + 30 * 60)), "GMT-3:30");
    }

    #[test]
    fn the_menu_stores_what_the_original_stores() {
        let menu = timezone_menu();
        assert_eq!(menu.len(), 27);
        assert_eq!(menu[0], ("GMT -12".to_string(), "UTC-12:00".to_string()));
        assert_eq!(menu[3], ("GMT -9".to_string(), "UTC-9:00".to_string()));
        assert_eq!(menu[12], ("GMT 0".to_string(), "UTC+00:00".to_string()));
        assert_eq!(menu[17], ("GMT +5".to_string(), "UTC+05:00".to_string()));
        assert_eq!(menu[26], ("GMT +14".to_string(), "UTC+14:00".to_string()));
        for (_, id) in &menu {
            assert!(matches!(Zone::parse(id), Zone::Fixed(_)), "{id} reads back");
        }
    }

    #[test]
    fn stored_zones() {
        assert_eq!(Zone::clock1(""), Zone::Local);
        assert_eq!(Zone::clock2(""), Zone::Fixed(0));
        assert_eq!(Zone::clock2("UTC"), Zone::Fixed(0));
        assert_eq!(Zone::parse("UTC-9:00"), Zone::Fixed(-9 * 3600));
        assert_eq!(Zone::parse("UTC+05:30"), Zone::Fixed(5 * 3600 + 1800));

        assert_eq!(
            Zone::parse("Europe/Amsterdam"),
            Zone::Named(chrono_tz::Europe::Amsterdam)
        );
        assert_eq!(Zone::parse("Nowhere/Special"), Zone::Fixed(0));

        let summer = Utc.with_ymd_and_hms(2026, 7, 1, 12, 0, 5).unwrap();
        assert_eq!(Zone::parse("Europe/Amsterdam").offset_at(summer), 7200);
        assert_eq!(Zone::parse("UTC-9:00").time_at(summer), (3, 0, 5));
        assert_eq!(
            Zone::parse("Etc/GMT+5").offset_at(summer),
            -5 * 3600,
            "Etc/GMT+5 is behind UTC"
        );
    }

    #[test]
    fn heights() {
        let mut s = ClockSettings::from_config("", "", "", "", "", [None; 3]);
        assert!(s.dual && s.show_labels && !s.stacked);
        assert_eq!(s.expanded_height(), 25 + 52 + 14 + 2);
        s.stacked = true;
        assert_eq!(s.expanded_height(), 25 + 52 + 14 + 52 + 14 + 2);
        s.show_labels = false;
        s.dual = false;
        assert_eq!(s.expanded_height(), 25 + 52 + 2);
    }
}

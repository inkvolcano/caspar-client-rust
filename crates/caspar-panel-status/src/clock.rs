//! `src/Widgets/ClockWidget`: one or two LCD clocks, each in a time zone of
//! its own.

use chrono::{DateTime, Offset, TimeZone, Timelike, Utc};
use egui::Color32;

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
        if caspar_common::menu::entry(ui, "Local").clicked() {
            chosen = Some((Zone::Local, "Local".into()));
        }
        caspar_common::menu::separator(ui);
        for (label, id) in timezone_menu() {
            if caspar_common::menu::entry(ui, label).clicked() {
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
        style::panel_header(ui, "Clock", |ui| {
            caspar_common::panel_layout_menu::ui::entries(ui, "Clock");
            caspar_common::menu::menu_button(ui, "Clock 1 Timezone", |ui| {
                self.zone_menu(ui, host, 1)
            });
            caspar_common::menu::menu_button(ui, "Clock 2 Timezone", |ui| {
                self.zone_menu(ui, host, 2)
            });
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

        let now = host.now_utc();
        let s = self.settings.clone();
        let avail = ui.available_rect_before_wrap();
        // ClockWidget fixes its height at expandedHeight(): the content gets
        // what the tab bar leaves of it.
        let content_height = (s.expanded_height() as f32 - style::panel::COMPACT_HEIGHT).max(0.0);
        let content =
            egui::Rect::from_min_size(avail.min, egui::vec2(avail.width(), content_height));
        ui.allocate_rect(content, egui::Sense::hover());
        let painter = ui.painter_at(content.expand2(egui::vec2(0.0, 4.0)));
        let layout = card_layout(&s, content.width(), content.height());
        let label_font = egui::FontId::proportional(12.0);
        for (index, (card, (zone, colour))) in layout
            .cards
            .iter()
            .zip([(s.zone1, s.colour1), (s.zone2, s.colour2)])
            .enumerate()
        {
            let at = |r: egui::Rect| r.translate(content.min.to_vec2());
            if let Some(label) = card.label {
                let label = at(label);
                let text = gmt_offset_string(zone.offset_at(now));
                painter
                    .with_clip_rect(label.intersect(painter.clip_rect()))
                    .text(
                        label.center(),
                        egui::Align2::CENTER_CENTER,
                        &text,
                        label_font.clone(),
                        rgba(140, 140, 140, 200),
                    );
                // The C++ zone labels are QLabels, read out by screen
                // readers with their text.
                ui.interact(
                    label,
                    ui.scope_id().with(("clock-zone", index)),
                    egui::Sense::hover(),
                )
                .widget_info(|| {
                    egui::WidgetInfo::labeled(egui::accesskit::Role::Label, true, &text)
                });
            }
            lcd::clock_card(
                &painter.with_clip_rect(at(card.clip).intersect(painter.clip_rect())),
                at(card.frame).min,
                zone.time_at(now),
                colour,
                s.shadow,
            );
        }
        // The divider (`QFrame::VLine`, style sheet "color: rgba(60, 60, 60,
        // 180)") keeps its 1 px but draws nothing: a styled frame with no
        // border rule is not painted (measured in all three themes).

        ui.ctx().request_repaint_after(until_next_second(now));
    }
}

/// How long until the clocks next change: the next whole second of `now`.
/// The digits turn over on the second. (`ClockWidget` ticks every 1000 ms
/// from whenever the panel was made, on a coarse timer, so the C++ clocks
/// turn over anywhere in the second, up to a second late, and now and then
/// skip or repeat a second; see known issue 103.)
pub fn until_next_second(now: DateTime<Utc>) -> std::time::Duration {
    let nanos = now.timestamp_subsec_nanos().min(999_999_999);
    std::time::Duration::from_nanos(u64::from(1_000_000_000 - nanos))
}

/// Where one clock card goes, relative to the panel's content (the top
/// left of the area under the tab bar).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CardRects {
    /// The zone label, when labels are shown: 12 px text centred in it.
    pub label: Option<egui::Rect>,
    /// The 130x52 clock frame's top left and full size.
    pub frame: egui::Rect,
    /// What of the frame shows: a frame wider than its card's cell is cut
    /// to the cell, as `QLayout` gives a fixed-size widget no more than its
    /// cell.
    pub clip: egui::Rect,
}

/// The Clock panel's content: one or two cards and the divider between
/// side-by-side cards.
#[derive(Debug, Clone, PartialEq)]
pub struct ClockLayout {
    /// Clock 1's card, then clock 2's when two are shown.
    pub cards: Vec<CardRects>,
    /// The 1 px divider between side-by-side clocks. It takes its pixel but
    /// is not drawn, as in the C++ client.
    pub divider: Option<egui::Rect>,
}

/// The zone label's height (`font-size: 12px` QLabel's size hint).
const LABEL_HEIGHT: f32 = 17.0;
/// `createClockCard`'s frame.
const FRAME: egui::Vec2 = egui::vec2(130.0, 52.0);

/// `ClockWidget::rebuildLayout` for a content area `width` x `height`: the
/// tab page inside its 1 px pane frame and the 1 px left and right margins
/// of `widgetClockContent`'s layout, which the dock already takes off
/// (`caspar_ui::dock::qt_page("Clock")`), so the cards start 2 px from the
/// panel's sides. Side by side, the two cards share the width
/// (stretch 1 each, the odd pixel to the first) around a 1 px divider, each
/// frame centred in its card under a label as wide as the card. Stacked, each
/// card is centred at its hint (130 px wide) and the two share the height.
/// A card's label takes 17 px, or what its card has over the frame; without
/// labels the frame is centred in its card. Measured against the C++ client
/// at 200, 300 and 520 px (tests/visual/status/fixtures/clock-*.fixture).
pub fn card_layout(settings: &ClockSettings, width: f32, height: f32) -> ClockLayout {
    let inner_left = 0.0;
    let inner_width = width.max(0.0);
    let card = |cell: egui::Rect| -> CardRects {
        let frame_width = FRAME.x.min(cell.width());
        let frame_left = cell.left() + ((cell.width() - frame_width) / 2.0).floor();
        let (label, frame_top) = if settings.show_labels {
            let label_height = LABEL_HEIGHT.max(cell.height() - FRAME.y);
            (
                Some(egui::Rect::from_min_size(
                    cell.min,
                    egui::vec2(cell.width(), label_height),
                )),
                cell.top() + label_height,
            )
        } else {
            (
                None,
                cell.top() + ((cell.height() - FRAME.y) / 2.0).max(0.0).floor(),
            )
        };
        let frame = egui::Rect::from_min_size(egui::pos2(frame_left, frame_top), FRAME);
        let clip = egui::Rect::from_min_size(frame.min, egui::vec2(frame_width, FRAME.y));
        CardRects { label, frame, clip }
    };
    if settings.stacked {
        let card_height = FRAME.y
            + if settings.show_labels {
                LABEL_HEIGHT
            } else {
                0.0
            };
        let card_width = FRAME.x.min(inner_width);
        let left = inner_left + ((inner_width - card_width) / 2.0).floor();
        let count = if settings.dual { 2.0 } else { 1.0 };
        let share = (height / count).floor();
        let cells = (0..count as usize).map(|i| {
            // Each card is centred in its share; squeezed, it keeps its
            // height and runs into the next one.
            let top = i as f32 * share + ((share - card_height) / 2.0).max(0.0).floor();
            egui::Rect::from_min_size(egui::pos2(left, top), egui::vec2(card_width, card_height))
        });
        return ClockLayout {
            cards: cells.map(card).collect(),
            divider: None,
        };
    }
    if !settings.dual {
        let cell =
            egui::Rect::from_min_size(egui::pos2(inner_left, 0.0), egui::vec2(inner_width, height));
        return ClockLayout {
            cards: vec![card(cell)],
            divider: None,
        };
    }
    let shared = (inner_width - 1.0).max(0.0);
    let first = (shared / 2.0).ceil();
    let second = shared - first;
    let cell1 = egui::Rect::from_min_size(egui::pos2(inner_left, 0.0), egui::vec2(first, height));
    let divider =
        egui::Rect::from_min_size(egui::pos2(inner_left + first, 0.0), egui::vec2(1.0, height));
    let cell2 = egui::Rect::from_min_size(
        egui::pos2(inner_left + first + 1.0, 0.0),
        egui::vec2(second, height),
    );
    ClockLayout {
        cards: vec![card(cell1), card(cell2)],
        divider: Some(divider),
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

    // difference: panel-status/unknown-stored-time-zones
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

    /// The zone labels are painted, but screen readers still find them, as
    /// they find the C++ QLabels.
    #[test]
    fn screen_readers_read_the_zone_labels() {
        struct Host;
        impl ClockHost for Host {
            fn now_utc(&self) -> DateTime<Utc> {
                chrono::TimeZone::with_ymd_and_hms(&Utc, 2026, 1, 15, 12, 0, 0).unwrap()
            }
            fn save_setting(&mut self, _: &str, _: &str) {}
            fn save_collapsed(&mut self, _: bool) {}
        }
        let mut panel = ClockPanel::new(
            ClockSettings::from_config("UTC", "UTC-5", "", "", "", [None; 3]),
            false,
        );
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(300.0, 93.0),
            )),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| panel.ui(ui, &mut Host));
        output.textures_delta.clear();
        let update = output
            .platform_output
            .accesskit_update
            .take()
            .expect("accesskit");
        let labels: Vec<String> = update
            .nodes
            .iter()
            .filter(|(_, node)| node.role() == egui::accesskit::Role::Label)
            .filter_map(|(_, node)| node.value().map(str::to_string))
            .collect();
        for text in [
            gmt_offset_string(panel.settings.zone1.offset_at(Host.now_utc())),
            gmt_offset_string(panel.settings.zone2.offset_at(Host.now_utc())),
        ] {
            assert!(labels.contains(&text), "{text} not in {labels:?}");
        }
    }
}

//! `src/Widgets/ActivityPanelWidget`: what is on each channel and layer right
//! now, with progress.
//!
//! The busiest panel in the client: one playback-progress event arrives per
//! playing layer at the OSC polling rate. [`ActivityModel`] holds the rows and
//! every rule about them, with the clock passed in so it is testable;
//! [`ActivityPanel`] draws it.

use caspar_common::mnemonic;
use std::collections::BTreeMap;

use egui::{Color32, RichText};

use crate::style::{self, rgba};
use caspar_common::channel_badge;
use caspar_common::global::channel_color;
use caspar_core::events::{
    AutoLoopCountdownEvent as AutoLoopCountdown, ChannelActivityEvent as ChannelActivity,
    PlaybackProgressEvent as PlaybackProgress,
};

/// A finished item greys out over 20 s and fades away over the last 5.
pub const FADE_OUT_MS: i64 = 25_000;
/// The fade is stepped five times a second, as the original's `QTimeLine`.
pub const FADE_STEP_MS: i64 = 200;
/// A looping item that starts again comes back to full opacity this fast.
pub const FADE_IN_MS: i64 = 300;
/// A progress row whose player has said nothing for this long is removed.
pub const STALE_MS: i64 = 3_000;
/// How often stale rows are swept.
pub const CLEANUP_INTERVAL_MS: i64 = 500;

/// The menu's minimum height presets.
pub const MIN_HEIGHTS: [i32; 5] = [0, 30, 50, 80, 100];

/// Badge colour per item type.
pub fn type_badge_colour(item_type: &str) -> Color32 {
    match item_type {
        "STILL" => rgba(255, 165, 0, 200),
        "TEMPLATE" => rgba(76, 175, 80, 200),
        "HTML" => rgba(0, 188, 212, 200),
        "IMAGESCROLLER" => rgba(156, 39, 176, 200),
        "AUDIO" => rgba(255, 235, 59, 200),
        "MOVIE" => rgba(33, 150, 243, 200),
        "SOLIDCOLOR" => rgba(121, 85, 72, 200),
        "DECKLINKINPUT" | "NDIINPUT" => rgba(255, 87, 34, 200),
        "ROUTECHANNEL" | "ROUTEVIDEOLAYER" => rgba(96, 125, 139, 200),
        _ => rgba(158, 158, 158, 200),
    }
}

/// Badge text per item type.
pub fn type_badge_label(item_type: &str) -> &str {
    match item_type {
        "STILL" => "IMAGE",
        "MOVIE" => "VIDEO",
        other => other,
    }
}

/// The loop badge's own colour, dark cyan.
pub const LOOP_BADGE: Color32 = Color32::from_rgb(0x00, 0x8b, 0x8b);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
/// What drives an activity row.
pub enum Kind {
    /// Played, with nothing reporting progress (a template, a still).
    Static,
    /// Reporting progress over OSC.
    Progress,
    /// An auto-loop counting down to its next go.
    AutoLoop,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Fade {
    None,
    /// Greying out after the item finished, from `from` opacity.
    Out {
        start: i64,
        from: f32,
    },
    /// Back to full after a loop restart.
    In {
        start: i64,
        from: f32,
    },
}

#[derive(Debug, Clone, PartialEq)]
/// One row of the Activity panel: an item playing on a channel and layer.
pub struct Entry {
    /// What drives it.
    pub kind: Kind,
    /// The channel.
    pub channel: i32,
    /// The video layer.
    pub videolayer: i32,
    /// The item type.
    pub item_type: String,
    /// The item's label.
    pub label: String,
    /// When it last heard anything, in milliseconds.
    pub last_update: i64,
    /// The clip's frame rate.
    pub fps: f64,
    /// Whether the clip loops.
    pub looping: bool,
    /// Whether the item has finished.
    pub done: bool,
    /// Faded away after finishing; absorbs updates until a new clip starts.
    pub suppressed: bool,
    /// Where the progress bar is heading, 0 to 1.
    pub progress: f32,
    /// The countdown shown on a progress row.
    pub time_text: String,
    /// ⟳ and ⏸ as the item loops or is paused.
    pub icons: String,
    /// Once an item has finished and started again, its bar is drawn blue.
    pub restarted: bool,
    /// Auto-loop rows: seconds left, of how many.
    pub remaining: i32,
    /// Auto-loop rows: the loop's length in seconds.
    pub total: i32,
    fade: Fade,
}

impl Entry {
    fn new(
        kind: Kind,
        channel: i32,
        videolayer: i32,
        item_type: String,
        label: String,
        now: i64,
    ) -> Self {
        Entry {
            kind,
            channel,
            videolayer,
            item_type,
            label,
            last_update: now,
            fps: 0.0,
            looping: false,
            done: false,
            suppressed: false,
            progress: 0.0,
            time_text: String::new(),
            icons: String::new(),
            restarted: false,
            remaining: 0,
            total: 1,
            fade: Fade::None,
        }
    }

    /// The row's opacity at `now`.
    pub fn opacity(&self, now: i64) -> f32 {
        match self.fade {
            Fade::None => 1.0,
            Fade::Out { start, from } => {
                let elapsed = (now - start).clamp(0, FADE_OUT_MS);
                let stepped = elapsed - elapsed % FADE_STEP_MS;
                let t = if elapsed >= FADE_OUT_MS {
                    1.0
                } else {
                    stepped as f32 / FADE_OUT_MS as f32
                };
                if t <= 0.8 {
                    from + (0.3 - from) * (t / 0.8)
                } else {
                    0.3 * (1.0 - (t - 0.8) / 0.2)
                }
            }
            Fade::In { start, from } => {
                let t = ((now - start) as f32 / FADE_IN_MS as f32).clamp(0.0, 1.0);
                from + (1.0 - from) * t
            }
        }
    }

    /// Whether a fade is under way, so the view keeps redrawing.
    pub fn fading(&self, now: i64) -> bool {
        match self.fade {
            Fade::None => false,
            Fade::Out { start, .. } => now - start < FADE_OUT_MS,
            Fade::In { start, .. } => now - start < FADE_IN_MS,
        }
    }
}

/// What the panel lists, top to bottom.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Row {
    /// "Channel N"; `bright` when the channel has an item still playing.
    Header {
        /// The channel number.
        channel: i32,
        /// Whether something on it is still playing.
        bright: bool,
    },
    /// The entry with this key.
    Entry(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
/// The Activity panel's settings.
pub struct ActivitySettings {
    /// Whether rows are grouped under channel headers.
    pub show_channel_headers: bool,
    /// Whether "No activity" is shown when there is nothing.
    pub show_no_activity: bool,
    /// Big & Bold mode: larger text and bars.
    pub big_bold: bool,
    /// `MinHeight_Activity`, 0 for none.
    pub min_height: i32,
}

impl Default for ActivitySettings {
    fn default() -> Self {
        ActivitySettings {
            show_channel_headers: true,
            show_no_activity: true,
            big_bold: false,
            min_height: 0,
        }
    }
}

impl ActivitySettings {
    /// From the configuration values as stored: an empty value is the default.
    pub fn from_config(
        show_channel_headers: &str,
        show_no_activity: &str,
        big_bold: &str,
        min_height: &str,
    ) -> Self {
        ActivitySettings {
            show_channel_headers: show_channel_headers.is_empty() || show_channel_headers == "true",
            show_no_activity: show_no_activity.is_empty() || show_no_activity == "true",
            big_bold: big_bold == "true",
            min_height: qtcompat::to_int(min_height).unwrap_or(0),
        }
    }
}

/// The Activity panel's rows and rules.
#[derive(Debug, Clone)]
pub struct ActivityModel {
    /// The panel's settings.
    pub settings: ActivitySettings,
    /// Whether the panel is anywhere in the layout. A panel that is not placed
    /// does no work at all.
    pub placed: bool,
    entries: BTreeMap<String, Entry>,
    last_cleanup: i64,
}

fn key(channel: i32, videolayer: i32) -> String {
    format!("{channel}:{videolayer}")
}

fn loop_key(channel: i32, videolayer: i32) -> String {
    format!("autoloop:{channel}:{videolayer}")
}

impl ActivityModel {
    /// A model with no rows.
    pub fn new(settings: ActivitySettings) -> Self {
        ActivityModel {
            settings,
            placed: true,
            entries: BTreeMap::new(),
            last_cleanup: 0,
        }
    }

    /// The entry with key `key`.
    pub fn entry(&self, key: &str) -> Option<&Entry> {
        self.entries.get(key)
    }

    /// How many entries there are.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether there are no entries.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// "No Activity" is shown when nothing visible is listed and the operator
    /// wants to be told.
    pub fn shows_no_activity(&self) -> bool {
        self.settings.show_no_activity && self.entries.values().all(|e| e.suppressed)
    }

    /// Takes a `ChannelActivityEvent`: adds a row for an item played, or marks it taken off.
    pub fn channel_activity(&mut self, event: &ChannelActivity, now: i64) {
        if !self.placed {
            return;
        }
        let key = key(event.channel, event.videolayer);

        if !event.active {
            self.entries.remove(&key);
            return;
        }

        if let Some(existing) = self.entries.get_mut(&key) {
            if existing.kind != Kind::Static && !existing.suppressed {
                // Already tracked from progress: only a real label replaces it.
                let label = event.label.trim();
                if !label.is_empty() {
                    existing.label = label.to_string();
                }
                return;
            }
            self.entries.remove(&key);
        }

        self.entries.insert(
            key,
            Entry::new(
                Kind::Static,
                event.channel,
                event.videolayer,
                event.item_type.clone(),
                event.label.clone(),
                now,
            ),
        );
    }

    /// Clear CH / Clear VL / Clear Output: every row on the channel, or on the
    /// exact layer when one is given (`videolayer` -1 for all).
    pub fn channel_cleared(&mut self, channel: i32, videolayer: i32) {
        self.entries.retain(|_, e| {
            !(e.channel == channel && (videolayer == -1 || e.videolayer == videolayer))
        });
    }

    /// Takes an `AutoLoopCountdownEvent`.
    pub fn auto_loop_countdown(&mut self, event: &AutoLoopCountdown, now: i64) {
        if !self.placed {
            return;
        }
        let key = loop_key(event.channel, event.videolayer);

        if !event.active {
            self.entries.remove(&key);
            return;
        }

        let total = event.total_seconds.max(1);
        let entry = self.entries.entry(key).or_insert_with(|| {
            Entry::new(
                Kind::AutoLoop,
                event.channel,
                event.videolayer,
                event.item_type.clone(),
                event.label.clone(),
                now,
            )
        });
        entry.last_update = now;
        entry.total = total;
        entry.remaining = event.remaining_seconds;
        entry.label = event.label.clone();
    }

    /// Takes a `PlaybackProgressEvent`.
    pub fn playback_progress(&mut self, event: &PlaybackProgress, now: i64) {
        if !self.placed {
            return;
        }
        let key = key(event.channel, event.videolayer);

        let mut preserved: Option<(String, String)> = None;
        let is_new = match self.entries.get(&key) {
            None => true,
            Some(e) if e.kind == Kind::Static => {
                // A static row becomes a progress row, keeping the label the
                // play gave it, since OSC may carry none.
                preserved = Some((e.label.clone(), e.item_type.clone()));
                self.entries.remove(&key);
                true
            }
            Some(_) => false,
        };

        if is_new {
            let (preserved_label, preserved_type) = preserved.unwrap_or_default();
            let mut item_type = event.item_type.clone();
            if item_type.is_empty() && !preserved_type.is_empty() {
                item_type = preserved_type;
            }
            if item_type.is_empty() {
                item_type = "MOVIE".to_string();
            }
            let osc_label = event.label.trim();
            let label = if !osc_label.is_empty() {
                osc_label.to_string()
            } else if !preserved_label.is_empty() {
                preserved_label
            } else {
                format!(
                    "{} {}-{}",
                    type_badge_label(&item_type),
                    event.channel,
                    event.videolayer
                )
            };
            self.entries.insert(
                key.clone(),
                Entry::new(
                    Kind::Progress,
                    event.channel,
                    event.videolayer,
                    item_type,
                    label,
                    now,
                ),
            );
        }

        let entry = self.entries.get_mut(&key).expect("inserted above");
        entry.last_update = now;

        if entry.suppressed {
            // Faded away: a new clip on this layer brings the row back.
            if event.fps > 0.0 {
                let range_max = (event.total_clip * event.fps) as i32;
                let target = (event.time * event.fps) as i32;
                let is_done = range_max > 0 && target >= range_max - 1;
                if !is_done {
                    self.entries.remove(&key);
                }
            }
            return;
        }

        entry.fps = event.fps;

        if !event.item_type.is_empty() && event.item_type != entry.item_type {
            entry.item_type = event.item_type.clone();
        }

        let label = event.label.trim();
        if !label.is_empty() {
            entry.label = label.to_string();
        }
        entry.looping = event.looping;

        let mut icons = String::new();
        if event.looping {
            icons.push('\u{27F3}');
        }
        if event.paused {
            icons.push_str(" \u{23F8}");
        }
        entry.icons = icons;

        if entry.fps > 0.0 {
            // Time is elapsed and TotalClip the length played, so the bar runs
            // from 0, not from the in point.
            let range_min = 0;
            let range_max = (event.total_clip * entry.fps) as i32;
            let target = (event.time * entry.fps) as i32;
            entry.progress = if range_max > range_min {
                ((target - range_min) as f64 / (range_max - range_min) as f64).clamp(0.0, 1.0)
                    as f32
            } else {
                0.0
            };

            let remaining = (event.total_clip - event.time).max(0.0);
            entry.time_text = caspar_common::timecode::from_seconds(remaining, entry.fps, false);

            let is_done = range_max > range_min && target >= range_max - 1;
            if is_done != entry.done {
                let from = entry.opacity(now);
                entry.done = is_done;
                if is_done {
                    entry.fade = Fade::Out { start: now, from };
                } else {
                    entry.restarted = true;
                    entry.fade = Fade::In { start: now, from };
                }
            }
        }
    }

    /// Finishes fades and sweeps rows whose player went quiet. Call often.
    pub fn tick(&mut self, now: i64) {
        for entry in self.entries.values_mut() {
            match entry.fade {
                Fade::Out { start, .. } if now - start >= FADE_OUT_MS => {
                    entry.fade = Fade::None;
                    if entry.done && !entry.suppressed {
                        entry.suppressed = true;
                    }
                }
                Fade::In { start, .. } if now - start >= FADE_IN_MS => entry.fade = Fade::None,
                _ => {}
            }
        }

        if self.placed && now - self.last_cleanup >= CLEANUP_INTERVAL_MS {
            self.last_cleanup = now;
            self.entries
                .retain(|_, e| e.kind == Kind::Static || now - e.last_update <= STALE_MS);
        }
    }

    /// Big & Bold changed: every row is built again at the new size.
    pub fn set_big_bold(&mut self, big_bold: bool) {
        self.settings.big_bold = big_bold;
        self.entries.clear();
    }

    /// Rows grouped by channel, ascending; within a channel the playing items
    /// first, highest layer on top, then the finished ones the same way.
    pub fn rows(&self) -> Vec<Row> {
        let mut active: Vec<(&String, &Entry)> = Vec::new();
        let mut done: Vec<(&String, &Entry)> = Vec::new();
        for (key, entry) in &self.entries {
            if entry.suppressed {
                continue;
            }
            if entry.done {
                done.push((key, entry));
            } else {
                active.push((key, entry));
            }
        }
        let order = |a: &(&String, &Entry), b: &(&String, &Entry)| {
            a.1.channel
                .cmp(&b.1.channel)
                .then(b.1.videolayer.cmp(&a.1.videolayer))
        };
        active.sort_by(order);
        done.sort_by(order);

        let mut channels: Vec<i32> = active
            .iter()
            .chain(done.iter())
            .map(|(_, e)| e.channel)
            .collect();
        channels.sort_unstable();
        channels.dedup();

        let mut rows = Vec::new();
        for channel in channels {
            let bright = active.iter().any(|(_, e)| e.channel == channel);
            rows.push(Row::Header { channel, bright });
            rows.extend(
                active
                    .iter()
                    .filter(|(_, e)| e.channel == channel)
                    .map(|(k, _)| Row::Entry((*k).clone())),
            );
            rows.extend(
                done.iter()
                    .filter(|(_, e)| e.channel == channel)
                    .map(|(k, _)| Row::Entry((*k).clone())),
            );
        }
        rows
    }

    /// Whether any row is fading at `now`, so the panel must be drawn again.
    pub fn any_fading(&self, now: i64) -> bool {
        self.entries.values().any(|e| e.fading(now))
    }
}

/// What the Activity panel asks of the rest of the client.
pub trait ActivityHost {
    /// Milliseconds since the epoch.
    fn now_ms(&self) -> i64;
    /// Saves a configuration value (`ShowNoActivity`, `BigBoldMode`, `MinHeight_Activity`).
    fn save_setting(&mut self, name: &str, value: &str);
    /// Tells the rest of the client Big & Bold changed (`EventManager::setBigBoldMode`).
    fn set_big_bold_mode(&mut self, active: bool);
}

/// The ≡ menu's "Show No Activity" entry.
const SHOW_NO_ACTIVITY: &str = "Show No Activity";
/// The ≡ menu's Big & Bold entry, as the C++ `addAction` has it.
const BIG_BOLD: &str = "Big & Bold Mode";

/// The Activity panel.
pub struct ActivityPanel {
    /// The rows and rules.
    pub model: ActivityModel,
    /// Whether the panel is collapsed.
    pub collapsed: bool,
}

impl ActivityPanel {
    /// A panel with `settings` and no rows.
    pub fn new(settings: ActivitySettings) -> Self {
        ActivityPanel {
            model: ActivityModel::new(settings),
            collapsed: false,
        }
    }

    /// The ≡ menu.
    pub fn menu(&mut self, ui: &mut egui::Ui, host: &mut dyn ActivityHost) {
        caspar_common::panel_layout_menu::ui::entries(ui, "Activity");
        let mut show = self.model.settings.show_no_activity;
        let show_response = caspar_common::menu::check_entry(ui, true, show, SHOW_NO_ACTIVITY);
        if show_response.clicked() {
            show = !show;
            self.set_show_no_activity(show, host);
        }
        let mut big = self.model.settings.big_bold;
        // Qt reads the "&" as a mnemonic: drawn "Big  Bold Mode" with the
        // second space underlined, and Space in the open menu toggles it
        // (caspar_common::mnemonic; not on macOS).
        let big_response = caspar_common::menu::check_entry(ui, true, big, BIG_BOLD);
        let mut big_changed = big_response.clicked();
        if big_changed {
            big = !big;
        }
        caspar_common::menu::menu_button(ui, "Minimum Height", |ui| {
            for h in MIN_HEIGHTS {
                let label = if h == 0 {
                    "None".to_string()
                } else {
                    format!("{h} px")
                };
                if caspar_common::menu::radio_entry(ui, self.model.settings.min_height == h, label)
                    .clicked()
                {
                    self.model.settings.min_height = h;
                    host.save_setting("MinHeight_Activity", &h.to_string());
                }
            }
        });
        caspar_common::menu::separator(ui);
        let collapse_text = if self.collapsed { "Expand" } else { "Collapse" };
        let collapse = caspar_common::menu::entry(ui, collapse_text);
        let mut collapse_clicked = collapse.clicked();
        let letters = [
            (SHOW_NO_ACTIVITY, &show_response),
            (BIG_BOLD, &big_response),
            (collapse_text, &collapse),
        ];
        match mnemonic::menu_letters(ui, &letters) {
            Some(0) => {
                show = !show;
                self.set_show_no_activity(show, host);
                ui.close();
            }
            Some(1) => {
                big = !big;
                big_changed = true;
                ui.close();
            }
            Some(_) => {
                collapse_clicked = true;
                ui.close();
            }
            None => {}
        }
        if big_changed {
            host.save_setting("BigBoldMode", if big { "true" } else { "false" });
            host.set_big_bold_mode(big);
            self.model.set_big_bold(big);
        }
        if collapse_clicked {
            self.collapsed = !self.collapsed;
        }
    }

    fn set_show_no_activity(&mut self, show: bool, host: &mut dyn ActivityHost) {
        self.model.settings.show_no_activity = show;
        host.save_setting("ShowNoActivity", if show { "true" } else { "false" });
    }

    /// Draws the panel for one frame.
    pub fn ui(&mut self, ui: &mut egui::Ui, host: &mut dyn ActivityHost) {
        let now = host.now_ms();
        self.model.tick(now);

        style::panel_header(ui, "Activity", |ui| self.menu(ui, host));
        if self.collapsed {
            return;
        }

        let min_height = self.model.settings.min_height.max(0) as f32;
        let top = ui.cursor().top();
        let big = self.model.settings.big_bold;
        ui.spacing_mut().item_spacing.y = if big { 5.0 } else { 2.0 };

        if self.model.shows_no_activity() {
            ui.vertical_centered(|ui| {
                ui.add_space(8.0);
                ui.label(RichText::new("No Activity").color(rgba(150, 150, 150, 150)));
                ui.add_space(8.0);
            });
        }

        for row in self.model.rows() {
            match row {
                Row::Header { channel, bright } => {
                    if self.model.settings.show_channel_headers {
                        let colour = if bright {
                            rgba(150, 150, 150, 200)
                        } else {
                            rgba(100, 100, 100, 200)
                        };
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(format!("Channel {channel}"))
                                .size(if big { 13.0 } else { 10.0 })
                                .family(style::bold_family(ui.ctx()))
                                .color(colour),
                        );
                        // `padding: 4px 0 2px 0`.
                        ui.add_space(2.0);
                    }
                }
                Row::Entry(key) => {
                    if let Some(entry) = self.model.entry(&key) {
                        draw_entry(ui, &key, entry, big, now);
                    }
                }
            }
        }

        let used = ui.cursor().top() - top;
        if used < min_height {
            ui.add_space(min_height - used);
        }

        if self.model.any_fading(now) {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(FADE_STEP_MS as u64));
        }
        if !self.model.is_empty() {
            // Stale rows are swept even when no event arrives.
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(
                    CLEANUP_INTERVAL_MS as u64,
                ));
        }
    }
}

/// Where a progress bar `width` pixels wide heads for, as a fraction:
/// `ActivityPanelWidget::updatePlaybackProgress` sets the bar's range to its
/// width and rounds the target to a pixel (`qRound`, halves away from zero),
/// so the fill only moves, and is only drawn again, when it shifts a pixel.
fn pixel_target(progress: f32, width: f32) -> f32 {
    let width = width.max(1.0).floor();
    (progress.clamp(0.0, 1.0) * width).round() / width
}

fn badge(ui: &mut egui::Ui, text: &str, fill: Color32, size: f32, height: f32, radius: u8) {
    egui::Frame::new()
        .fill(fill)
        .corner_radius(radius)
        .inner_margin(egui::Margin::symmetric(4, 1))
        .show(ui, |ui| {
            ui.set_min_height(height - 2.0);
            ui.label(
                RichText::new(text)
                    .size(size)
                    .family(style::bold_family(ui.ctx()))
                    .color(Color32::WHITE),
            );
        });
}

/// `ChannelBadge::style`'s background: `QColor::fromHslF(..).name()` of the
/// channel's hue at the configured saturation and lightness.
pub fn badge_colour(channel: i32) -> Color32 {
    let name = channel_badge::hsl_f_name(
        channel_color::hue(channel) / 360.0,
        channel_color::saturation(),
        channel_color::lightness(),
    );
    let byte =
        |at: usize| u8::from_str_radix(name.get(at..at + 2).unwrap_or("00"), 16).unwrap_or(0);
    Color32::from_rgb(byte(1), byte(3), byte(5))
}

/// The channel-layer badge, coloured as every other channel badge. The text
/// size is `ChannelBadge::style`'s: 14 px with big bold badges, else 10.
pub fn layer_badge(
    ui: &mut egui::Ui,
    channel: i32,
    videolayer: i32,
    size: egui::Vec2,
    big_bold: bool,
) {
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    ui.painter().rect_filled(rect, 3.0, badge_colour(channel));
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        format!("{channel}-{videolayer}"),
        egui::FontId::proportional(if big_bold { 14.0 } else { 10.0 }),
        Color32::WHITE,
    );
}

fn draw_entry(ui: &mut egui::Ui, key: &str, entry: &Entry, big: bool, now: i64) {
    match entry.kind {
        Kind::Static => {
            // The row layout's contents margins: 2 px above and below.
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                badge(
                    ui,
                    type_badge_label(&entry.item_type),
                    type_badge_colour(&entry.item_type),
                    if big { 13.0 } else { 9.0 },
                    if big { 22.0 } else { 16.0 },
                    3,
                );
                let layer = if big {
                    egui::vec2(48.0, 30.0)
                } else {
                    egui::vec2(36.0, 24.0)
                };
                let width = (ui.available_width() - layer.x - 4.0).max(0.0);
                ui.allocate_ui_with_layout(
                    egui::vec2(width, layer.y),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.set_min_width(width);
                        ui.add(
                            egui::Label::new(
                                RichText::new(&entry.label)
                                    .size(if big { 14.0 } else { 11.0 })
                                    .color(Color32::WHITE),
                            )
                            .truncate(),
                        );
                    },
                );
                layer_badge(ui, entry.channel, entry.videolayer, layer, big);
            });
            ui.add_space(2.0);
        }
        Kind::AutoLoop => {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let height = if big { 22.0 } else { 16.0 };
                badge(
                    ui,
                    "LOOP",
                    LOOP_BADGE,
                    if big { 13.0 } else { 9.0 },
                    height,
                    3,
                );
                let layer = if big {
                    egui::vec2(48.0, 30.0)
                } else {
                    egui::vec2(36.0, 24.0)
                };
                let bar_width = if big { 90.0 } else { 70.0 };
                let width = (ui.available_width() - layer.x - bar_width - 8.0).max(0.0);
                ui.allocate_ui_with_layout(
                    egui::vec2(width, layer.y),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.set_min_width(width);
                        ui.add(
                            egui::Label::new(
                                RichText::new(&entry.label)
                                    .size(if big { 14.0 } else { 11.0 })
                                    .color(Color32::WHITE),
                            )
                            .truncate(),
                        );
                    },
                );
                let fraction =
                    (entry.remaining.max(0) as f32 / entry.total.max(1) as f32).clamp(0.0, 1.0);
                ui.add(
                    egui::ProgressBar::new(fraction)
                        .desired_width(bar_width)
                        .desired_height(height)
                        .text(format!("{}s", entry.remaining)),
                );
                layer_badge(ui, entry.channel, entry.videolayer, layer, big);
            });
        }
        Kind::Progress => {
            let opacity = entry.opacity(now);
            let height = if big { 36.0 } else { 26.0 };
            let (rect, _) = ui.allocate_exact_size(
                egui::vec2(ui.available_width(), height),
                egui::Sense::hover(),
            );
            // The bar heads for whole pixels, as ActivityPanelWidget's does
            // (its range is the bar's width): the 200 ms animation runs only
            // when the fill really moves, not on every OSC report. Heading for
            // the exact fraction kept it animating, so the window drew at full
            // rate for as long as anything played.
            let fraction = ui.ctx().animate_value_with_time(
                ui.scope_id().with(("activity-progress", key)),
                pixel_target(entry.progress, rect.width()),
                0.2,
            );
            let mut painter = ui.painter_at(rect);
            painter.multiply_opacity(opacity);
            painter.rect_filled(rect, 4.0, rgba(25, 25, 30, 200));
            let chunk = if entry.restarted {
                rgba(33, 120, 200, 60)
            } else {
                rgba(40, 180, 80, 120)
            };
            let mut fill = rect;
            fill.set_width(rect.width() * fraction);
            painter.rect_filled(fill, 4.0, chunk);

            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(rect.shrink2(egui::vec2(if big { 8.0 } else { 4.0 }, 0.0)))
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
            );
            child.multiply_opacity(opacity);
            child.spacing_mut().item_spacing.x = 4.0;
            child.add_space(2.0);
            badge(
                &mut child,
                type_badge_label(&entry.item_type),
                type_badge_colour(&entry.item_type),
                if big { 12.0 } else { 8.0 },
                if big { 20.0 } else { 14.0 },
                2,
            );
            let layer = if big {
                egui::vec2(42.0, 26.0)
            } else {
                egui::vec2(30.0, 18.0)
            };
            child.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                layer_badge(ui, entry.channel, entry.videolayer, layer, big);
                ui.label(
                    RichText::new(&entry.time_text)
                        .size(if big { 18.0 } else { 13.0 })
                        .family(style::bold_family(ui.ctx()))
                        .color(rgba(255, 255, 255, 230)),
                );
                if !entry.icons.is_empty() {
                    // Right to left: the glyphs are drawn last first.
                    let reversed: String = entry.icons.chars().rev().collect();
                    crate::icons::glyphs(
                        ui,
                        &reversed,
                        if big { 14.0 } else { 10.0 },
                        rgba(200, 200, 200, 180),
                    );
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(&entry.label)
                                .size(if big { 14.0 } else { 10.0 })
                                .color(rgba(200, 200, 200, 170)),
                        )
                        .truncate(),
                    );
                });
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bar_heads_for_whole_pixels() {
        // 250 px: progress that moves less than a pixel keeps the same target,
        // so the bar's animation settles between OSC reports.
        assert_eq!(pixel_target(0.1000, 250.0), pixel_target(0.1015, 250.0));
        assert_eq!(pixel_target(0.1, 250.0), 25.0 / 250.0);
        assert_eq!(pixel_target(0.1021, 250.0), 26.0 / 250.0);
        assert_eq!(pixel_target(1.5, 250.0), 1.0);
        assert_eq!(pixel_target(-0.2, 250.0), 0.0);
        // A bar not laid out yet is one pixel wide, as qMax(1, width).
        assert_eq!(pixel_target(0.4, 0.0), 0.0);
        assert_eq!(pixel_target(0.6, 0.0), 1.0);
    }

    fn progress(channel: i32, layer: i32, time: f64, total: f64) -> PlaybackProgress {
        PlaybackProgress {
            channel,
            videolayer: layer,
            time,
            total_clip: total,
            fps: 25.0,
            ..Default::default()
        }
    }

    fn played(channel: i32, layer: i32, label: &str, item_type: &str) -> ChannelActivity {
        ChannelActivity {
            channel,
            videolayer: layer,
            label: label.into(),
            item_type: item_type.into(),
            active: true,
        }
    }

    #[test]
    fn badges() {
        assert_eq!(type_badge_label("STILL"), "IMAGE");
        assert_eq!(type_badge_label("MOVIE"), "VIDEO");
        assert_eq!(type_badge_label("TEMPLATE"), "TEMPLATE");
        assert_eq!(
            type_badge_colour("NDIINPUT"),
            type_badge_colour("DECKLINKINPUT")
        );
        assert_eq!(type_badge_colour("whatever"), rgba(158, 158, 158, 200));
    }

    #[test]
    fn settings_default_when_unset() {
        let s = ActivitySettings::from_config("", "", "", "");
        assert!(s.show_channel_headers && s.show_no_activity && !s.big_bold && s.min_height == 0);
        let s = ActivitySettings::from_config("false", "false", "true", "50");
        assert!(!s.show_channel_headers && !s.show_no_activity && s.big_bold && s.min_height == 50);
    }

    #[test]
    fn a_static_row_becomes_a_progress_row_and_keeps_its_label() {
        let mut m = ActivityModel::new(ActivitySettings::default());
        m.channel_activity(&played(1, 10, "Opener", "MOVIE"), 0);
        assert_eq!(m.entry("1:10").unwrap().kind, Kind::Static);

        m.playback_progress(&progress(1, 10, 1.0, 10.0), 100);
        let e = m.entry("1:10").unwrap();
        assert_eq!(e.kind, Kind::Progress);
        assert_eq!(
            e.label, "Opener",
            "OSC brought no label, so the play's stays"
        );
        assert_eq!(e.item_type, "MOVIE");
        assert_eq!(
            e.time_text,
            caspar_common::timecode::from_seconds(9.0, 25.0, false)
        );
        assert!((e.progress - 0.1).abs() < 1e-6);
    }

    #[test]
    fn a_progress_row_with_no_label_is_named_by_type_and_layer() {
        let mut m = ActivityModel::new(ActivitySettings::default());
        m.playback_progress(
            &PlaybackProgress {
                label: "  ".into(),
                ..progress(2, 20, 0.0, 5.0)
            },
            0,
        );
        assert_eq!(m.entry("2:20").unwrap().label, "VIDEO 2-20");
    }

    #[test]
    fn a_play_does_not_blank_a_progress_rows_label() {
        let mut m = ActivityModel::new(ActivitySettings::default());
        m.playback_progress(
            &PlaybackProgress {
                label: "clip".into(),
                ..progress(1, 1, 0.0, 5.0)
            },
            0,
        );
        m.channel_activity(&played(1, 1, " ", "MOVIE"), 10);
        assert_eq!(m.entry("1:1").unwrap().label, "clip");
        m.channel_activity(&played(1, 1, " other ", "MOVIE"), 20);
        assert_eq!(m.entry("1:1").unwrap().label, "other");
    }

    #[test]
    fn finished_items_fade_then_hide_until_a_new_clip() {
        let mut m = ActivityModel::new(ActivitySettings::default());
        m.playback_progress(&progress(1, 1, 0.0, 10.0), 0);
        m.playback_progress(&progress(1, 1, 9.96, 10.0), 1000);
        let e = m.entry("1:1").unwrap();
        assert!(e.done, "the last frame counts as done");
        assert_eq!(e.opacity(1000), 1.0);
        assert_eq!(e.opacity(1199), 1.0, "stepped, not smooth");
        assert!((e.opacity(1000 + 10_000) - (1.0 - 0.7 * 0.5)).abs() < 1e-4);
        assert!((e.opacity(1000 + 20_000) - 0.3).abs() < 1e-4);
        assert!(e.opacity(1000 + 25_000).abs() < 1e-4);

        // Kept alive by its player while it fades.
        for t in (1500..26_000).step_by(500) {
            m.playback_progress(&progress(1, 1, 9.96, 10.0), t);
            m.tick(t);
        }
        m.tick(26_000);
        assert!(m.entry("1:1").unwrap().suppressed);
        assert!(m.rows().is_empty() && m.shows_no_activity());

        m.playback_progress(&progress(1, 1, 9.96, 10.0), 26_100);
        assert!(
            m.entry("1:1").is_some(),
            "a finished clip still reporting is absorbed"
        );
        m.playback_progress(&progress(1, 1, 0.5, 10.0), 26_200);
        assert!(
            m.entry("1:1").is_none(),
            "a new clip removes the hidden row"
        );
        m.playback_progress(&progress(1, 1, 0.6, 10.0), 26_300);
        assert!(
            !m.entry("1:1").unwrap().suppressed,
            "and the next update makes a fresh one"
        );
    }

    #[test]
    fn a_loop_restart_fades_back_in_and_turns_blue() {
        let mut m = ActivityModel::new(ActivitySettings::default());
        m.playback_progress(&progress(1, 1, 9.96, 10.0), 0);
        m.playback_progress(&progress(1, 1, 0.0, 10.0), 10_000);
        let e = m.entry("1:1").unwrap();
        assert!(!e.done && e.restarted);
        let start = e.opacity(10_000);
        assert!(start < 1.0);
        assert_eq!(e.opacity(10_300), 1.0);
    }

    #[test]
    fn quiet_progress_rows_are_swept_static_rows_stay() {
        let mut m = ActivityModel::new(ActivitySettings::default());
        m.channel_activity(&played(1, 5, "Lower third", "TEMPLATE"), 0);
        m.playback_progress(&progress(1, 1, 0.0, 10.0), 0);
        m.auto_loop_countdown(
            &AutoLoopCountdown {
                channel: 1,
                videolayer: 2,
                active: true,
                remaining_seconds: 4,
                total_seconds: 10,
                ..Default::default()
            },
            0,
        );
        m.tick(3000);
        assert_eq!(m.len(), 3, "3 s is not yet stale");
        m.tick(3501);
        assert_eq!(m.len(), 1);
        assert!(m.entry("1:5").is_some());
    }

    #[test]
    fn rows_group_by_channel_playing_first_highest_layer_on_top() {
        let mut m = ActivityModel::new(ActivitySettings::default());
        m.channel_activity(&played(2, 1, "a", "STILL"), 0);
        m.channel_activity(&played(1, 10, "b", "STILL"), 0);
        m.channel_activity(&played(1, 20, "c", "STILL"), 0);
        m.playback_progress(&progress(1, 30, 9.99, 10.0), 0);
        m.playback_progress(&progress(3, 1, 9.99, 10.0), 0);
        let rows = m.rows();
        let expected = vec![
            Row::Header {
                channel: 1,
                bright: true,
            },
            Row::Entry("1:20".into()),
            Row::Entry("1:10".into()),
            Row::Entry("1:30".into()),
            Row::Header {
                channel: 2,
                bright: true,
            },
            Row::Entry("2:1".into()),
            Row::Header {
                channel: 3,
                bright: false,
            },
            Row::Entry("3:1".into()),
        ];
        assert_eq!(rows, expected);
    }

    #[test]
    fn clearing_a_channel_or_layer() {
        let mut m = ActivityModel::new(ActivitySettings::default());
        m.channel_activity(&played(1, 10, "a", "STILL"), 0);
        m.channel_activity(&played(1, 20, "b", "STILL"), 0);
        m.channel_activity(&played(2, 10, "c", "STILL"), 0);
        m.auto_loop_countdown(
            &AutoLoopCountdown {
                channel: 1,
                videolayer: 10,
                active: true,
                ..Default::default()
            },
            0,
        );
        m.channel_cleared(1, 10);
        assert_eq!(m.len(), 2, "the layer's play row and its loop row both go");
        m.channel_cleared(1, -1);
        assert_eq!(m.len(), 1);
    }

    #[test]
    fn deactivation_and_placement() {
        let mut m = ActivityModel::new(ActivitySettings::default());
        m.channel_activity(&played(1, 10, "a", "STILL"), 0);
        m.channel_activity(
            &ChannelActivity {
                active: false,
                ..played(1, 10, "", "")
            },
            0,
        );
        assert!(m.is_empty());

        m.placed = false;
        m.channel_activity(&played(1, 10, "a", "STILL"), 0);
        m.playback_progress(&progress(1, 11, 0.0, 1.0), 0);
        assert!(m.is_empty(), "a panel that is not placed does no work");
    }

    #[test]
    fn auto_loop_total_is_at_least_one() {
        let mut m = ActivityModel::new(ActivitySettings::default());
        m.auto_loop_countdown(
            &AutoLoopCountdown {
                channel: 1,
                videolayer: 1,
                active: true,
                remaining_seconds: 0,
                total_seconds: 0,
                label: "x".into(),
                ..Default::default()
            },
            0,
        );
        let e = m.entry("autoloop:1:1").unwrap();
        assert_eq!((e.kind, e.total, e.remaining), (Kind::AutoLoop, 1, 0));
    }

    #[test]
    fn big_bold_rebuilds_every_row() {
        let mut m = ActivityModel::new(ActivitySettings::default());
        m.channel_activity(&played(1, 10, "a", "STILL"), 0);
        m.set_big_bold(true);
        assert!(m.is_empty() && m.settings.big_bold);
    }
}

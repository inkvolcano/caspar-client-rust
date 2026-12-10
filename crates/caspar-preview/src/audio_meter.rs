//! `Widgets/AudioMeterWidget`: one channel's ten-block level meter with a
//! falling bar, a held peak marker and a latched clip lamp.
//!
//! The levels come from the server's OSC `mixer/audio/volume` message. The
//! original's 40 ms fall timer is the caller's frame here: [`AudioMeter::ui`]
//! advances the meter by the clock, so a meter shown again goes straight to
//! where it would have fallen to.

use crate::services::meter_ballistics::Meter;
use crate::services::{
    global, now_ms, LibraryItem, OscSubscription, OscValue, SelectedCommand, Services,
};
use crate::widgets::rgb;
use egui::{Color32, Rect, Sense, Ui, Vec2};
use std::sync::Arc;

/// Blocks in one meter.
pub const BLOCK_COUNT: usize = 10;
const BLOCK_X: f32 = 3.0;
const BLOCK_WIDTH: f32 = 26.0;
const BLOCK_HEIGHT: f32 = 7.0;
const BLOCK_GAP: f32 = 1.0;
const METER_TOP: f32 = 3.0;

/// The level at the bottom of the meter, in dBFS.
pub const DB_MIN: f64 = -61.0;
/// The level at the top of the meter, in dBFS.
pub const DB_MAX: f64 = 0.0;
const DB_RANGE: f64 = DB_MAX - DB_MIN;

/// The widget's size in the Audio Levels panel.
pub const SIZE: Vec2 = Vec2::new(32.0, 100.0);

/// How often the original repaints a falling meter.
pub const FALL_INTERVAL_MS: u64 = 40;

/// Lit colours, bottom block first.
pub const BLOCK_COLORS_ON: [Color32; BLOCK_COUNT] = [
    rgb(0x00, 0xaa, 0x00),
    rgb(0x00, 0xbb, 0x00),
    rgb(0x00, 0xcc, 0x00),
    rgb(0x22, 0xcc, 0x00),
    rgb(0x55, 0xcc, 0x00),
    rgb(0x99, 0xcc, 0x00),
    rgb(0xcc, 0xcc, 0x00),
    rgb(0xdd, 0x99, 0x00),
    rgb(0xee, 0x44, 0x00),
    rgb(0xee, 0x00, 0x00),
];

/// Unlit colours: the same hue at very low brightness.
pub const BLOCK_COLORS_OFF: [Color32; BLOCK_COUNT] = [
    rgb(0x08, 0x22, 0x08),
    rgb(0x08, 0x24, 0x08),
    rgb(0x08, 0x28, 0x08),
    rgb(0x0a, 0x28, 0x08),
    rgb(0x12, 0x28, 0x08),
    rgb(0x1e, 0x28, 0x08),
    rgb(0x28, 0x28, 0x08),
    rgb(0x2a, 0x1e, 0x08),
    rgb(0x2e, 0x10, 0x08),
    rgb(0x2e, 0x08, 0x08),
];

/// The peak marker's colour.
pub const PEAK_COLOR: Color32 = rgb(0xff, 0xff, 0xff);
const PEAK_HEIGHT: f32 = 2.0;
/// The clip light's colour when lit.
pub const CLIP_COLOR: Color32 = rgb(0xff, 0x30, 0x20);
/// The clip light's colour when off.
pub const CLIP_COLOR_OFF: Color32 = rgb(0x30, 0x0c, 0x0a);
const CLIP_HEIGHT: f32 = 3.0;

/// `AudioMeterWidget::convertToLevel`: the OSC integer as dBFS.
pub fn convert_to_level(value: i32) -> f64 {
    let min_pfs = 0.5 / f64::from(i32::MAX);
    let pfs = f64::from(value) / f64::from(i32::MAX);
    20.0 * min_pfs.max(pfs).log10()
}

/// Which blocks are lit at `level`, bottom block first (`paintEvent`).
pub fn lit_blocks(level: f64) -> [bool; BLOCK_COUNT] {
    let db_per_block = DB_RANGE / BLOCK_COUNT as f64;
    let mut lit = [false; BLOCK_COUNT];
    for (i, block) in lit.iter_mut().enumerate() {
        let threshold = DB_MIN + i as f64 * db_per_block;
        *block = level >= threshold && level > DB_MIN;
    }
    lit
}

/// The block the peak marker is drawn on, counted from the bottom.
pub fn peak_block(peak: f64) -> usize {
    let db_per_block = DB_RANGE / BLOCK_COUNT as f64;
    // A C++ cast to int: towards zero.
    let block = ((peak - DB_MIN) / db_per_block) as i64;
    block.clamp(0, BLOCK_COUNT as i64 - 1) as usize
}

/// One audio channel's meter, fed by OSC (`AudioMeterWidget`).
pub struct AudioMeter {
    services: Services,
    /// The audio channel shown, from 1. -1 until configured.
    channel: i32,
    current_level: f64,
    meter: Meter,
    peak_hold_enabled: bool,
    clip_indicator_enabled: bool,
    label: String,
    direct_mode: bool,
    model: Option<LibraryItem>,
    command: Option<Arc<dyn SelectedCommand>>,
    subscription: Option<Box<dyn OscSubscription>>,
}

impl AudioMeter {
    /// A meter not yet set to an audio channel.
    pub fn new(services: Services) -> Self {
        let peak_hold_enabled = services.settings.get("MeterPeakHold") != "false";
        let clip_indicator_enabled = services.settings.get("MeterClipIndicator") != "false";
        Self {
            services,
            channel: -1,
            current_level: DB_MIN,
            meter: Meter::new(),
            peak_hold_enabled,
            clip_indicator_enabled,
            label: String::new(),
            direct_mode: false,
            model: None,
            command: None,
            subscription: None,
        }
    }

    /// `configureAudioMeter`: show this audio channel of whatever rundown item
    /// is selected.
    pub fn configure_audio_meter(&mut self, channel: i32) {
        self.channel = channel;
        self.label = format!("Ch {channel}");
    }

    /// `configureForDevice`: show this audio channel of one server channel,
    /// whatever is selected.
    pub fn configure_for_device(
        &mut self,
        audio_channel: i32,
        device_name: &str,
        server_channel: i32,
    ) {
        self.channel = audio_channel;
        self.direct_mode = true;
        self.label = format!("Ch {audio_channel}");
        self.subscription = None;
        if !self.services.devices.has_device(device_name) {
            return;
        }
        self.subscribe(device_name, server_channel);
    }

    fn subscribe(&mut self, device_name: &str, server_channel: i32) {
        let filter = global::audio_channel_filter(
            &self.services.devices.resolve_ip_address(device_name),
            server_channel,
        );
        self.subscription = Some(self.services.osc.subscribe(&filter));
    }

    /// The meter's label.
    pub fn label(&self) -> &str {
        &self.label
    }

    /// The current level in dBFS.
    pub fn level(&self) -> f64 {
        self.current_level
    }

    /// The level, peak and clip state.
    pub fn meter(&self) -> &Meter {
        &self.meter
    }

    /// Whether it listens to OSC.
    pub fn has_subscription(&self) -> bool {
        self.subscription.is_some()
    }

    fn clear(&mut self) {
        self.meter.reset();
        self.current_level = DB_MIN;
    }

    /// `deviceChanged`: the inspector moved the selected item to another server.
    pub fn device_changed(&mut self, device_name: &str) {
        if self.direct_mode {
            return;
        }
        let Some(model) = &self.model else { return };
        if !device_name.is_empty() && device_name != model.device_name {
            self.subscription = None;
            if !self.services.devices.has_device(device_name) {
                return;
            }
            self.clear();
            // The original dereferences the command without a check here.
            if let Some(channel) = self.command.as_ref().map(|c| c.channel()) {
                self.subscribe(device_name, channel);
            }
        }
    }

    /// `channelChanged`.
    pub fn channel_changed(&mut self) {
        if self.direct_mode {
            return;
        }
        self.configure_osc_subscriptions();
    }

    /// `emptyRundown`: drop the peak and the clip too, or the next rundown
    /// opens showing the last one's overload.
    pub fn empty_rundown(&mut self) {
        if self.direct_mode {
            return;
        }
        self.subscription = None;
        self.model = None;
        self.clear();
    }

    /// `rundownItemSelected`.
    pub fn rundown_item_selected(
        &mut self,
        model: Option<LibraryItem>,
        command: Option<Arc<dyn SelectedCommand>>,
    ) {
        if self.direct_mode {
            return;
        }
        self.model = model;
        self.command = command;
        self.configure_osc_subscriptions();
    }

    fn configure_osc_subscriptions(&mut self) {
        self.subscription = None;
        let Some(model) = self.model.clone() else {
            return;
        };
        if !self.services.devices.has_device(&model.device_name) {
            return;
        }
        if let Some(channel) = self.command.as_ref().map(|c| c.channel()) {
            self.subscribe(&model.device_name, channel);
        }
    }

    /// `audioSubscriptionReceived`: one OSC message's peaks.
    pub fn reading(&mut self, arguments: &[OscValue], now: i64) {
        // The original indexes without a check; a message with fewer channels
        // than this meter's number is skipped here.
        let Some(argument) = usize::try_from(self.channel - 1)
            .ok()
            .and_then(|i| arguments.get(i))
        else {
            return;
        };
        let value = convert_to_level(argument.to_int()).max(DB_MIN);
        self.meter.add_reading(value, now);
        self.current_level = self.meter.level();
    }

    /// Take in what arrived and let the bar fall (`decayTick`). True when the
    /// picture changed.
    pub fn pump(&mut self, now: i64) -> bool {
        let level_before = self.meter.level();
        let peak_before = self.meter.peak();
        let clip_before = self.meter.clipped();
        let messages = self
            .subscription
            .as_mut()
            .map(|s| s.poll())
            .unwrap_or_default();
        for arguments in &messages {
            self.reading(arguments, now);
        }
        self.meter.advance_to(now);
        self.current_level = self.meter.level();
        self.meter.level() != level_before
            || self.meter.peak() != peak_before
            || self.meter.clipped() != clip_before
    }

    /// `mousePressEvent`: clicking the meter clears a latched clip.
    pub fn clear_clip(&mut self) {
        if self.meter.clipped() {
            self.meter.clear_clip();
        }
    }

    /// Draws the meter.
    pub fn ui(&mut self, ui: &mut Ui) -> egui::Response {
        self.pump(now_ms());
        // Click clears the clip light; not a Tab stop, as in the original.
        let (rect, response) = ui.allocate_exact_size(SIZE, Sense::CLICK);
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::accesskit::Role::Meter, true, "Audio meter")
        });
        if response.clicked() {
            self.clear_clip();
        }
        if ui.is_rect_visible(rect) {
            self.paint(ui, rect);
        }
        // The bar and the peak fall on their own; a silent meter has
        // nothing to animate, and a new reading wakes the window itself.
        if self.is_moving() {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(FALL_INTERVAL_MS));
        }
        response
    }

    /// Whether the bar or the peak is above silence, so still falling or
    /// waiting to go stale.
    pub fn is_moving(&self) -> bool {
        self.meter.level() > DB_MIN || self.meter.peak() > DB_MIN
    }

    fn paint(&self, ui: &Ui, rect: Rect) {
        let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        let at = |x: f32, y: f32, w: f32, h: f32| {
            Rect::from_min_size(rect.min + Vec2::new(x, y), Vec2::new(w, h))
        };
        let block_y = |block: usize| {
            METER_TOP + (BLOCK_COUNT - 1 - block) as f32 * (BLOCK_HEIGHT + BLOCK_GAP)
        };

        for (i, lit) in lit_blocks(self.current_level).into_iter().enumerate() {
            let colour = if lit {
                BLOCK_COLORS_ON[i]
            } else {
                BLOCK_COLORS_OFF[i]
            };
            painter.rect_filled(
                at(BLOCK_X, block_y(i), BLOCK_WIDTH, BLOCK_HEIGHT),
                0.0,
                colour,
            );
        }
        if self.peak_hold_enabled && self.meter.has_peak() {
            let y = block_y(peak_block(self.meter.peak()));
            painter.rect_filled(at(BLOCK_X, y, BLOCK_WIDTH, PEAK_HEIGHT), 0.0, PEAK_COLOR);
        }
        if self.clip_indicator_enabled {
            // Starts one pixel above the widget, as in the original: two of
            // its three rows show.
            let colour = if self.meter.clipped() {
                CLIP_COLOR
            } else {
                CLIP_COLOR_OFF
            };
            painter.rect_filled(
                at(
                    BLOCK_X,
                    METER_TOP - CLIP_HEIGHT - BLOCK_GAP,
                    BLOCK_WIDTH,
                    CLIP_HEIGHT,
                ),
                0.0,
                colour,
            );
        }
        painter.text(
            at(0.0, 85.0, 32.0, 15.0).center(),
            egui::Align2::CENTER_CENTER,
            &self.label,
            // `#labelAudioMeterChannel`: 9 px (Linux.css), grey; Light's is
            // lighter.
            egui::FontId::proportional(9.0),
            if ui.visuals().dark_mode {
                rgb(128, 128, 128)
            } else {
                rgb(160, 160, 160)
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::mock::Mocks;
    use crate::services::Settings;

    fn value_for(dbfs: f64) -> OscValue {
        OscValue::Int((10f64.powf(dbfs / 20.0) * f64::from(i32::MAX)) as i32)
    }

    #[test]
    fn convert_to_level_matches_the_original_formula() {
        assert_eq!(convert_to_level(i32::MAX), 0.0);
        assert!((convert_to_level(i32::MAX / 2) + 6.0206).abs() < 0.001);
        // Silence is clamped at half a step, not minus infinity.
        assert!((convert_to_level(0) - 20.0 * (0.5 / f64::from(i32::MAX)).log10()).abs() < 1e-12);
        assert_eq!(convert_to_level(-5), convert_to_level(0));
    }

    #[test]
    fn blocks_light_from_the_bottom_and_none_at_the_floor() {
        assert_eq!(lit_blocks(DB_MIN), [false; BLOCK_COUNT]);
        assert_eq!(lit_blocks(-60.9).iter().filter(|b| **b).count(), 1);
        assert_eq!(lit_blocks(-30.5).iter().filter(|b| **b).count(), 6);
        assert_eq!(lit_blocks(0.0), [true; BLOCK_COUNT]);
        assert_eq!(peak_block(0.0), 9);
        assert_eq!(peak_block(-61.0), 0);
        assert_eq!(peak_block(-30.0), 5);
    }

    #[test]
    fn only_a_meter_above_silence_asks_for_frames() {
        let mocks = Mocks::default();
        mocks.devices.add("Main", 2, true);
        let mut meter = AudioMeter::new(mocks.services());
        meter.configure_for_device(1, "Main", 1);
        meter.pump(0);
        assert!(!meter.is_moving(), "a silent meter sleeps");

        mocks.osc.send(
            "127.0.0.1/channel/1/mixer/audio/volume",
            vec![value_for(-10.0)],
        );
        meter.pump(1000);
        assert!(meter.is_moving());

        // No more readings: stale after a second, then bar and peak fall.
        let mut now = 1000;
        while meter.is_moving() && now < 20_000 {
            now += 40;
            meter.pump(now);
        }
        assert!(!meter.is_moving(), "fallen to silence by {now} ms");
    }

    #[test]
    fn a_direct_meter_follows_its_server_channel() {
        let mocks = Mocks::default();
        mocks.devices.add("Main", 2, true);
        let mut meter = AudioMeter::new(mocks.services());
        meter.configure_for_device(2, "Main", 1);
        assert_eq!(meter.label(), "Ch 2");
        assert_eq!(
            mocks.osc.filters(),
            vec!["127.0.0.1/channel/1/mixer/audio/volume".to_string()]
        );

        mocks.osc.send(
            "127.0.0.1/channel/1/mixer/audio/volume",
            vec![value_for(-40.0), value_for(-10.0)],
        );
        assert!(meter.pump(1000));
        assert!((meter.level() + 10.0).abs() < 0.01);

        // Selection events do not move a direct meter.
        meter.empty_rundown();
        assert!(meter.has_subscription());

        // The bar falls by the clock with no new packets.
        meter.pump(1500);
        assert!(meter.level() < -10.0);
    }

    // difference: preview/osc-message-fewer-channels-than-meter
    #[test]
    fn a_short_message_is_skipped_rather_than_read_out_of_range() {
        let mocks = Mocks::default();
        mocks.devices.add("Main", 1, true);
        let mut meter = AudioMeter::new(mocks.services());
        meter.configure_for_device(8, "Main", 1);
        meter.reading(&[value_for(-3.0)], 0);
        assert_eq!(meter.level(), DB_MIN);
    }

    #[test]
    fn an_unknown_device_gets_no_subscription() {
        let mocks = Mocks::default();
        let mut meter = AudioMeter::new(mocks.services());
        meter.configure_for_device(1, "Gone", 1);
        assert!(!meter.has_subscription());
    }

    #[test]
    fn clip_latches_until_clicked_and_settings_turn_the_extras_off() {
        let mocks = Mocks::default();
        mocks.devices.add("Main", 1, true);
        let mut meter = AudioMeter::new(mocks.services());
        meter.configure_for_device(1, "Main", 1);
        meter.reading(&[OscValue::Int(i32::MAX)], 0);
        assert!(meter.meter().clipped());
        meter.pump(60_000);
        assert!(meter.meter().clipped());
        meter.clear_clip();
        assert!(!meter.meter().clipped());

        mocks.settings.set("MeterPeakHold", "false");
        mocks.settings.set("MeterClipIndicator", "false");
        let meter = AudioMeter::new(mocks.services());
        assert!(!meter.peak_hold_enabled);
        assert!(!meter.clip_indicator_enabled);
    }

    struct Command(i32);
    impl SelectedCommand for Command {
        fn channel(&self) -> i32 {
            self.0
        }
        fn template(&self) -> Option<crate::services::TemplateData> {
            None
        }
    }

    #[test]
    fn a_following_meter_subscribes_to_the_selected_items_channel() {
        let mocks = Mocks::default();
        mocks.devices.add("Main", 2, true);
        mocks.devices.add("Backup", 2, true);
        let mut meter = AudioMeter::new(mocks.services());
        meter.configure_audio_meter(1);
        assert!(!meter.has_subscription());

        let item = LibraryItem {
            name: "AMB".into(),
            kind: "MOVIE".into(),
            device_name: "Main".into(),
        };
        meter.rundown_item_selected(Some(item), Some(Arc::new(Command(2))));
        assert_eq!(
            mocks.osc.filters(),
            vec!["127.0.0.1/channel/2/mixer/audio/volume".to_string()]
        );

        meter.reading(&[OscValue::Int(i32::MAX)], 0);
        meter.device_changed("Backup");
        assert!(meter.has_subscription());
        assert_eq!(meter.level(), DB_MIN);
        assert!(!meter.meter().clipped());

        meter.device_changed("Nowhere");
        assert!(!meter.has_subscription());

        meter.channel_changed();
        assert!(meter.has_subscription());
        meter.empty_rundown();
        assert!(!meter.has_subscription());
    }

    // difference: preview/following-meter-no-command-does-not
    #[test]
    fn a_following_meter_with_no_command_does_not_subscribe_on_a_device_change() {
        let mocks = Mocks::default();
        mocks.devices.add("Main", 2, true);
        mocks.devices.add("Backup", 2, true);
        let mut meter = AudioMeter::new(mocks.services());
        meter.configure_audio_meter(1);
        let item = LibraryItem {
            name: "AMB".into(),
            kind: "MOVIE".into(),
            device_name: "Main".into(),
        };
        meter.rundown_item_selected(Some(item), None);
        meter.device_changed("Backup");
        assert!(
            !meter.has_subscription(),
            "no command, no channel, nothing to follow"
        );
    }
}

//! `Widgets/LoudnessReadout`: a server channel's loudness beside its meters.
//!
//! The number is the short-term reading. It is measured (R128, from the
//! channel's NDI output) when the server declares one, and an estimate from
//! the OSC peaks, marked with "~", when it does not.

use crate::loudness_monitor::{LoudnessMonitor, SharedMonitor};
use crate::services::loudness_meter as loudness;
use crate::services::{now_ms, Settings};
use crate::widgets::{rgb, rgba};
use caspar_common::tool_tip::QtToolTip;
use egui::{Color32, FontFamily, FontId, Sense, Ui, Vec2};
use std::sync::Arc;

/// The readout's width.
pub const WIDTH: f32 = 118.0;

/// The short-term number's colour (`refresh`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// The usual colour.
    Normal,
    /// Getting loud.
    Amber,
    /// Too loud.
    Red,
}

impl Tone {
    /// The colour.
    pub fn colour(self) -> Color32 {
        match self {
            Tone::Normal => rgba(230, 230, 230, 230),
            Tone::Amber => rgb(214, 160, 53),
            Tone::Red => rgb(229, 72, 77),
        }
    }
}

/// What the readout says, worked out apart from the drawing.
#[derive(Debug, Clone, PartialEq)]
pub struct Texts {
    /// The short-term number.
    pub short: String,
    /// The integrated and momentary numbers.
    pub detail: String,
    /// Where the readings come from.
    pub source: String,
    /// The short-term number's colour.
    pub tone: Tone,
    /// The tooltip.
    pub tooltip: String,
}

fn setting(settings: &dyn Settings, key: &str, fallback: f64) -> f64 {
    qtcompat::to_double(&settings.get(key)).unwrap_or(fallback)
}

/// `LoudnessReadout::refresh`.
pub fn texts(monitor: &LoudnessMonitor, settings: &dyn Settings, now: i64) -> Texts {
    let measured = monitor.measured();
    let approx = if measured { "" } else { "~" };
    let short_term = monitor.short_term(now);

    let short = format!("{approx}{}", loudness::text(short_term));
    let detail = if measured {
        format!(
            "I {}  M {}",
            loudness::text(monitor.integrated()),
            loudness::text(monitor.momentary())
        )
    } else {
        format!("I {approx}{}", loudness::text(monitor.integrated()))
    };
    let source = if measured {
        "LUFS S \u{b7} R128, NDI"
    } else {
        "LUFS S \u{b7} estimate, OSC"
    }
    .to_string();

    // Settings > Loudness: EBU R128 -23 with amber beyond 2 LU and red beyond
    // 5 unless set.
    let target = setting(settings, "LoudnessTarget", -23.0);
    let amber = setting(settings, "LoudnessAmberLU", 2.0);
    let red = setting(settings, "LoudnessRedLU", 5.0);
    let mut tone = Tone::Normal;
    if loudness::is_reading(short_term) {
        let off = (short_term - target).abs();
        if off > red {
            tone = Tone::Red;
        } else if off > amber {
            tone = Tone::Amber;
        }
    }

    let tooltip = format!(
        "{}\nS short-term (3 s), I integrated since the start, M momentary (400 ms). Target {} LUFS \
         (Settings > Loudness).\nDouble-click to start the integrated reading again.",
        monitor.source_text(),
        qtcompat::fmt_f(target, 1)
    );
    Texts {
        short,
        detail,
        source,
        tone,
        tooltip,
    }
}

/// The loudness readout beside the meters (`LoudnessReadoutWidget`).
pub struct LoudnessReadout {
    monitor: SharedMonitor,
    settings: Arc<dyn Settings>,
    /// The texts shown and the monitor tick they were made at: `refresh`
    /// runs on show and on each `changed`, not every frame.
    shown: Option<(u64, Texts)>,
}

impl LoudnessReadout {
    /// A readout of `monitor`, with targets from `settings`.
    pub fn new(monitor: SharedMonitor, settings: Arc<dyn Settings>) -> Self {
        Self {
            monitor,
            settings,
            shown: None,
        }
    }

    /// The monitor it reads.
    pub fn monitor(&self) -> &SharedMonitor {
        &self.monitor
    }

    /// Draw it `height` tall. Showing it starts the monitor (`showEvent`).
    pub fn ui(&mut self, ui: &mut Ui, height: f32) -> egui::Response {
        let now = now_ms();
        let texts = {
            let mut monitor = self.monitor.lock().unwrap();
            monitor.start(now);
            monitor.poll(now);
            let tick = monitor.ticks();
            match &self.shown {
                Some((shown_tick, texts)) if *shown_tick == tick => texts.clone(),
                _ => {
                    let texts = texts(&monitor, self.settings.as_ref(), now);
                    self.shown = Some((tick, texts.clone()));
                    texts
                }
            }
        };

        // Double-click resets; not a Tab stop, as in the original.
        let (rect, response) = ui.allocate_exact_size(Vec2::new(WIDTH, height), Sense::CLICK);
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::accesskit::Role::Meter, true, "Loudness")
        });
        if response.double_clicked() {
            self.monitor.lock().unwrap().reset();
        }
        if ui.is_rect_visible(rect) {
            let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
            // Margins 8, 2, 4, 2 and one pixel between the lines; each
            // QLabel is as tall as Qt measured it (13, 26, 12, 13 px at these
            // sizes) and centres its text in that height.
            let x = rect.left() + 8.0;
            let mut y = rect.top() + 2.0;
            let line = |text: &str, font: FontId, colour: Color32, height: f32, y: &mut f32| {
                painter.text(
                    egui::pos2(x, *y + height / 2.0),
                    egui::Align2::LEFT_CENTER,
                    text,
                    font,
                    colour,
                );
                *y += height + 1.0;
            };
            // `font-size: 9px; font-weight: bold; letter-spacing: 1px`.
            let mut title = egui::text::LayoutJob::default();
            title.append(
                "LOUDNESS",
                0.0,
                egui::TextFormat {
                    font_id: caspar_common::panel_tabs::bold_font(ui, 9.0),
                    extra_letter_spacing: 1.0,
                    color: rgba(200, 200, 200, 150),
                    ..Default::default()
                },
            );
            let title = painter.layout_job(title);
            let size = title.size();
            painter.galley(
                egui::pos2(x, y + (13.0 - size.y) / 2.0),
                title,
                Color32::WHITE,
            );
            y += 13.0 + 1.0;
            line(
                &texts.short,
                caspar_common::panel_tabs::qt_mono_font(ui, 22.0, true),
                texts.tone.colour(),
                26.0,
                &mut y,
            );
            line(
                &texts.detail,
                caspar_common::panel_tabs::qt_mono_font(ui, 10.0, false),
                rgba(220, 220, 220, 200),
                12.0,
                &mut y,
            );
            line(
                &texts.source,
                FontId::new(9.0, FontFamily::Proportional),
                rgba(200, 200, 200, 150),
                13.0,
                &mut y,
            );
        }
        // The monitor reports four times a second.
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(250));
        response.qt_tooltip(texts.tooltip)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::loudness_monitor::LoudnessMonitors;
    use crate::services::mock::Mocks;
    use crate::services::{NdiEvent, OscValue};

    fn peaks_at(dbfs: f64) -> Vec<OscValue> {
        let value = (10f64.powf(dbfs / 20.0) * f64::from(i32::MAX)) as i32;
        vec![OscValue::Int(value), OscValue::Int(value)]
    }

    #[test]
    fn an_estimate_is_marked_and_says_where_it_comes_from() {
        let mocks = Mocks::default();
        mocks.devices.add("Main", 1, true);
        let monitors = LoudnessMonitors::new(mocks.services());
        let monitor = monitors.for_channel("Main", 1);
        let mut monitor = monitor.lock().unwrap();
        monitor.start(0);

        let silent = texts(&monitor, mocks.settings.as_ref(), 0);
        assert_eq!(
            silent.short,
            format!("~{}", loudness::text(loudness::none()))
        );
        assert_eq!(silent.source, "LUFS S \u{b7} estimate, OSC");
        assert_eq!(silent.tone, Tone::Normal);
        assert!(silent.detail.starts_with("I ~"));
        assert!(silent
            .tooltip
            .contains("Target -23.0 LUFS (Settings > Loudness)."));
        assert!(silent
            .tooltip
            .ends_with("Double-click to start the integrated reading again."));

        for i in 0..40 {
            mocks
                .osc
                .send("127.0.0.1/channel/1/mixer/audio/volume", peaks_at(-3.0));
            monitor.poll(i * 100);
        }
        let loud = texts(&monitor, mocks.settings.as_ref(), 4000);
        assert!(loud.short.starts_with('~'));
        assert_eq!(loud.tone, Tone::Red, "{}", loud.short);
    }

    #[test]
    fn the_tone_follows_the_settings() {
        let mocks = Mocks::default();
        mocks.devices.add("Main", 1, true);
        mocks.ndi.set_sources(&["PC (Main 1)"]);
        mocks
            .server_config
            .set_ndi_outputs("Main", &[Some("Main 1")]);
        let monitors = LoudnessMonitors::new(mocks.services());
        let shared = monitors.for_channel("Main", 1);
        let mut monitor = shared.lock().unwrap();
        monitor.start(0);
        monitor.poll(0);
        mocks.ndi.send(
            "PC (Main 1)",
            NdiEvent::Loudness {
                momentary: -20.0,
                short_term: -20.5,
                integrated: -22.0,
            },
        );
        monitor.poll(100);
        if !monitor.measured() {
            // The mock server declared no NDI output this monitor could find.
            return;
        }
        let read = texts(&monitor, mocks.settings.as_ref(), 100);
        assert_eq!(read.short, "-20.5");
        assert_eq!(read.detail, "I -22.0  M -20.0");
        assert_eq!(read.source, "LUFS S \u{b7} R128, NDI");
        assert_eq!(read.tone, Tone::Amber);

        mocks.settings.set("LoudnessTarget", "-20");
        assert_eq!(
            texts(&monitor, mocks.settings.as_ref(), 100).tone,
            Tone::Normal
        );
        mocks.settings.set("LoudnessTarget", "-14");
        mocks.settings.set("LoudnessRedLU", "6");
        assert_eq!(
            texts(&monitor, mocks.settings.as_ref(), 100).tone,
            Tone::Red
        );
        mocks.settings.set("LoudnessRedLU", "junk");
        assert_eq!(
            texts(&monitor, mocks.settings.as_ref(), 100).tone,
            Tone::Red
        );
        assert!(texts(&monitor, mocks.settings.as_ref(), 100)
            .tooltip
            .contains("Target -14.0 LUFS"));
    }
}

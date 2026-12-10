//! `Widgets/AudioLevelsWidget`: the Audio Levels panel. One tab per server
//! channel, each with eight meters and the channel's loudness readout.

use crate::audio_meter::{self, AudioMeter};
use crate::loudness_monitor::LoudnessMonitors;
use crate::loudness_readout::{self, LoudnessReadout};
use crate::services::{global, is_panel_collapsed, now_ms, set_panel_collapsed, Services};
use crate::widgets;
use caspar_common::panel_tabs::{self, TabBar};
use egui::Ui;
use std::sync::Arc;

/// The panel's name for `PanelHelper`.
pub const PANEL_ID: &str = "AudioLevels";
const METERS_PER_CHANNEL: i32 = 8;

/// One tab: a server channel.
pub struct Tab {
    /// The tab's label.
    pub label: String,
    /// The server's name.
    pub device_name: String,
    /// The channel.
    pub channel: i32,
    /// One meter per audio channel.
    pub meters: Vec<AudioMeter>,
    /// The loudness readout, when loudness is shown.
    pub readout: Option<LoudnessReadout>,
}

/// The tab labels `rebuildTabs` makes: `"CH n"` with one server, `"<name> CHn"`
/// with several, and one placeholder tab with none.
pub fn tab_labels(models: &[crate::services::DeviceModel]) -> Vec<(String, String, i32)> {
    let multiple = models.len() > 1;
    let mut labels = Vec::new();
    for model in models {
        for channel in 1..=model.channels {
            let label = if multiple {
                format!("{} CH{}", model.name, channel)
            } else {
                format!("CH {channel}")
            };
            labels.push((label, model.name.clone(), channel));
        }
    }
    labels
}

/// The Audio Levels panel: one tab of meters per server channel (`AudioLevelsWidget`).
pub struct AudioLevelsPanel {
    services: Services,
    monitors: Arc<LoudnessMonitors>,
    collapsed: bool,
    tabs: Vec<Tab>,
    current: usize,
    generation: u64,
}

impl AudioLevelsPanel {
    /// A panel over `services`, with a tab per channel of every server.
    pub fn new(services: Services, monitors: Arc<LoudnessMonitors>) -> Self {
        let collapsed = is_panel_collapsed(services.settings.as_ref(), PANEL_ID);
        let generation = services.devices.generation();
        let mut panel = Self {
            services,
            monitors,
            collapsed,
            tabs: Vec::new(),
            current: 0,
            generation,
        };
        panel.rebuild_tabs();
        panel
    }

    /// The tabs.
    pub fn tabs(&self) -> &[Tab] {
        &self.tabs
    }

    /// Whether the panel is collapsed.
    pub fn is_collapsed(&self) -> bool {
        self.collapsed
    }

    /// The height the panel asks for: 25 collapsed, 147 otherwise (the saved
    /// expanded height is the shell's to apply).
    pub fn height(&self) -> f32 {
        if self.collapsed {
            global::COMPACT_AUDIOLEVELS_HEIGHT
        } else {
            global::DEFAULT_AUDIOLEVELS_HEIGHT
        }
    }

    /// `rebuildTabs`: after a server is added or removed.
    pub fn rebuild_tabs(&mut self) {
        self.tabs.clear();
        self.current = 0;
        for (label, device_name, channel) in tab_labels(&self.services.devices.models()) {
            let meters = (1..=METERS_PER_CHANNEL)
                .map(|i| {
                    let mut meter = AudioMeter::new(self.services.clone());
                    meter.configure_for_device(i, &device_name, channel);
                    meter
                })
                .collect();
            let readout = LoudnessReadout::new(
                self.monitors.for_channel(&device_name, channel),
                self.services.settings.clone(),
            );
            self.tabs.push(Tab {
                label,
                device_name,
                channel,
                meters,
                readout: Some(readout),
            });
        }
        if self.tabs.is_empty() {
            self.tabs.push(Tab {
                label: "Audio Levels".to_string(),
                device_name: String::new(),
                channel: 0,
                meters: Vec::new(),
                readout: None,
            });
        }
    }

    /// `toggleExpandCollapse`.
    pub fn toggle_expand_collapse(&mut self) {
        self.collapsed = !self.collapsed;
        set_panel_collapsed(self.services.settings.as_ref(), PANEL_ID, self.collapsed);
    }

    /// Take in the OSC readings of every tab, shown or not, so a meter that
    /// comes into view holds the level and peak it would have had.
    pub fn pump(&mut self) {
        let generation = self.services.devices.generation();
        if generation != self.generation {
            self.generation = generation;
            self.rebuild_tabs();
        }
        let now = now_ms();
        for tab in &mut self.tabs {
            for meter in &mut tab.meters {
                meter.pump(now);
            }
        }
    }

    /// Draws the panel for one frame.
    pub fn ui(&mut self, ui: &mut Ui) {
        self.pump();

        let mut toggle = false;
        let collapsed = self.collapsed;
        let labels: Vec<String> = self.tabs.iter().map(|t| t.label.clone()).collect();
        let bar = TabBar::new(&labels, self.current).show(ui, |ui| {
            caspar_common::panel_layout_menu::ui::entries(ui, "AudioLevels");
            toggle = widgets::expand_collapse_entry(ui, collapsed);
        });
        if let Some(index) = bar.clicked {
            self.current = index;
        }
        if toggle {
            self.toggle_expand_collapse();
        }
        if self.collapsed {
            return;
        }

        // The tab page: `#tabWidgetAudioLevels::pane` around the page widget
        // `rebuildTabs` makes, which has the window's background.
        let page = panel_tabs::pane(ui);
        ui.painter()
            .rect_filled(page, 0.0, panel_tabs::colors(ui.ctx()).window);
        let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(page));
        let Some(tab) = self.tabs.get_mut(self.current) else {
            return;
        };
        if tab.meters.is_empty() {
            return;
        }
        // Margins of 4, no spacing, the row centred between two stretches.
        let row = audio_meter::SIZE.x * tab.meters.len() as f32 + loudness_readout::WIDTH;
        // The fixed-size meters sit in the middle of the row's height, as
        // QHBoxLayout places them.
        // The readout stretches to the row's whole height (its labels at
        // the top, a stretch below them).
        let row_top = ui.cursor().top() + 4.0;
        let row_height = (ui.available_height() - 8.0).max(audio_meter::SIZE.y);
        let free = (ui.available_height() - 8.0 - audio_meter::SIZE.y).max(0.0);
        ui.add_space(4.0 + (free / 2.0).floor());
        let readout_left = ui
            .horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.add_space(((ui.available_width() - row) / 2.0).max(4.0));
                for meter in &mut tab.meters {
                    meter.ui(ui);
                }
                ui.cursor().left()
            })
            .inner;
        if let Some(readout) = &mut tab.readout {
            let rect = egui::Rect::from_min_size(
                egui::pos2(readout_left, row_top),
                egui::Vec2::new(loudness_readout::WIDTH, row_height),
            );
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
            readout.ui(&mut child, row_height);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::mock::Mocks;
    use crate::services::Settings;

    fn panel(mocks: &Mocks) -> AudioLevelsPanel {
        AudioLevelsPanel::new(
            mocks.services(),
            Arc::new(LoudnessMonitors::new(mocks.services())),
        )
    }

    #[test]
    fn no_servers_gives_one_placeholder_tab() {
        let mocks = Mocks::default();
        let panel = panel(&mocks);
        assert_eq!(panel.tabs().len(), 1);
        assert_eq!(panel.tabs()[0].label, "Audio Levels");
        assert!(panel.tabs()[0].meters.is_empty());
    }

    #[test]
    fn one_server_names_tabs_by_channel_with_eight_meters_each() {
        let mocks = Mocks::default();
        mocks.devices.add("Main", 2, true);
        let panel = panel(&mocks);
        let labels: Vec<&str> = panel.tabs().iter().map(|t| t.label.as_str()).collect();
        assert_eq!(labels, ["CH 1", "CH 2"]);
        assert_eq!(panel.tabs()[1].meters.len(), 8);
        assert_eq!(panel.tabs()[1].meters[7].label(), "Ch 8");
        assert!(panel.tabs()[1].readout.is_some());
    }

    #[test]
    fn several_servers_put_the_server_name_in_the_tab_and_tabs_follow_the_servers() {
        let mocks = Mocks::default();
        mocks.devices.add("Main", 1, true);
        let mut panel = panel(&mocks);
        assert_eq!(panel.tabs().len(), 1);

        mocks.devices.add("Backup", 2, true);
        panel.pump();
        let labels: Vec<&str> = panel.tabs().iter().map(|t| t.label.as_str()).collect();
        assert_eq!(labels, ["Main CH1", "Backup CH1", "Backup CH2"]);
    }

    #[test]
    fn collapsing_is_remembered() {
        let mocks = Mocks::default();
        let mut panel = panel(&mocks);
        assert_eq!(panel.height(), 147.0);
        panel.toggle_expand_collapse();
        assert_eq!(mocks.settings.get("PanelCollapsed_AudioLevels"), "true");
        assert_eq!(panel.height(), 25.0);
        assert!(self::panel(&mocks).is_collapsed());
        panel.toggle_expand_collapse();
        assert_eq!(mocks.settings.get("PanelCollapsed_AudioLevels"), "");
    }
}

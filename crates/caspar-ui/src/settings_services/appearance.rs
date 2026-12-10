//! Settings > Appearance, fonts, the meters' clip level and the rundown's
//! cached settings: what the dialog's `appearance_changed`,
//! `apply_font_size`, `set_meter_clip_db` and `invalidate_rundown_config`
//! reach, and what the `unitSettingsChanged` event does to the rundown.
//!
//! The original does these in place, on statics shared by every widget:
//! `AppearanceSettings::load` fills `ColorCache` and `ChannelColor`,
//! `qApp->setStyleSheet` restyles every widget with the header colours and
//! the font size, `MeterBallistics::setClipDb` moves the meters' clip light,
//! and `RundownWidgetHelper::invalidateConfigCache` makes the rundown rows
//! read DelayType, MarkUsedItems and the rest again.
//!
//! Here the settings dialog runs inside the services, which cannot reach the
//! window. So [`AppearanceService`] does at once what is process-wide (the
//! meters' clip level) and records the rest; the window takes the record
//! once per frame ([`crate::services::Services::take_appearance_changes`])
//! and [`apply`] puts it into the shell and the panels on the same frame,
//! while Settings is still open, as the original's do.
//!
//! The process-wide `ColorCache` and `ChannelColor` of `caspar-common` (read
//! by the ops panels, the activity badges and the active-item animation) are
//! filled by [`load_globals`], at startup and on every change.

use crate::color::ToColor32;
use caspar_common::global::{channel_color, color_cache};
use caspar_common::meter_ballistics;
use caspar_panel_rundown::model::DisplaySettings;
use caspar_panel_rundown::palette::channel_color::ChannelColorSettings;
use caspar_panel_rundown::RundownViewModel;

use crate::appearance::{Appearance, HEADER_PANELS};
use crate::config::Config;
use crate::hosted::HostedPanels;
use crate::shell::Shell;

/// What Settings changed since the window last looked.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AppearanceChanges {
    /// `AppearanceSettings::load` and the style sheet: colours, header
    /// colours, channel colours.
    pub restyle: bool,
    /// `RundownWidgetHelper::invalidateConfigCache`.
    pub rundown_config: bool,
    /// The font size the style sheet now carries, in pixels.
    pub font_px: Option<i32>,
}

impl AppearanceChanges {
    /// Whether nothing changed.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// The appearance part of [`crate::settings_host::CoreServices`].
#[derive(Debug, Default)]
pub struct AppearanceService {
    changes: AppearanceChanges,
}

impl AppearanceService {
    /// `AppearanceSettings::load()` + `qApp->setStyleSheet(...)`. The
    /// original's callers also invalidate the rundown's cache on every reload
    /// (`applyPendingReset`, `cancel`), and the colours the rows paint with
    /// (active indicator, autostep, channel colours) come from the same
    /// reload, so the rundown is refreshed with it.
    pub fn appearance_changed(&mut self) {
        self.changes.restyle = true;
        self.changes.rundown_config = true;
    }

    /// `RundownWidgetHelper::invalidateConfigCache()`.
    pub fn invalidate_rundown_config(&mut self) {
        self.changes.rundown_config = true;
    }

    /// The debounced `QWidget { font-size: Npx; }`. A value under 1 is the
    /// original's fallback, 12.
    pub fn apply_font_size(&mut self, pixels: i32) {
        self.changes.font_px = Some(if pixels > 0 { pixels } else { 12 });
    }

    /// `MeterBallistics::setClipDb`: process-wide, so every meter (Audio
    /// Levels, the NDI viewer's) latches at the new level from its next
    /// sample. Bounded to -20..0 by `caspar-common`.
    pub fn set_meter_clip_db(&mut self, db: f64) {
        meter_ballistics::set_clip_db(db);
    }

    /// What changed since the last call.
    pub fn take(&mut self) -> AppearanceChanges {
        std::mem::take(&mut self.changes)
    }
}

/// `AppearanceSettings::load` into `caspar-common`'s process-wide
/// `ColorCache` and `ChannelColor`.
pub fn load_globals(config: &Config) {
    let appearance = Appearance::load(config);
    channel_color::set_angle(appearance.channel_angle);
    channel_color::set_offset(appearance.channel_offset);
    channel_color::set_saturation(appearance.channel_saturation);
    channel_color::set_lightness(appearance.channel_lightness);

    let value = |key: &str| config.get(key).to_string();
    let mut cache = color_cache::color_cache()
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    cache.pvw_button = value("PVWButtonColor");
    cache.step_button = value("STEPButtonColor");
    cache.preview_border = value("PreviewBorderColor");
    cache.autostep_highlight = value("AutostepHighlightColor");
    cache.active_indicator = value("ActiveIndicatorColor");
    cache.library_section_line = value("LibrarySectionLineColor");
    cache.header_line_master = value("HeaderLineMaster");
    cache.header_block_master = value("HeaderBlockMaster");
    cache.header_text_master = value("HeaderTextMaster");
    cache.header_line_rundown = value("HeaderLineRundown");
    cache.header_block_rundown = value("HeaderBlockRundown");
    cache.header_text_rundown = value("HeaderTextRundown");
    cache.customize_headers = config.get("CustomizeWidgetHeaders") == "true";
    for panel in HEADER_PANELS {
        cache.set_line_override(panel, &value(&format!("HeaderLine_{panel}")));
        cache.set_block_override(panel, &value(&format!("HeaderBlock_{panel}")));
        cache.set_text_override(panel, &value(&format!("HeaderText_{panel}")));
    }
    cache.clock_color1 = value("ClockColor1");
    cache.clock_color2 = value("ClockColor2");
    cache.clock_shadow = value("ClockShadowColor");
}

/// What the rundown rows read: `RundownWidgetHelper`'s `ConfigCache`
/// (DelayType, MarkUsedItems), the units and format its `formatDelay` /
/// `formatDuration` read from the database, and `ColorCache` /
/// `ChannelColor`'s colours. The values are taken as stored, as the
/// original's helpers take them.
pub fn display_settings(config: &Config) -> DisplaySettings {
    let appearance = Appearance::load(config);
    DisplaySettings {
        delay_unit: config.get("DelayType").to_string(),
        duration_unit: config.get("DurationUnit").to_string(),
        duration_format: config.get("DurationFormat").to_string(),
        mark_used_items: config.get("MarkUsedItems") == "true",
        use_drop_frame_notation: config.get("UseDropFrameNotation") == "true",
        channel_colors: ChannelColorSettings {
            angle: appearance.channel_angle,
            offset: appearance.channel_offset,
            saturation: appearance.channel_saturation,
            lightness: appearance.channel_lightness,
        },
        active_indicator: appearance.active_indicator.clone(),
        autostep_highlight: appearance.autostep_highlight.clone(),
        preview_redirect: false,
        allow_shell_commands: config.get("AllowShellCommands") == "true",
        // `RundownWidgetHelper`'s ConfigCache and OscTimeWidget compare to
        // "true"; the gateways' `conditionTimer` takes 1-3600 s, else 30.
        reverse_osc_time: config.get("ReverseOscTime") == "true",
        disable_in_and_out_points: config.get("DisableInAndOutPoints") == "true",
        gateway_recheck_seconds: match qtcompat::to_int_or_zero(config.get("GatewayRecheckSeconds"))
        {
            n @ 1..=3600 => n as u32,
            _ => 30,
        },
        tree: crate::theme::Theme::from_config(config.get("Theme")).rundown_tree_colors(),
    }
}

/// The rundown's settings read again; what the window sets per frame
/// (the preview redirect) is kept.
fn refresh_rundown(config: &Config, hosted: &mut HostedPanels) {
    let vm = hosted.rundown_vm_mut();
    let mut settings = display_settings(config);
    settings.preview_redirect = vm.view().settings.preview_redirect;
    // The rows keep the running theme's colours: a stored Theme shows only
    // after a restart, like the rest of the window (ui/window-follows-database-after-ok).
    settings.tree = vm.view().settings.tree;
    vm.set_settings(settings);
    vm.set_factory_settings(caspar_commands::item_factory::FactorySettings::from_config(
        |key| config.get(key).to_string(),
    ));
}

/// The clock's colours follow `ColorCache` on every paint in the original.
fn restyle_clock(config: &Config, hosted: &mut HostedPanels) {
    let settings = &mut hosted.clock.settings;
    let defaults = caspar_panel_status::clock::ClockSettings::from_config(
        "",
        "",
        "",
        "",
        "",
        [None, None, None],
    );
    let colour =
        |key: &str| qtcompat::color::from_style_sheet(config.get(key)).map(|c| c.to_color32());
    settings.colour1 = colour("ClockColor1").unwrap_or(defaults.colour1);
    settings.colour2 = colour("ClockColor2").unwrap_or(defaults.colour2);
    settings.shadow = colour("ClockShadowColor").unwrap_or(defaults.shadow);
}

/// What `MainWindow`'s constructor and the panels' constructors read once:
/// the clip level (only when it reads as a number), the colour caches, the
/// rundown's settings. (The undo limit is `crate::host::undo`'s.)
pub fn startup(config: &Config, hosted: &mut HostedPanels) {
    if let Some(clip) = qtcompat::to_double(config.get("MeterClipLevel")) {
        meter_ballistics::set_clip_db(clip);
    }
    load_globals(config);
    refresh_rundown(config, hosted);
    // At start the rows take the stored theme's colours: only a Theme
    // changed while running waits for the restart.
    let vm = hosted.rundown_vm_mut();
    let mut settings = vm.view().settings.clone();
    settings.tree = display_settings(config).tree;
    vm.set_settings(settings);
}

/// Puts what Settings changed into the window. `shell.config` must already
/// hold the database's values.
pub fn apply(changes: &AppearanceChanges, shell: &mut Shell, hosted: &mut HostedPanels) {
    if changes.restyle {
        shell.reload_appearance();
        load_globals(&shell.config);
        restyle_clock(&shell.config, hosted);
        hosted.action.set_theme(shell.theme);
    }
    if let Some(px) = changes.font_px {
        // Every panel draws with the context's text styles, which the window
        // sets from this on its next frame (`App::restyle`).
        shell.font_px = px as f32;
    }
    if changes.rundown_config {
        refresh_rundown(&shell.config, hosted);
    }
}

/// `unitSettingsChanged` -> `RundownTreeWidget::refreshUnitLabels`: every row's
/// delay and duration labels again, in the units now stored.
pub fn unit_settings_changed(config: &Config, hosted: &mut HostedPanels) {
    refresh_rundown(config, hosted);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rows_start_in_the_stored_themes_colours() {
        for theme in ["Flat", "Curve", "Light"] {
            let mut config = Config::schema_defaults();
            config.set("Theme", theme);
            let hosted = crate::hosted::HostedPanels::new(&config, None, false);
            let tree = caspar_panel_rundown::RundownViewModel::view(&hosted.rundown.model)
                .settings
                .tree;
            assert_eq!(
                tree,
                crate::theme::Theme::from_config(theme).rundown_tree_colors(),
                "{theme}"
            );
        }
    }

    #[test]
    fn rows_read_the_playback_and_gateway_settings_as_stored() {
        let defaults = display_settings(&Config::schema_defaults());
        assert!(defaults.reverse_osc_time);
        assert!(defaults.disable_in_and_out_points);
        assert_eq!(defaults.gateway_recheck_seconds, 30);

        let mut config = Config::schema_defaults();
        config.set("ReverseOscTime", "false");
        config.set("DisableInAndOutPoints", "false");
        for (stored, seconds) in [("45", 45), (" 7 ", 7), ("1", 1), ("3600", 3600)] {
            config.set("GatewayRecheckSeconds", stored);
            let settings = display_settings(&config);
            assert!(!settings.reverse_osc_time && !settings.disable_in_and_out_points);
            assert_eq!(settings.gateway_recheck_seconds, seconds, "{stored:?}");
        }
        // Outside 1-3600, or not a number: the timer's 30 s.
        for stored in ["0", "-5", "3601", "abc", ""] {
            config.set("GatewayRecheckSeconds", stored);
            assert_eq!(
                display_settings(&config).gateway_recheck_seconds,
                30,
                "{stored:?}"
            );
        }
    }
}

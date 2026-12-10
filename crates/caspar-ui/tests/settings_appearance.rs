//! Settings > Appearance, font size, the meters' clip level, the rundown's
//! units and the undo limit take effect in the window as soon as the dialog
//! writes them (work item 111).
//!
//! Each step writes a setting the way the dialog does (the row's value into
//! the database, then `after_write`, or the session's debounced font write)
//! against the real database and event bus, then puts what the services
//! recorded into a real shell and hosted panels as the window does on its
//! next frame, and checks the panel that shows it.
//!
//! One test, because the clip level and the colour caches are process-wide,
//! as the original's statics are.

use std::time::{Duration, Instant};

use caspar_common::global::{channel_color, color_cache};
use caspar_common::meter_ballistics;
use caspar_core::client::DatabaseSource;
use caspar_panel_rundown::RundownViewModel;
use caspar_panel_settings::host::SettingsBackend;
use caspar_panel_settings::rules::CommonLayoutRules;
use caspar_panel_settings::session::Session;
use caspar_panel_settings::settings_dialog::after_write;
use caspar_ui::config::Config;
use caspar_ui::hosted::HostedPanels;
use caspar_ui::services::{Services, WindowEvent};
use caspar_ui::settings_host::{CoreServices, DbBackend};
use caspar_ui::settings_services::appearance;
use caspar_ui::shell::Shell;

struct Window {
    services: Services,
    backend: DbBackend,
    dialog: CoreServices,
    shell: Shell,
    hosted: HostedPanels,
}

impl Window {
    fn open() -> Self {
        let services = Services::start(&DatabaseSource::Memory).expect("database");
        let config = config(&services);
        let backend = DbBackend::new(services.core.database.clone());
        let dialog = CoreServices::new(services.core.events.clone(), None);
        let hosted = HostedPanels::new(&config, Some(&services), false);
        Window {
            shell: Shell::new(config, false),
            services,
            backend,
            dialog,
            hosted,
        }
    }

    /// A row of the dialog changed: written, then what it drives.
    fn write(&mut self, key: &str, value: &str) {
        self.backend.set_config(key, value);
        after_write(key, &self.backend, &mut self.dialog);
    }

    /// The window's next frame: the services' record, then the bus.
    fn frame(&mut self) {
        let changes = self.dialog.appearance.take();
        if !changes.is_empty() {
            self.shell.config = config(&self.services);
            appearance::apply(&changes, &mut self.shell, &mut self.hosted);
        }
        for event in self.services.window_events() {
            match event {
                WindowEvent::UnitSettingsChanged => {
                    self.shell.config = config(&self.services);
                    appearance::unit_settings_changed(&self.shell.config, &mut self.hosted);
                }
                WindowEvent::UndoLimit(limit) => {
                    self.hosted
                        .rundown
                        .model
                        .edit(|r| caspar_ui::host::undo::set_limit(r, limit));
                }
                _ => {}
            }
        }
    }

    fn rows(&self) -> &caspar_panel_rundown::model::DisplaySettings {
        &self.hosted.rundown.model.view().settings
    }
}

fn config(services: &Services) -> Config {
    services
        .core
        .database
        .get_all_configurations()
        .into_iter()
        .collect()
}

// difference: ui/window-follows-database-after-ok
#[test]
fn settings_take_effect_in_the_window_while_the_dialog_is_open() {
    let mut w = Window::open();

    // Startup: the rundown reads the stored settings, not the view's defaults.
    let stored = |key: &str| w.shell.config.get(key).to_string();
    assert_eq!(w.rows().duration_format, stored("DurationFormat"));
    assert_eq!(w.rows().delay_unit, stored("DelayType"));
    assert_ne!(w.rows().duration_format, "Timecode");

    w.write("DurationFormat", "Timecode");
    w.frame();
    assert_eq!(w.rows().duration_format, "Timecode", "unitSettingsChanged");

    // Units: DelayType invalidates the cache and fires the event.
    w.write("DelayType", "Frames");
    w.frame();
    assert_eq!(w.rows().delay_unit, "Frames");
    w.write("DurationUnit", "Frames");
    w.frame();
    assert_eq!(w.rows().duration_unit, "Frames");

    // The rundown's cached config: MarkUsedItems.
    w.write("MarkUsedItems", "true");
    w.frame();
    assert!(w.rows().mark_used_items);

    // Colours: the active indicator in the rows, the preview border in the
    // shell, the caches the other panels read.
    w.write("ActiveIndicatorColor", "#ff00ff00");
    w.write("PreviewBorderColor", "#ff0000ff");
    w.frame();
    assert_eq!(w.rows().active_indicator, "#ff00ff00");
    assert_eq!(w.shell.appearance.preview_border, "#ff0000ff");
    assert_eq!(
        color_cache::color_cache().read().unwrap().active_indicator,
        "#ff00ff00"
    );

    // Channel colours (a slider, written after its debounce) reach the
    // rundown and caspar-common's ChannelColor.
    let mut session = Session::open(&w.backend, &CommonLayoutRules);
    let now = Instant::now();
    session.slider_changed("ChannelColorAngle", "90".into(), now);
    session.tick(now + Duration::from_secs(1), &mut w.backend, &mut w.dialog);
    w.frame();
    assert_eq!(w.rows().channel_colors.angle, 90.0);
    assert_eq!(channel_color::angle(), 90.0);

    // Header colours: the shell paints panel headers from them.
    w.write("CustomizeWidgetHeaders", "true");
    w.write("HeaderBlock_Clock", "#ff112233");
    w.frame();
    let header = w
        .shell
        .appearance
        .header(caspar_ui::appearance::HeaderOwner::Panel("Clock"));
    assert!(header.block.is_some(), "{header:?}");

    // The clock's own colours.
    w.write("ClockColor1", "#ff102030");
    w.frame();
    assert_eq!(
        w.hosted.clock.settings.colour1,
        eframe::egui::Color32::from_rgba_unmultiplied(0x10, 0x20, 0x30, 0xff)
    );

    // Font size: the debounced write sets the size every panel draws with.
    let mut session = Session::open(&w.backend, &CommonLayoutRules);
    let now = Instant::now();
    session.font_size_changed(17, now);
    w.frame();
    assert_eq!(w.shell.font_px, 12.0, "not before the debounce");
    session.tick(now + Duration::from_secs(1), &mut w.backend, &mut w.dialog);
    w.frame();
    assert_eq!(w.shell.font_px, 17.0);
    assert_eq!(w.backend.config("FontSize"), "17");

    // Meter clip level, bounded as MeterBallistics::setClipDb bounds it.
    w.write("MeterClipLevel", "-2");
    assert_eq!(meter_ballistics::clip_db(), -2.0);
    w.write("MeterClipLevel", "-40");
    assert_eq!(meter_ballistics::clip_db(), -20.0);
    w.write("MeterClipLevel", "-0.1");

    // Undo limit: taken while nothing has been done (QUndoStack).
    w.write("UndoHistoryLimit", "20");
    w.frame();
    assert_eq!(w.hosted.rundown.model.rundown().undo_stack().limit(), 20);

    // Cancel puts every setting back and the window with it.
    let mut session = Session::open(&w.backend, &CommonLayoutRules);
    w.write("DelayType", "Milliseconds");
    w.write("ActiveIndicatorColor", "#ffabcdef");
    w.frame();
    assert_eq!(w.rows().active_indicator, "#ffabcdef");
    session.cancel(&mut w.backend, &mut w.dialog);
    w.frame();
    assert_eq!(w.rows().active_indicator, "#ff00ff00");
    assert_eq!(w.rows().delay_unit, "Frames");
}

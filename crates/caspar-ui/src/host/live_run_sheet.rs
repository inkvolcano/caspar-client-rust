//! The Live Run Sheet in the window (`Widgets/LiveRunSheet`): every open
//! rundown as the page at `http://<this machine>:<port>/runsheet` shows it,
//! with what is on air marked, a countdown to the end of the playing item,
//! the next item, and the loudness of every measured channel.
//!
//! The page, its JSON and the rules (which item is primary on air, which is
//! next, the amber and red countdown) are `caspar_sheets::live_run_sheet`
//! and `caspar_common::live_run_sheet_rules`. The server and the on/off
//! switch are Settings' (`crate::settings_services::sheets`). This module
//! hands the page what the window shows:
//!
//! | Original | Here |
//! |---|---|
//! | `LiveRunSheet::setArea` + walking the rundown widgets per request | [`LiveViews`], a copy of the open tabs taken by [`LiveRunSheetHost::sync`] |
//! | `LiveRunSheet::noteExecuted` from `AbstractPlayoutCommand::executeCommand` | [`LiveRunSheetHost::note_executed`] on the rundown's `Execute` / `ExecutePlay` effects |
//! | `LoudnessMonitor::started()` | [`LiveViews::loudness`] over the window's [`LoudnessMonitors`] |
//! | `OscTimeWidget` clip time | the row's `Playback` (elapsed, length, paused) |
//! | `RundownAudioWidget::clipTime` | the row's `AudioTime` |

use std::sync::{Arc, Mutex};

use caspar_panel_rundown::model::{DisplaySettings, ItemId, RundownTab, RundownView};
use caspar_panel_rundown::timing;
use caspar_panel_rundown::RundownViewModel;
use caspar_preview::loudness_monitor::LoudnessMonitors;
use caspar_sheets::live_run_sheet::{
    self, ClipTime, ItemView, LiveRundowns, LoudnessView, PlayoutType,
};

use crate::settings_services::sheets::SheetsServices;

/// How often the open rundowns are copied for the page. The page polls
/// about once a second; the original read the widgets on each request.
pub const LIVE_SYNC_MS: i64 = 250;

/// The open rundowns, copied from the window for the server's threads, and
/// the loudness monitors, read on each request.
#[derive(Default)]
pub struct LiveViews {
    views: Mutex<Vec<live_run_sheet::RundownView>>,
    monitors: Mutex<Option<Arc<LoudnessMonitors>>>,
}

impl LiveViews {
    /// Replaces the rundowns the page shows.
    pub fn set(&self, views: Vec<live_run_sheet::RundownView>) {
        *self.views.lock().unwrap_or_else(|p| p.into_inner()) = views;
    }

    /// The window's loudness monitors: every started one is on the page.
    pub fn set_monitors(&self, monitors: Arc<LoudnessMonitors>) {
        *self.monitors.lock().unwrap_or_else(|p| p.into_inner()) = Some(monitors);
    }
}

impl LiveRundowns for LiveViews {
    fn rundowns(&self) -> Vec<live_run_sheet::RundownView> {
        self.views.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }

    fn loudness(&self) -> Vec<LoudnessView> {
        let Some(monitors) = self
            .monitors
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
        else {
            return Vec::new();
        };
        let now = chrono::Utc::now().timestamp_millis();
        monitors
            .started()
            .into_iter()
            .map(|monitor| {
                let m = monitor.lock().unwrap_or_else(|p| p.into_inner());
                LoudnessView {
                    server: m.server().to_string(),
                    channel: m.channel(),
                    short_term: m.short_term(now),
                    integrated: m.integrated(),
                    measured: m.measured(),
                }
            })
            .collect()
    }
}

/// Every open tab as the page shows it: each pane's tabs in order, the
/// focused pane's current tab the one on screen.
pub fn live_views(view: &RundownView) -> Vec<live_run_sheet::RundownView> {
    let mut out = Vec::new();
    for (p, pane) in view.panes.iter().enumerate() {
        for (t, tab) in pane.tabs.iter().enumerate() {
            let on_screen = p == view.focused_pane && t == pane.current;
            out.push(live_view_of(tab, &view.settings, on_screen));
        }
    }
    out
}

/// One tab: rows depth first, with the timing bar's lengths (a row the bar
/// counts on its own has its seconds, any other -1), the clip time of a
/// playing clip, and the tree's cursor.
pub fn live_view_of(
    tab: &RundownTab,
    settings: &DisplaySettings,
    on_screen: bool,
) -> live_run_sheet::RundownView {
    let timing = timing::compute(tab, settings);
    let items = tab
        .walk()
        .into_iter()
        .map(|(item, depth)| ItemView {
            id: item.id.0,
            depth: i32::try_from(depth).unwrap_or(i32::MAX),
            label: item.label.clone(),
            name: item.name.clone(),
            kind: item.item_type.clone(),
            device_name: item.device.clone(),
            channel: item.channel,
            layer: item.videolayer,
            note: item.note.clone(),
            disabled: item.disabled,
            length: timing
                .leaves
                .iter()
                .find(|leaf| leaf.item == item.id)
                .map_or(-1.0, |leaf| leaf.seconds),
            // A movie's clip from its time display; an audio row's from
            // what its server last said while it played. A File Recorder's
            // time display is no clip (`clipTime` is not overridden).
            clip: item
                .playback
                .as_ref()
                .filter(|p| !p.record_only)
                .map(|p| ClipTime {
                    elapsed: f64::from(p.progress) * p.length_seconds,
                    total: p.length_seconds,
                    paused: p.paused,
                })
                .or_else(|| {
                    item.audio_time.map(|a| ClipTime {
                        elapsed: a.elapsed,
                        total: a.total,
                        paused: a.paused,
                    })
                }),
            current: tab.current == Some(item.id),
        })
        .collect();
    live_run_sheet::RundownView {
        // A rundown never saved is "Untitled rundown" on the page.
        path: if tab.path == crate::rundown_vm::NEW_RUNDOWN {
            live_run_sheet::DEFAULT_RUNDOWN_NAME.to_string()
        } else {
            tab.path.clone()
        },
        on_screen,
        hard_out: tab.hard_out.clone(),
        items,
    }
}

/// The window's side of the live run sheet.
pub struct LiveRunSheetHost {
    sheets: SheetsServices,
    /// What the page reads.
    pub live: Arc<LiveViews>,
    synced_ms: Option<i64>,
}

impl LiveRunSheetHost {
    /// Hands the page its view of the window (`setArea`).
    pub fn new(sheets: SheetsServices) -> Self {
        let live = Arc::new(LiveViews::default());
        sheets.run_sheet.set_view(live.clone());
        Self {
            sheets,
            live,
            synced_ms: None,
        }
    }

    /// Copies the open rundowns, at most every [`LIVE_SYNC_MS`] and only
    /// while the live run sheet is on.
    pub fn sync(&mut self, rundown: &impl RundownViewModel, now_ms: i64) {
        if self
            .synced_ms
            .is_some_and(|last| (0..LIVE_SYNC_MS).contains(&(now_ms - last)))
        {
            return;
        }
        self.synced_ms = Some(now_ms);
        if !self.sheets.live_run_sheet_enabled() {
            return;
        }
        self.live.set(live_views(rundown.view()));
    }

    /// The rundown executed `item` (`noteExecuted`): Play starts its
    /// countdown and makes it the one on air, Stop and Clear end it, a
    /// channel or layer clear takes everything there off air. The item is
    /// looked up in its tab for its server, channel and layer.
    pub fn note_executed(
        &self,
        view: &RundownView,
        tab: caspar_panel_rundown::model::TabId,
        item: u64,
        action: PlayoutType,
        now_ms: i64,
    ) {
        let row = view
            .panes
            .iter()
            .flat_map(|pane| &pane.tabs)
            .filter(|open| open.id == tab)
            .find_map(|tab| tab.find(ItemId(item)));
        if let Some((row, _)) = row {
            self.sheets.run_sheet.note_executed(
                item,
                &row.device,
                row.videolayer,
                action,
                row.channel,
                now_ms,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rundown_vm::CoreRundownVm;
    use caspar_common::qt_json::{self, Json};
    use caspar_sheets::cache_server::RunSheetPages;

    fn rows(sheets: &SheetsServices) -> Vec<Json> {
        let Ok(Json::Object(root)) = qt_json::parse(&sheets.run_sheet.snapshot()) else {
            panic!("not an object");
        };
        let Some(Json::Array(rundowns)) = root.get("rundowns") else {
            panic!("no rundowns");
        };
        match rundowns.first() {
            Some(Json::Object(first)) => match first.get("items") {
                Some(Json::Array(rows)) => rows.clone(),
                _ => panic!("no items"),
            },
            _ => Vec::new(),
        }
    }

    fn field(row: &Json, key: &str) -> Option<Json> {
        match row {
            Json::Object(o) => o.get(key).cloned(),
            _ => None,
        }
    }

    fn primary(sheets: &SheetsServices) -> Option<Json> {
        let Ok(Json::Object(root)) = qt_json::parse(&sheets.run_sheet.snapshot()) else {
            panic!("not an object");
        };
        match root.get("rundowns") {
            Some(Json::Array(r)) => r.first().and_then(|r| field(r, "primary")),
            _ => None,
        }
    }

    // difference: ui/live-run-sheet-reads-copy-open
    #[test]
    fn the_page_lists_the_open_rundowns_and_follows_the_playing_item() {
        let sheets = SheetsServices::in_memory();
        let mut host = LiveRunSheetHost::new(sheets.clone());
        let vm = CoreRundownVm::demo();

        // Off: nothing is copied.
        host.sync(&vm, 0);
        assert!(host.live.rundowns().is_empty());

        sheets.set_live_run_sheet(true);
        assert!(sheets.run_sheet.is_enabled());
        host.sync(&vm, 1_000);
        let view = vm.view();
        let tabs: usize = view.panes.iter().map(|p| p.tabs.len()).sum();
        let copied = host.live.rundowns();
        assert_eq!(copied.len(), tabs);
        assert_eq!(copied.iter().filter(|v| v.on_screen).count(), 1);
        let pane = &view.panes[view.focused_pane];
        let tab = &pane.tabs[pane.current];
        let shown = copied.iter().find(|v| v.on_screen).unwrap();
        assert_eq!(shown.items.len(), tab.walk().len());
        assert_eq!(shown.items[0].id, tab.items[0].id.0);
        assert_eq!(rows(&sheets).len(), shown.items.len());

        // Nothing played: nothing is primary.
        assert_eq!(primary(&sheets), None);
        let idle = field(&rows(&sheets)[0], "state");

        // Played: that row is on air and the page follows it.
        let first = tab.items[0].id.0;
        let now = chrono::Utc::now().timestamp_millis();
        host.note_executed(
            view,
            view.panes[0].tabs[0].id,
            first,
            PlayoutType::Play,
            now,
        );
        assert_ne!(field(&rows(&sheets)[0], "state"), idle);
        assert_eq!(primary(&sheets), Some(Json::Integer(1)));

        // Stopped: off air again.
        host.note_executed(
            view,
            view.panes[0].tabs[0].id,
            first,
            PlayoutType::Stop,
            now,
        );
        assert_eq!(field(&rows(&sheets)[0], "state"), idle);
        assert_eq!(primary(&sheets), None);

        // Within LIVE_SYNC_MS nothing is copied again.
        host.live.set(Vec::new());
        host.sync(&vm, 1_000 + LIVE_SYNC_MS - 1);
        assert!(host.live.rundowns().is_empty());
        host.sync(&vm, 1_000 + LIVE_SYNC_MS);
        assert_eq!(host.live.rundowns().len(), tabs);
    }

    #[test]
    fn an_unknown_item_changes_nothing() {
        let sheets = SheetsServices::in_memory();
        sheets.set_live_run_sheet(true);
        let mut host = LiveRunSheetHost::new(sheets.clone());
        let vm = CoreRundownVm::demo();
        host.sync(&vm, 0);
        host.note_executed(
            vm.view(),
            vm.view().panes[0].tabs[0].id,
            u64::MAX,
            PlayoutType::Play,
            0,
        );
        assert_eq!(primary(&sheets), None);
    }

    #[test]
    fn an_audio_clip_counts_and_a_recorder_time_does_not() {
        let vm = CoreRundownVm::demo();
        let view = vm.view().clone();
        let pane = &view.panes[view.focused_pane];
        let mut tab = pane.tabs[pane.current].clone();
        tab.items[0].audio_time = Some(caspar_panel_rundown::model::AudioTime {
            elapsed: 12.5,
            total: 60.0,
            paused: false,
        });
        tab.items[1].playback = Some(caspar_panel_rundown::model::Playback {
            time_text: "00:00:10:00".into(),
            record_only: true,
            recording: true,
            ..Default::default()
        });
        let live = live_view_of(&tab, &view.settings, true);
        let clip = live.items[0].clip.expect("the audio clip");
        assert_eq!((clip.elapsed, clip.total, clip.paused), (12.5, 60.0, false));
        assert_eq!(live.items[1].clip, None, "a recorder has no clipTime");
    }

    #[test]
    fn a_playing_clip_carries_its_time() {
        let vm = CoreRundownVm::demo();
        let view = vm.view().clone();
        let pane = &view.panes[view.focused_pane];
        let mut tab = pane.tabs[pane.current].clone();
        tab.items[0].playback = Some(caspar_panel_rundown::model::Playback {
            progress: 0.25,
            length_seconds: 40.0,
            paused: true,
            ..Default::default()
        });
        tab.hard_out = "22:00:00".into();
        let live = live_view_of(&tab, &view.settings, true);
        let clip = live.items[0].clip.expect("clip");
        assert_eq!(clip.elapsed, 10.0);
        assert_eq!(clip.total, 40.0);
        assert!(clip.paused);
        assert_eq!(live.hard_out, "22:00:00");
    }

    // difference: ui/live-run-sheet-reads-copy-open
    #[test]
    fn play_in_the_window_puts_the_row_on_air_on_the_page() {
        use crate::config::Config;
        use crate::hosted::HostedPanels;
        use caspar_rundown::ActionSource;
        let config = Config::schema_defaults();
        let mut hosted = HostedPanels::new(&config, None, false);
        hosted.rundown.model = CoreRundownVm::demo();
        let sheets = hosted.sheets.services.clone();
        sheets.set_live_run_sheet(true);
        let first = hosted.rundown.model.rundown().tree().top_level()[0];
        hosted
            .rundown
            .model
            .edit(|r| r.select(Some(first), &[first]));
        hosted.pump(chrono::Local::now(), None);
        assert_eq!(primary(&sheets), None);

        hosted.execute_playout(
            None,
            caspar_rundown::PlayoutType::Play,
            ActionSource::KeyPress,
            Some(first),
            false,
        );
        hosted.pump(chrono::Local::now(), None);
        // The page lists the rundown and follows the row that went on air.
        assert!(!rows(&sheets).is_empty());
        assert_eq!(primary(&sheets), Some(Json::Integer(1)));
    }
}

//! `Widgets/LiveRunSheet`: every open rundown as a page any phone or laptop on
//! the network can open (`http://<this machine>:<port>/runsheet`), with what is
//! on air marked and a countdown to the end of each playing clip, and of each
//! fired item that has a length (build 305).
//!
//! Read-only: it shows the rundowns, it changes nothing. Off unless the
//! `LiveRunSheet` setting is `true`; served by [`crate::cache_server`].
//!
//! The original walked the rundown widgets itself. Here the UI hands over what
//! it shows through [`LiveRundowns`], and items are known by an id the UI
//! chooses (the original used the command's address). The rules are
//! `caspar_common::live_run_sheet_rules` and `run_sheet_rules`.

use crate::cache_server::RunSheetPages;
use crate::settings::Settings;
use caspar_common::{live_run_sheet_rules as rules, run_sheet_rules, rundown_timing};
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

/// The page (`LiveRunSheetPage.h`), unchanged.
pub const PAGE_HTML: &str = include_str!("live_run_sheet_page.html");

/// `Rundown::DEFAULT_NAME`: the name of a rundown that was never saved.
pub const DEFAULT_RUNDOWN_NAME: &str = "";

/// Whether the live run sheet is on (`LiveRunSheet`).
pub fn is_enabled(settings: &dyn Settings) -> bool {
    settings.get("LiveRunSheet") == "true"
}

/// Turns the live run sheet on or off.
pub fn set_enabled(settings: &dyn Settings, on: bool) {
    settings.set("LiveRunSheet", if on { "true" } else { "false" });
}

/// The playout commands (`Playout::PlayoutType`).
pub use caspar_common::playout::PlayoutType;

/// A clip's own time from the server (`AbstractRundownWidget::clipTime`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClipTime {
    /// Seconds played.
    pub elapsed: f64,
    /// The clip's length in seconds.
    pub total: f64,
    /// Whether it is paused.
    pub paused: bool,
}

/// One row of a rundown, in tree order (depth first).
#[derive(Debug, Clone, Default)]
pub struct ItemView {
    /// The UI's id for the item's command.
    pub id: u64,
    /// Depth in the tree; 0 at the top.
    pub depth: i32,
    /// The label.
    pub label: String,
    /// The media or template name.
    pub name: String,
    /// The item type.
    pub kind: String,
    /// The server's name.
    pub device_name: String,
    /// The channel.
    pub channel: i32,
    /// The video layer.
    pub layer: i32,
    /// The item's note.
    pub note: String,
    /// Whether the item is disabled.
    pub disabled: bool,
    /// Planned length in seconds from the timing bar, `-1` for none.
    pub length: f64,
    /// `Some` when the item is a clip that is playing or paused.
    pub clip: Option<ClipTime>,
    /// The item has the tree's cursor.
    pub current: bool,
}

/// One open rundown.
#[derive(Debug, Clone, Default)]
pub struct RundownView {
    /// The rundown's path (`getActiveRundown`), empty for an unsaved one.
    pub path: String,
    /// Whether the rundown's tab is the one shown.
    pub on_screen: bool,
    /// The timing bar's hard out, empty for none.
    pub hard_out: String,
    /// The items, in tree order.
    pub items: Vec<ItemView>,
}

/// One channel's loudness, as the meters panel has it.
#[derive(Debug, Clone, PartialEq)]
pub struct LoudnessView {
    /// The server's name.
    pub server: String,
    /// The channel.
    pub channel: i32,
    /// LUFS; not finite = no reading.
    pub short_term: f64,
    /// Integrated loudness, LUFS.
    pub integrated: f64,
    /// Whether there is a reading.
    pub measured: bool,
}

/// What the UI shows, read on every request for `/runsheet.json`.
pub trait LiveRundowns: Send + Sync {
    /// The open rundowns, in the order they were found (on screen or not).
    fn rundowns(&self) -> Vec<RundownView>;
    /// Every channel being measured (`LoudnessMonitor::started`).
    fn loudness(&self) -> Vec<LoudnessView> {
        Vec::new()
    }
}

#[derive(Debug, Clone)]
struct OnAir {
    fired_at: i64,
    device: String,
    channel: i32,
    layer: i32,
}

/// The live run sheet.
pub struct LiveRunSheet {
    settings: Arc<dyn Settings>,
    view: Mutex<Option<Arc<dyn LiveRundowns>>>,
    on_air: Mutex<HashMap<u64, OnAir>>,
}

impl LiveRunSheet {
    /// A run sheet reading `settings`.
    pub fn new(settings: Arc<dyn Settings>) -> Self {
        Self {
            settings,
            view: Mutex::new(None),
            on_air: Mutex::new(HashMap::new()),
        }
    }

    /// Where the open rundowns are (`setArea`).
    pub fn set_view(&self, view: Arc<dyn LiveRundowns>) {
        *self.view.lock().unwrap() = Some(view);
    }

    /// The item's command is gone (the original listened for `destroyed`).
    pub fn forget(&self, id: u64) {
        self.on_air.lock().unwrap().remove(&id);
    }

    /// A playout action ran on an item, at `now` ms since the epoch.
    pub fn note_executed(
        &self,
        id: u64,
        device: &str,
        layer: i32,
        action: PlayoutType,
        channel: i32,
        now: i64,
    ) {
        let mut on_air = self.on_air.lock().unwrap();
        match action {
            PlayoutType::Play | PlayoutType::PlayNow => {
                on_air.insert(
                    id,
                    OnAir {
                        fired_at: now,
                        device: device.to_string(),
                        channel,
                        layer,
                    },
                );
            }
            PlayoutType::Stop | PlayoutType::Clear => {
                on_air.remove(&id);
            }
            PlayoutType::ClearVideoLayer | PlayoutType::ClearChannel => {
                // Everything on that channel (or that layer of it) is off air.
                let whole = action == PlayoutType::ClearChannel;
                on_air.retain(|_, e| {
                    !(e.device == device && e.channel == channel && (whole || e.layer == layer))
                });
            }
            _ => {}
        }
    }

    /// The page.
    pub fn page() -> &'static [u8] {
        PAGE_HTML.as_bytes()
    }

    /// `/runsheet.json` now.
    pub fn snapshot(&self) -> Vec<u8> {
        let now = chrono::Utc::now().timestamp_millis();
        let clock = chrono::Local::now().format("%H:%M:%S").to_string();
        let (rundowns, loudness) = match self.view.lock().unwrap().clone() {
            Some(view) => (view.rundowns(), view.loudness()),
            None => (Vec::new(), Vec::new()),
        };
        self.snapshot_of(&rundowns, &loudness, now, &clock)
    }

    /// The snapshot for given rundowns at `now` (ms), with `clock` as the
    /// local `HH:mm:ss` of `now`.
    pub fn snapshot_of(
        &self,
        views: &[RundownView],
        loudness: &[LoudnessView],
        now: i64,
        clock: &str,
    ) -> Vec<u8> {
        let on_air = self.on_air.lock().unwrap().clone();
        let mut root = Map::new();
        root.insert("now".into(), Value::from(now as f64));
        root.insert("clock".into(), Value::from(clock));

        // The one on screen first, then the rest in the order they were found.
        let mut ordered: Vec<&RundownView> = Vec::new();
        if let Some(screen) = views.iter().find(|v| v.on_screen) {
            ordered.push(screen);
        }
        let mut seen_screen = false;
        for v in views {
            if v.on_screen && !seen_screen {
                seen_screen = true;
                continue;
            }
            ordered.push(v);
        }

        let mut rundowns = Vec::new();
        for (index, rundown) in ordered.iter().enumerate() {
            let on_screen = index == 0 && seen_screen;
            rundowns.push(Value::Object(rundown_json(
                rundown, on_screen, &on_air, now,
            )));
        }
        root.insert("rundowns".into(), Value::Array(rundowns));

        // The loudness of every channel being measured (build 312).
        let servers: HashSet<&str> = loudness.iter().map(|l| l.server.as_str()).collect();
        let mut meters = Vec::new();
        for l in loudness {
            let mut entry = Map::new();
            let name = if servers.len() > 1 {
                format!("{} CH{}", l.server, l.channel)
            } else {
                format!("CH{}", l.channel)
            };
            entry.insert("name".into(), Value::from(name));
            if l.short_term.is_finite() {
                entry.insert("s".into(), Value::from(loudness_text(l.short_term)));
            }
            if l.integrated.is_finite() {
                entry.insert("i".into(), Value::from(loudness_text(l.integrated)));
            }
            entry.insert("est".into(), Value::from(!l.measured));
            meters.push(Value::Object(entry));
        }
        root.insert("loudness".into(), Value::Array(meters));

        // When the presenter countdown turns amber and red (build 314).
        let amber = qtcompat::to_int(&self.settings.get("RunSheetAmberSeconds")).unwrap_or(0);
        let red = qtcompat::to_int(&self.settings.get("RunSheetRedSeconds")).unwrap_or(0);
        root.insert(
            "amber".into(),
            Value::from(if amber > 0 { amber } else { 30 }),
        );
        root.insert("red".into(), Value::from(if red > 0 { red } else { 10 }));

        crate::qjson::compact(&Value::Object(root)).into_bytes()
    }
}

fn rundown_json(
    rundown: &RundownView,
    on_screen: bool,
    on_air: &HashMap<u64, OnAir>,
    now: i64,
) -> Map<String, Value> {
    let mut rows: Vec<Map<String, Value>> = Vec::new();
    let mut lengths = Vec::new();
    let mut picks = Vec::new();
    let mut selected = -1;

    for item in &rundown.items {
        let length = item.length;
        let clip = item.clip;
        let fired_at = on_air.get(&item.id).map(|e| e.fired_at).unwrap_or(-1);
        let live = rules::live_state(
            clip.is_some(),
            clip.map(|c| c.elapsed).unwrap_or(0.0),
            clip.map(|c| c.total).unwrap_or(0.0),
            clip.map(|c| c.paused).unwrap_or(false),
            fired_at,
            if clip.is_some() { -1.0 } else { length },
            now,
        );

        let mut json = Map::new();
        json.insert("depth".into(), Value::from(item.depth));
        let label = if item.label.is_empty() {
            &item.name
        } else {
            &item.label
        };
        json.insert("label".into(), Value::from(label.as_str()));
        json.insert("type".into(), Value::from(item.kind.as_str()));
        if !item.device_name.is_empty() && item.channel > 0 {
            json.insert(
                "where".into(),
                Value::from(format!(
                    "{} {}-{}",
                    item.device_name, item.channel, item.layer
                )),
            );
        }
        json.insert(
            "length".into(),
            Value::from(if length >= 0.0 {
                rundown_timing::format_length(length)
            } else {
                String::new()
            }),
        );
        if !item.note.is_empty() {
            json.insert("note".into(), Value::from(item.note.as_str()));
        }
        if item.disabled {
            json.insert("disabled".into(), Value::from(true));
        }
        json.insert("state".into(), Value::from(rules::state_text(live.state)));
        if live.remaining >= 0.0 {
            json.insert("remaining".into(), Value::from(live.remaining));
            if live.state != rules::State::Paused {
                json.insert(
                    "endsAt".into(),
                    Value::from(now as f64 + live.remaining * 1000.0),
                );
            }
        }

        picks.push(rules::Pick {
            on_air: live.state != rules::State::Idle,
            disabled: item.disabled,
            remaining: live.remaining,
            fired_at,
        });
        if item.current {
            selected = rows.len() as i32;
        }
        rows.push(json);
        lengths.push(length);
    }

    let hard_out = &rundown.hard_out;
    let starts = run_sheet_rules::starts(&lengths, rundown_timing::parse_hard_out(hard_out));

    let mut items = Vec::new();
    for (i, mut json) in rows.into_iter().enumerate() {
        json.insert("n".into(), Value::from(i as i32 + 1));
        if let Some(start) = starts.get(i).filter(|s| !s.is_empty()) {
            json.insert("start".into(), Value::from(start.as_str()));
        }
        items.push(Value::Object(json));
    }

    let mut entry = Map::new();
    let name = if rundown.path == DEFAULT_RUNDOWN_NAME {
        "Untitled rundown".to_string()
    } else {
        qtcompat::file_info::complete_base_name(&rundown.path).to_string()
    };
    entry.insert("name".into(), Value::from(name));
    entry.insert("onScreen".into(), Value::from(on_screen));
    if !hard_out.is_empty() {
        entry.insert("hardOut".into(), Value::from(hard_out.as_str()));
    }
    entry.insert(
        "total".into(),
        Value::from(rundown_timing::format_length(run_sheet_rules::total(
            &lengths,
        ))),
    );

    // The presenter view's two items.
    let primary = rules::primary_on_air(&picks);
    let up_next = rules::next_item(&picks, selected);
    if primary >= 0 {
        entry.insert("primary".into(), Value::from(primary + 1));
    }
    if up_next >= 0 {
        entry.insert("next".into(), Value::from(up_next + 1));
    }
    entry.insert("items".into(), Value::Array(items));
    entry
}

/// `Loudness::text`.
pub use caspar_common::loudness_meter::text as loudness_text;

impl RunSheetPages for LiveRunSheet {
    fn is_enabled(&self) -> bool {
        is_enabled(&*self.settings)
    }
    fn page(&self) -> Vec<u8> {
        PAGE_HTML.as_bytes().to_vec()
    }
    fn snapshot(&self) -> Vec<u8> {
        LiveRunSheet::snapshot(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::MemorySettings;

    fn item(id: u64, label: &str, length: f64) -> ItemView {
        ItemView {
            id,
            label: label.into(),
            kind: "MOVIE".into(),
            device_name: "Main".into(),
            channel: 1,
            layer: 10,
            length,
            ..Default::default()
        }
    }

    // difference: sheets/live-run-sheet
    #[test]
    fn fired_item_counts_down_and_unsaved_rundown_is_untitled() {
        let sheet = LiveRunSheet::new(Arc::new(MemorySettings::new()));
        sheet.note_executed(1, "Main", 10, PlayoutType::Play, 1, 1_000);
        let views = vec![
            RundownView {
                path: "/shows/Evening news.xml".into(),
                items: vec![item(5, "Other", -1.0)],
                ..Default::default()
            },
            RundownView {
                path: String::new(),
                on_screen: true,
                items: vec![
                    ItemView {
                        current: true,
                        ..item(1, "Opener", 20.0)
                    },
                    item(2, "", 5.0),
                ],
                ..Default::default()
            },
        ];
        let json = String::from_utf8(sheet.snapshot_of(&views, &[], 6_000, "12:00:06")).unwrap();
        assert_eq!(
            json,
            concat!(
                "{\"amber\":30,\"clock\":\"12:00:06\",\"loudness\":[],\"now\":6000,\"red\":10,\"rundowns\":[",
                "{\"items\":[{\"depth\":0,\"endsAt\":21000,\"label\":\"Opener\",\"length\":\"0:20\",\"n\":1,\"remaining\":15,\"start\":\"+0:00\",\"state\":\"onair\",\"type\":\"MOVIE\",\"where\":\"Main 1-10\"},",
                "{\"depth\":0,\"label\":\"\",\"length\":\"0:05\",\"n\":2,\"start\":\"+0:20\",\"state\":\"\",\"type\":\"MOVIE\",\"where\":\"Main 1-10\"}],",
                "\"name\":\"Untitled rundown\",\"next\":2,\"onScreen\":true,\"primary\":1,\"total\":\"0:25\"},",
                "{\"items\":[{\"depth\":0,\"label\":\"Other\",\"length\":\"\",\"n\":1,\"state\":\"\",\"type\":\"MOVIE\",\"where\":\"Main 1-10\"}],",
                "\"name\":\"Evening news\",\"next\":1,\"onScreen\":false,\"total\":\"0:00\"}]}"
            )
        );

        sheet.note_executed(9, "Main", 0, PlayoutType::ClearChannel, 1, 7_000);
        let json = String::from_utf8(sheet.snapshot_of(&views, &[], 7_000, "x")).unwrap();
        assert!(!json.contains("\"primary\""), "{json}");
    }

    // difference: sheets/complete-base-name-qtcompat-file-info
    #[test]
    fn a_rundowns_name_takes_the_platforms_separators() {
        let sheet = LiveRunSheet::new(Arc::new(MemorySettings::new()));
        let views = vec![RundownView {
            path: "C:\\shows\\Evening.news.xml".into(),
            items: vec![item(1, "Opener", 1.0)],
            ..Default::default()
        }];
        let json = String::from_utf8(sheet.snapshot_of(&views, &[], 0, "x")).unwrap();
        // QFileInfo: a backslash separates only on Windows.
        let name = if cfg!(windows) {
            "Evening.news"
        } else {
            "C:\\\\shows\\\\Evening.news"
        };
        assert!(json.contains(&format!("\"name\":\"{name}\"")), "{json}");
    }

    #[test]
    fn loudness_names_and_text() {
        let sheet = LiveRunSheet::new(Arc::new(
            MemorySettings::new()
                .with("RunSheetAmberSeconds", "45")
                .with("RunSheetRedSeconds", "x"),
        ));
        let meters = vec![
            LoudnessView {
                server: "A".into(),
                channel: 1,
                short_term: -23.25,
                integrated: f64::NEG_INFINITY,
                measured: true,
            },
            LoudnessView {
                server: "B".into(),
                channel: 2,
                short_term: -18.04,
                integrated: -20.0,
                measured: false,
            },
        ];
        let json = String::from_utf8(sheet.snapshot_of(&[], &meters, 0, "")).unwrap();
        assert_eq!(
            json,
            "{\"amber\":45,\"clock\":\"\",\"loudness\":[{\"est\":false,\"name\":\"A CH1\",\"s\":\"-23.3\"},{\"est\":true,\"i\":\"-20.0\",\"name\":\"B CH2\",\"s\":\"-18.0\"}],\"now\":0,\"red\":10,\"rundowns\":[]}"
        );
    }
}

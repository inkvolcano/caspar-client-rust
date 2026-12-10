//! Stand-in data for the placeholder panels, until the core crates feed them.
//!
//! Shaped like what the real sources give (rundown items with their command
//! colours, library entries by kind, servers with their channels) so a panel
//! written against it changes its source, not its drawing, when core lands.

use crate::color::{self, Rgba};

#[derive(Clone, Debug, PartialEq)]
pub struct RundownItem {
    pub kind: &'static str,
    pub label: &'static str,
    pub device: &'static str,
    pub channel: i32,
    pub layer: i32,
    pub delay: &'static str,
    pub duration: &'static str,
    /// `Global.h` Color::DEFAULT_*_COLOR for the item kind.
    pub color: Rgba,
    pub group_depth: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LibraryEntry {
    pub kind: &'static str,
    pub name: &'static str,
    pub device: &'static str,
    pub detail: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Server {
    pub name: &'static str,
    pub address: &'static str,
    pub version: &'static str,
    pub connected: bool,
    pub channels: i32,
}

pub struct MockData {
    pub rundown_name: &'static str,
    pub rundown: Vec<RundownItem>,
    pub library: Vec<LibraryEntry>,
    pub servers: Vec<Server>,
    pub activity: Vec<String>,
    pub recent: Vec<String>,
}

fn c(text: &str) -> Rgba {
    color::parse(text).unwrap_or(Rgba::new(0, 0, 0, 0))
}

impl MockData {
    pub fn new() -> Self {
        let item = |kind, label, channel, layer, delay, duration, color_text: &str, group_depth| {
            RundownItem {
                kind,
                label,
                device: "Studio A",
                channel,
                layer,
                delay,
                duration,
                color: c(color_text),
                group_depth,
            }
        };
        Self {
            // Rundown::DEFAULT_NAME
            rundown_name: "New Rundown",
            rundown: vec![
                item(
                    "GROUP",
                    "Opening",
                    1,
                    0,
                    "",
                    "",
                    "rgba(50, 100, 200, 128)",
                    0,
                ),
                item(
                    "MOVIE",
                    "OPENER_2026",
                    1,
                    10,
                    "0",
                    "00:00:12:00",
                    "rgba(70, 150, 210, 112)",
                    1,
                ),
                item(
                    "TEMPLATE",
                    "LOWER_THIRD - Anna Berg",
                    1,
                    20,
                    "50",
                    "00:00:06:00",
                    "rgba(40, 150, 140, 128)",
                    1,
                ),
                item(
                    "AUDIO",
                    "BED_LOOP",
                    1,
                    5,
                    "0",
                    "",
                    "rgba(90, 105, 125, 120)",
                    1,
                ),
                item(
                    "SEPARATOR",
                    "Segment 2",
                    0,
                    0,
                    "",
                    "",
                    "rgba(150, 25, 25, 160)",
                    0,
                ),
                item(
                    "STILL",
                    "BACKGROUND_BLUE",
                    2,
                    1,
                    "0",
                    "",
                    "rgba(200, 170, 40, 128)",
                    0,
                ),
                item(
                    "MIXER",
                    "Fill: picture in picture",
                    2,
                    10,
                    "0",
                    "",
                    "rgba(180, 80, 20, 140)",
                    0,
                ),
                item(
                    "HTTPGET",
                    "Lights cue 4",
                    0,
                    0,
                    "0",
                    "",
                    "rgba(110, 130, 40, 128)",
                    0,
                ),
                item(
                    "CLEAROUTPUT",
                    "Clear channel 1",
                    1,
                    0,
                    "0",
                    "",
                    "rgba(200, 85, 85, 100)",
                    0,
                ),
            ],
            library: vec![
                LibraryEntry {
                    kind: "Media",
                    name: "OPENER_2026",
                    device: "Studio A",
                    detail: "MOVIE 1920x1080 50p",
                },
                LibraryEntry {
                    kind: "Media",
                    name: "BED_LOOP",
                    device: "Studio A",
                    detail: "AUDIO",
                },
                LibraryEntry {
                    kind: "Media",
                    name: "BACKGROUND_BLUE",
                    device: "Studio A",
                    detail: "STILL",
                },
                LibraryEntry {
                    kind: "Templates",
                    name: "LOWER_THIRD",
                    device: "Studio A",
                    detail: "HTML",
                },
                LibraryEntry {
                    kind: "Templates",
                    name: "SCOREBUG",
                    device: "Studio A",
                    detail: "HTML",
                },
                LibraryEntry {
                    kind: "Data",
                    name: "ELECTION_RESULTS",
                    device: "Studio A",
                    detail: "",
                },
                LibraryEntry {
                    kind: "Presets",
                    name: "Opening sequence",
                    device: "",
                    detail: "",
                },
            ],
            servers: vec![
                Server {
                    name: "Studio A",
                    address: "10.0.0.20",
                    version: "2.4.0",
                    connected: true,
                    channels: 2,
                },
                Server {
                    name: "Backup",
                    address: "10.0.0.21",
                    version: "",
                    connected: false,
                    channels: 2,
                },
            ],
            activity: vec![
                "Connected to Studio A (10.0.0.20)".into(),
                "Unable to connect to Backup (10.0.0.21)".into(),
                "Library refreshed: 3 media, 2 templates, 1 data".into(),
            ],
            recent: vec!["/home/operator/Rundowns/Evening news.xml".into()],
        }
    }
}

impl Default for MockData {
    fn default() -> Self {
        Self::new()
    }
}

//! Stand-in data for the placeholder panels, until the core crates feed them.
//!
//! Shaped like what the real sources give (rundown items with their command
//! colours, library entries by kind, servers with their channels) so a panel
//! written against it changes its source, not its drawing, when core lands.

use crate::color::Rgba;

#[derive(Clone, Debug, PartialEq)]
/// A mock rundown row.
pub struct RundownItem {
    /// The item type.
    pub kind: &'static str,
    /// The label.
    pub label: &'static str,
    /// The server.
    pub device: &'static str,
    /// The channel.
    pub channel: i32,
    /// The video layer.
    pub layer: i32,
    /// The delay, as shown.
    pub delay: &'static str,
    /// The duration, as shown.
    pub duration: &'static str,
    /// `Global.h` Color::DEFAULT_*_COLOR for the item kind.
    pub color: Rgba,
    /// How deep it is in groups.
    pub group_depth: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
/// A mock Library entry.
pub struct LibraryEntry {
    /// The type.
    pub kind: &'static str,
    /// The name.
    pub name: &'static str,
    /// The server.
    pub device: &'static str,
    /// What the second line says.
    pub detail: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
/// A mock server.
pub struct Server {
    /// Its name.
    pub name: &'static str,
    /// Its address.
    pub address: &'static str,
    /// The version it reports.
    pub version: &'static str,
    /// Whether it is connected.
    pub connected: bool,
    /// How many channels it has.
    pub channels: i32,
}

/// What the window shows when it runs without a database.
pub struct MockData {
    /// The rundown's name.
    pub rundown_name: &'static str,
    /// The rundown's rows.
    pub rundown: Vec<RundownItem>,
    /// The Library.
    pub library: Vec<LibraryEntry>,
    /// The servers.
    pub servers: Vec<Server>,
    /// Activity lines.
    pub activity: Vec<String>,
    /// Recent rundowns.
    pub recent: Vec<String>,
}

fn c(text: &str) -> Rgba {
    qtcompat::color::from_style_sheet(text).unwrap_or(Rgba::new(0, 0, 0, 0))
}

impl MockData {
    /// The example data.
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

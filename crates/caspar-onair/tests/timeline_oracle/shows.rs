//! Random shows (work item 348): wider random rundowns than the item-205
//! generator - more item types, gateways anywhere, longer chains of key
//! presses at random (and clustered) times, every playout key and both
//! Auto-Loop switches - run on the original's rundown widgets and on the
//! [`Player`](caspar_onair::Player), with the AMCP timelines compared to the
//! millisecond. A case that differs is shrunk to a minimal show: rows,
//! steps and settings are taken away one at a time for as long as the
//! original and the port still part, each try one run of the oracle.
//!
//! - `golden_shows_match_the_original`: `tests/golden/shows.{cases,transcript}`,
//!   always runs.
//! - `random_shows_match_the_oracle`: fresh shows through the compiled
//!   oracle (`AUTOPLAY_ORACLE`). `SHOW_CASES` (default 30) sets how many,
//!   `DIFF_SEED` replays a run, `SHOW_SHRINK` (default 3) how many failures
//!   are shrunk, `SHOW_SHRINK_RUNS` (default 400) the oracle runs each
//!   shrink may take, and `SHOW_FAILURES=<file>` also writes the shrunk
//!   cases there (CI uploads it). A shrunk case replays with
//!   `AUTOPLAY_CASES=<file>`, like any other.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use super::{
    amount, check_all, compare, find_row, golden, oracle, parse_cases, parse_transcripts,
    run_oracle, try_run_oracle, Case, CommandRundown, Parted, Rng, TriggerBanks, MAIN, UNITS,
};

/// One row of a show. `children` is `Some` for a group.
#[derive(Clone, Debug)]
struct Row {
    /// Stays with the row while the shrinker moves things around, so the
    /// steps keep naming it.
    id: u32,
    /// `(tag, value)` in file order; a value may hold markup.
    fields: Vec<(&'static str, String)>,
    children: Option<Vec<Row>>,
}

impl Row {
    fn render(&self, out: &mut String) {
        out.push_str("<item>");
        for (tag, value) in &self.fields {
            let _ = write!(out, "<{tag}>{value}</{tag}>");
        }
        if let Some(children) = &self.children {
            out.push_str("<items>");
            for child in children {
                child.render(out);
            }
            out.push_str("</items>");
        }
        out.push_str("</item>");
    }

    fn field(&self, tag: &str) -> Option<&str> {
        self.fields
            .iter()
            .find(|(name, _)| *name == tag)
            .map(|(_, value)| value.as_str())
    }

    fn set(&mut self, tag: &str, value: &str) {
        if let Some(slot) = self.fields.iter_mut().find(|(name, _)| *name == tag) {
            slot.1 = value.to_string();
        }
    }
}

#[derive(Clone, Debug)]
struct Step {
    at: u64,
    action: &'static str,
    row: u32,
}

#[derive(Clone, Debug)]
struct Show {
    delay_type: String,
    duration_unit: String,
    rows: Vec<Row>,
    steps: Vec<Step>,
    end: u64,
}

fn paths(rows: &[Row], prefix: &str, into: &mut BTreeMap<u32, String>) {
    for (i, row) in rows.iter().enumerate() {
        let path = if prefix.is_empty() {
            i.to_string()
        } else {
            format!("{prefix}.{i}")
        };
        if let Some(children) = &row.children {
            paths(children, &path, into);
        }
        into.insert(row.id, path);
    }
}

impl Show {
    fn case(&self, name: String) -> Case {
        let mut rows = String::new();
        for row in &self.rows {
            row.render(&mut rows);
        }
        let mut at = BTreeMap::new();
        paths(&self.rows, "", &mut at);
        let mut steps: Vec<(u64, String, String)> = self
            .steps
            .iter()
            .filter_map(|step| {
                at.get(&step.row)
                    .map(|path| (step.at, step.action.to_string(), path.clone()))
            })
            .collect();
        steps.sort_by_key(|step| step.0);
        Case {
            name,
            delay_type: self.delay_type.clone(),
            duration_unit: self.duration_unit.clone(),
            xml: format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?><items>\
                 <allowremotetriggering>false</allowremotetriggering>{rows}</items>"
            ),
            steps,
            end: self.end,
        }
    }

    fn row_count(&self) -> usize {
        let mut at = BTreeMap::new();
        paths(&self.rows, "", &mut at);
        at.len()
    }
}

// ---------------------------------------------------------------------------
// The generator
// ---------------------------------------------------------------------------

struct Generator<'a> {
    rng: &'a mut Rng,
    delay_type: String,
    duration_unit: String,
    serial: u32,
    /// Ids of the rows the steps may name.
    ids: Vec<u32>,
    gateways: u32,
}

fn fields(pairs: &[(&'static str, String)]) -> Vec<(&'static str, String)> {
    pairs.to_vec()
}

impl Generator<'_> {
    fn id(&mut self) -> u32 {
        self.serial += 1;
        self.serial
    }

    fn delay(&mut self) -> String {
        if self.rng.chance(30) {
            let frames = self.rng.range(1, 60);
            amount(&self.delay_type.clone(), frames, self.rng).to_string()
        } else {
            "0".into()
        }
    }

    fn duration(&mut self, percent: u64, frames: (u64, u64)) -> String {
        if self.rng.chance(percent) {
            let frames = self.rng.range(frames.0, frames.1);
            amount(&self.duration_unit.clone(), frames, self.rng).to_string()
        } else {
            "0".into()
        }
    }

    fn transition(&mut self) -> (String, String) {
        match self.rng.range(0, 3) {
            0 | 1 => ("CUT".into(), "0".into()),
            2 => ("MIX".into(), self.rng.range(1, 20).to_string()),
            _ => ("PUSH".into(), self.rng.range(1, 20).to_string()),
        }
    }

    fn flag(&mut self, percent: u64) -> String {
        self.rng.chance(percent).to_string()
    }

    /// The fields every row starts with.
    fn head(
        &mut self,
        kind: &str,
        label: String,
        name: String,
        layer: u64,
    ) -> Vec<(&'static str, String)> {
        let delay = self.delay();
        fields(&[
            ("type", kind.to_string()),
            ("devicename", MAIN.to_string()),
            ("label", label),
            ("name", name),
            ("channel", "1".into()),
            ("videolayer", layer.to_string()),
            ("delay", delay),
        ])
    }

    fn common(&mut self, row: &mut Vec<(&'static str, String)>) {
        // allowgpi .. triggerbank, as the file writes them (`COMMON`).
        row.extend(fields(&[
            ("allowgpi", "false".into()),
            ("allowremotetriggering", "false".into()),
            ("remotetriggerid", String::new()),
            ("storyid", String::new()),
            ("triggerbank", "0".into()),
        ]));
    }

    fn auto_loop(&mut self, row: &mut Vec<(&'static str, String)>) {
        // Always off in the file: the original arms rows saved with it on
        // as it reads them (onair/autoloop-on-open); the steps switch it on.
        let delay = self.rng.range(1, 4).to_string();
        row.extend(fields(&[
            ("autoloop", "false".into()),
            ("autoloopdelay", delay),
        ]));
    }

    fn layer(&mut self) -> u64 {
        *self.rng.pick(&[10, 10, 10, 20, 30])
    }

    /// Embedded transforms: from few values, so that some items follow one
    /// with the same.
    fn transforms(&mut self, row: &mut Vec<(&'static str, String)>) {
        if !self.rng.chance(35) {
            return;
        }
        let mut transforms = String::new();
        if self.rng.chance(60) {
            transforms += self
                .rng
                .pick(&["<opacity>0.5</opacity>", "<rotation>30</rotation>"]);
        }
        if self.rng.chance(40) {
            let property = self.rng.pick(&["opacity", "volume"]);
            transforms += &format!(
                "<entrance><property>{property}</property><from>0</from><to>1</to>\
                 <duration>12</duration><tween>EaseInSine</tween></entrance>"
            );
        }
        row.push(("transform", transforms));
    }

    fn movie(&mut self) -> Row {
        let id = self.id();
        let frames = self.rng.range(20, 260);
        let layer = self.layer();
        let mut row = self.head(
            "MOVIE",
            format!("Movie {id}"),
            format!("CLIPS/M{id}_{frames}"),
            layer,
        );
        let duration = self.duration(12, (25, 200));
        row.push(("duration", duration));
        self.common(&mut row);
        let (transition, length) = self.transition();
        let looped = self.flag(12);
        let freeze = self.flag(10);
        let next = self.flag(8);
        let auto_play = self.flag(70);
        row.extend(fields(&[
            ("transition", transition),
            ("transitionDuration", length),
            ("tween", "Linear".into()),
            ("direction", "RIGHT".into()),
            ("seek", "0".into()),
            ("length", "0".into()),
            ("loop", looped),
            ("freezeonload", freeze),
            ("triggeronnext", next),
            ("autoplay", auto_play),
        ]));
        self.auto_loop(&mut row);
        self.transforms(&mut row);
        row.extend(fields(&[
            ("color", "Transparent".into()),
            ("timecode", String::new()),
        ]));
        self.leaf(id, row)
    }

    fn still(&mut self) -> Row {
        let id = self.id();
        let mut row = self.head("STILL", format!("Still {id}"), format!("STILLS/S{id}"), 10);
        let duration = self.duration(70, (10, 150));
        row.push(("duration", duration));
        self.common(&mut row);
        let (transition, length) = self.transition();
        let next = self.flag(8);
        let auto_play = self.flag(65);
        row.extend(fields(&[
            ("transition", transition),
            ("transitionDuration", length),
            ("tween", "Linear".into()),
            ("direction", "RIGHT".into()),
            ("useauto", "false".into()),
            ("triggeronnext", next),
            ("autoplay", auto_play),
        ]));
        self.auto_loop(&mut row);
        self.transforms(&mut row);
        row.push(("color", "Transparent".into()));
        self.leaf(id, row)
    }

    fn template(&mut self) -> Row {
        let id = self.id();
        let layer = self.layer();
        let mut row = self.head(
            "TEMPLATE",
            format!("Strap {id}"),
            "STRAPS/LOWER_THIRD".into(),
            layer,
        );
        let duration = self.duration(60, (10, 150));
        row.push(("duration", duration));
        self.common(&mut row);
        let next = self.flag(10);
        let auto_play = self.flag(50);
        let invoke = if self.rng.chance(30) { "go" } else { "" };
        row.extend(fields(&[
            ("flashlayer", self.rng.range(1, 2).to_string()),
            ("invokes", format!("<invoke>{invoke}</invoke>")),
            ("invokehotkeyindex", "0".into()),
            ("invokelabels", "<invokelabel></invokelabel>".into()),
            ("usestoreddata", "false".into()),
            ("useuppercasedata", "false".into()),
            ("triggeronnext", next),
            ("autoplay", auto_play),
            ("sendasjson", "false".into()),
            ("newlinebehavior", "2".into()),
        ]));
        self.auto_loop(&mut row);
        self.transforms(&mut row);
        row.extend(fields(&[
            (
                "templatedata",
                format!("<componentdata><id>f0</id><value>Strap {id}</value></componentdata>"),
            ),
            ("color", "Transparent".into()),
        ]));
        self.leaf(id, row)
    }

    fn audio(&mut self) -> Row {
        let id = self.id();
        let frames = self.rng.range(20, 200);
        let mut row = self.head(
            "AUDIO",
            format!("Audio {id}"),
            format!("AUDIO/A{id}_{frames}"),
            30,
        );
        let duration = self.duration(20, (25, 150));
        row.push(("duration", duration));
        self.common(&mut row);
        let (transition, length) = self.transition();
        let looped = self.flag(15);
        row.extend(fields(&[
            ("transition", transition),
            ("transitionDuration", length),
            ("tween", "Linear".into()),
            ("direction", "RIGHT".into()),
            ("loop", looped),
            ("useauto", "false".into()),
            ("triggeronnext", "false".into()),
            ("color", "Transparent".into()),
        ]));
        self.leaf(id, row)
    }

    fn solid_color(&mut self) -> Row {
        let id = self.id();
        let mut row = self.head("SOLIDCOLOR", format!("Colour {id}"), String::new(), 10);
        let duration = self.duration(40, (10, 120));
        row.push(("duration", duration));
        self.common(&mut row);
        let (transition, length) = self.transition();
        let colour = self
            .rng
            .pick(&["#FF336699", "#FF000000", "#80FFFFFF"])
            .to_string();
        row.extend(fields(&[
            ("transition", transition),
            ("transitionDuration", length),
            ("tween", "Linear".into()),
            ("direction", "RIGHT".into()),
            ("solidcolor", colour),
            ("useauto", "false".into()),
            ("triggeronnext", "false".into()),
            ("color", "Transparent".into()),
        ]));
        self.leaf(id, row)
    }

    /// OPACITY or VOLUME: a mixer row, sometimes deferred.
    fn mixer(&mut self, kind: &'static str) -> Row {
        let id = self.id();
        let layer = self.layer();
        let mut row = self.head(kind, format!("{kind} {id}"), String::new(), layer);
        let duration = self.duration(20, (10, 100));
        row.push(("duration", duration));
        self.common(&mut row);
        let tag = if kind == "OPACITY" {
            "opacity"
        } else {
            "volume"
        };
        let value = self.rng.pick(&["0", "0.5", "1"]).to_string();
        let length = self.rng.range(0, 25).to_string();
        let defer = self.flag(20);
        row.extend(fields(&[
            (tag, value),
            ("transitionDuration", length),
            ("tween", "Linear".into()),
            ("triggeronnext", "false".into()),
            ("defer", defer),
            ("color", "Transparent".into()),
        ]));
        self.leaf(id, row)
    }

    fn custom(&mut self) -> Row {
        let id = self.id();
        let mut row = self.head("CUSTOMCOMMAND", format!("Custom {id}"), String::new(), 10);
        let duration = self.duration(30, (10, 100));
        row.push(("duration", duration));
        self.common(&mut row);
        row.extend(fields(&[
            ("stopCommand", format!("STOP 1-40 // {id}")),
            ("playCommand", format!("PLAY 1-40 \"CUSTOM/C{id}\"")),
            ("loadCommand", String::new()),
            ("pauseCommand", "PAUSE 1-40".into()),
            ("nextCommand", String::new()),
            ("updateCommand", String::new()),
            ("invokeCommand", String::new()),
            ("previewCommand", String::new()),
            ("clearCommand", "CLEAR 1-40".into()),
            ("clearVideolayerCommand", String::new()),
            ("clearChannelCommand", String::new()),
            ("triggeronnext", "false".into()),
            ("color", "Transparent".into()),
        ]));
        self.leaf(id, row)
    }

    fn plain(&mut self, kind: &'static str, extra: &[(&'static str, String)]) -> Row {
        let id = self.id();
        let mut row = self.head(kind, format!("{kind} {id}"), String::new(), 10);
        let duration = self.duration(10, (10, 60));
        row.push(("duration", duration));
        self.common(&mut row);
        row.extend(extra.iter().cloned());
        row.push(("color", "Transparent".into()));
        self.leaf(id, row)
    }

    fn leaf(&mut self, id: u32, fields: Vec<(&'static str, String)>) -> Row {
        self.ids.push(id);
        Row {
            id,
            fields,
            children: None,
        }
    }

    fn any_leaf(&mut self) -> Row {
        match self.rng.range(0, 99) {
            0..=37 => self.movie(),
            38..=57 => self.still(),
            58..=69 => self.template(),
            70..=74 => self.audio(),
            75..=79 => self.solid_color(),
            80..=83 => self.mixer("OPACITY"),
            84..=86 => self.mixer("VOLUME"),
            87..=90 => self.custom(),
            91..=93 => {
                let channel = self.flag(50);
                self.plain(
                    "CLEAROUTPUT",
                    &[("clearchannel", channel), ("triggeronnext", "false".into())],
                )
            }
            // No PLAYOUTCOMMAND: it presses a key on the rundown's current
            // row, which this test does not replay on the port, and a "Play"
            // one inside the current group plays that group again forever
            // (the original's event loop never goes idle).
            94..=95 => self.plain("SEPARATOR", &[]),
            96..=97 => self.plain("STOPAUTOLOOPS", &[]),
            _ => {
                let (transition, length) = self.transition();
                self.plain(
                    "FADETOBLACK",
                    &[
                        ("transition", transition),
                        ("transitionDuration", length),
                        ("tween", "Linear".into()),
                        ("direction", "RIGHT".into()),
                        ("useauto", "false".into()),
                        ("triggeronnext", "false".into()),
                    ],
                )
            }
        }
    }

    /// An autoplay gateway entrance (`exit` None) or exit.
    fn gateway(&mut self, gateway: &str, exit: Option<&str>, selected: &str) -> Row {
        let id = self.id();
        let label = match exit {
            Some(exit) => format!("{gateway} {exit}"),
            None => format!("{gateway} entrance"),
        };
        let mut row = fields(&[
            ("type", "AUTOPLAYGATEWAY".into()),
            ("label", label),
            ("channel", "1".into()),
            ("videolayer", "10".into()),
            ("delay", "0".into()),
            ("duration", "0".into()),
        ]);
        self.common(&mut row);
        row.extend(fields(&[
            ("gatewayid", gateway.to_string()),
            ("isexit", exit.is_some().to_string()),
            ("exitlabel", exit.unwrap_or_default().to_string()),
            ("selectedexitlabel", selected.to_string()),
            ("conditionenabled", "false".into()),
            ("conditionoperator", "0".into()),
            ("conditionhour", "0".into()),
            ("conditionminute", "0".into()),
            ("conditionsecond", "0".into()),
            ("conditionexitlabel", String::new()),
        ]));
        self.leaf(id, row)
    }

    /// A list of rows: leaves, inner groups below `depth` 2.
    fn rows(&mut self, count: u64, depth: u32) -> Vec<Row> {
        (0..count)
            .map(|_| {
                if depth < 2 && self.rng.chance(if depth == 0 { 45 } else { 12 }) {
                    self.group(depth)
                } else {
                    self.any_leaf()
                }
            })
            .collect()
    }

    fn group(&mut self, depth: u32) -> Row {
        let id = self.id();
        let count = self.rng.range(1, 6);
        let children = self.rows(count, depth + 1);
        self.ids.push(id);
        let auto_play = self.flag(75);
        let looped = self.flag(25);
        let expanded = self.flag(75);
        let mut row = fields(&[
            ("type", "GROUP".into()),
            ("label", format!("Group {id}")),
            ("expanded", expanded),
            ("channel", "1".into()),
            ("videolayer", "10".into()),
            ("delay", "0".into()),
            ("duration", "0".into()),
        ]);
        self.common(&mut row);
        row.extend(fields(&[
            ("notes", String::new()),
            ("autoplay", auto_play),
            ("loop", looped),
            ("autoloop", "false".into()),
            ("autoloopdelay", "5".into()),
            ("color", "Transparent".into()),
        ]));
        Row {
            id,
            fields: row,
            children: Some(children),
        }
    }

    /// Puts a gateway pair into random lists of the show: an entrance in one
    /// place, its exits (one or two) anywhere after it. One pair, entrance
    /// first: with two pairs, or an exit before its entrance, the hand-over
    /// can lead round in a circle, on which the original loops for ever
    /// (`rundown/autoplay-gateway-circle-skipped`) and the oracle never ends.
    fn add_gateways(&mut self, rows: &mut Vec<Row>) {
        if !self.rng.chance(35) {
            return;
        }
        self.gateways += 1;
        let name = format!("G{}", self.gateways);
        let two = self.rng.chance(30);
        let selected = if two && self.rng.chance(50) {
            "Exit B"
        } else {
            "Exit A"
        };
        let entrance = self.gateway(&name, None, selected);
        let entrance_id = entrance.id;
        insert_somewhere(self.rng, rows, entrance);
        let mut exits = vec![self.gateway(&name, Some("Exit A"), "Exit A")];
        if two {
            exits.push(self.gateway(&name, Some("Exit B"), "Exit A"));
        }
        let exit_ids: Vec<u32> = exits.iter().map(|exit| exit.id).collect();
        for exit in exits {
            insert_somewhere(self.rng, rows, exit);
        }
        // The entrance takes the place of the first of the three in file
        // order, so every exit comes after it.
        let mut order = Vec::new();
        ids(rows, &mut order);
        let first = order
            .iter()
            .copied()
            .find(|id| *id == entrance_id || exit_ids.contains(id))
            .unwrap();
        if first != entrance_id {
            let entrance = row_mut(rows, entrance_id).unwrap().clone();
            let exit = row_mut(rows, first).unwrap().clone();
            *row_mut(rows, entrance_id).unwrap() = exit;
            *row_mut(rows, first).unwrap() = entrance;
        }
    }
}

/// Inserts `row` at a random place: the top level or any group's list.
fn insert_somewhere(rng: &mut Rng, rows: &mut Vec<Row>, row: Row) {
    let groups: Vec<usize> = rows
        .iter()
        .enumerate()
        .filter(|(_, row)| row.children.is_some())
        .map(|(i, _)| i)
        .collect();
    if !groups.is_empty() && rng.chance(65) {
        let group = *rng.pick(&groups);
        let children = rows[group].children.as_mut().unwrap();
        insert_somewhere(rng, children, row);
    } else {
        let at = rng.range(0, rows.len() as u64) as usize;
        rows.insert(at, row);
    }
}

const ACTIONS: &[(&str, u64)] = &[
    ("play", 30),
    ("next", 9),
    ("stop", 10),
    ("playnow", 6),
    ("load", 6),
    ("pause", 6),
    ("clear", 4),
    ("clearvideolayer", 3),
    ("clearchannel", 3),
    ("update", 5),
    ("autoloop", 7),
    ("autoloopoff", 3),
];

fn random_show(rng: &mut Rng) -> Show {
    let (delay_type, duration_unit) = *rng.pick(UNITS);
    let mut generator = Generator {
        rng,
        delay_type: delay_type.to_string(),
        duration_unit: duration_unit.to_string(),
        serial: 0,
        ids: Vec::new(),
        gateways: 0,
    };
    let top = generator.rng.range(1, 5);
    let mut rows = generator.rows(top, 0);
    generator.add_gateways(&mut rows);
    let ids = generator.ids.clone();
    let rng = generator.rng;

    let end = rng.range(16, 32) * 1_000;
    let top_ids: Vec<u32> = rows.iter().map(|row| row.id).collect();
    let mut steps = vec![Step {
        at: rng.range(0, 400),
        action: "play",
        row: *rng.pick(&top_ids),
    }];
    let total: u64 = ACTIONS.iter().map(|(_, weight)| weight).sum();
    for _ in 0..rng.range(0, 8) {
        let at = match rng.range(0, 9) {
            // The same moment as an earlier step.
            0 => steps[rng.range(0, steps.len() as u64 - 1) as usize].at,
            // Just after one: within a frame or two.
            1 | 2 => steps[rng.range(0, steps.len() as u64 - 1) as usize].at + rng.range(1, 80),
            _ => rng.range(1, end - 3_000),
        };
        let mut pick = rng.range(0, total - 1);
        let action = ACTIONS
            .iter()
            .find(|(_, weight)| {
                if pick < *weight {
                    true
                } else {
                    pick -= weight;
                    false
                }
            })
            .map(|(action, _)| *action)
            .unwrap();
        steps.push(Step {
            at,
            action,
            row: *rng.pick(&ids),
        });
    }
    steps.sort_by_key(|step| step.at);
    Show {
        delay_type: delay_type.to_string(),
        duration_unit: duration_unit.to_string(),
        rows,
        steps,
        end,
    }
}

fn random_shows(seed: u64, count: usize) -> Vec<Show> {
    let mut rng = Rng(seed);
    (0..count).map(|_| random_show(&mut rng)).collect()
}

// ---------------------------------------------------------------------------
// Shrinking
// ---------------------------------------------------------------------------

/// Every row's id in the show, depth first.
fn ids(rows: &[Row], into: &mut Vec<u32>) {
    for row in rows {
        into.push(row.id);
        if let Some(children) = &row.children {
            ids(children, into);
        }
    }
}

fn remove_row(rows: &mut Vec<Row>, id: u32) -> bool {
    if let Some(at) = rows.iter().position(|row| row.id == id) {
        rows.remove(at);
        return true;
    }
    rows.iter_mut()
        .filter_map(|row| row.children.as_mut())
        .any(|children| remove_row(children, id))
}

/// Replaces group `id` by its children, in its place.
fn ungroup(rows: &mut Vec<Row>, id: u32) -> bool {
    if let Some(at) = rows.iter().position(|row| row.id == id) {
        let Some(children) = rows[at].children.clone() else {
            return false;
        };
        rows.splice(at..=at, children);
        return true;
    }
    rows.iter_mut()
        .filter_map(|row| row.children.as_mut())
        .any(|children| ungroup(children, id))
}

fn row_mut(rows: &mut [Row], id: u32) -> Option<&mut Row> {
    for row in rows {
        if row.id == id {
            return Some(row);
        }
        if let Some(children) = row.children.as_mut() {
            if let Some(found) = row_mut(children, id) {
                return Some(found);
            }
        }
    }
    None
}

/// The simpler values a field may take, tried in turn.
const SIMPLER: &[(&str, &str)] = &[
    ("delay", "0"),
    ("duration", "0"),
    ("autoplay", "false"),
    ("loop", "false"),
    ("transform", ""),
    ("transition", "CUT"),
    ("transitionDuration", "0"),
    ("triggeronnext", "false"),
    ("freezeonload", "false"),
    ("defer", "false"),
];

/// The shows one simplification away from `show`, simplest first.
fn simpler(show: &Show) -> Vec<Show> {
    let mut out = Vec::new();
    let mut all = Vec::new();
    ids(&show.rows, &mut all);
    // A shorter case.
    let last = show.steps.iter().map(|step| step.at).max().unwrap_or(0);
    for end in [last + 1_000, last + 4_000, show.end / 2] {
        if end < show.end && end > last {
            let mut shorter = show.clone();
            shorter.end = end;
            out.push(shorter);
        }
    }
    // Fewer rows (a group with all it holds), then flatter groups.
    for &id in &all {
        let mut fewer = show.clone();
        if remove_row(&mut fewer.rows, id) {
            fewer.steps.retain(|step| step.row != id);
            if fewer.row_count() > 0 {
                out.push(fewer);
            }
        }
    }
    for &id in &all {
        let mut flatter = show.clone();
        if ungroup(&mut flatter.rows, id) {
            flatter.steps.retain(|step| step.row != id);
            out.push(flatter);
        }
    }
    // Fewer steps.
    for i in 0..show.steps.len() {
        let mut fewer = show.clone();
        fewer.steps.remove(i);
        out.push(fewer);
    }
    // Earlier steps: rounded down to the frame, then to the second.
    for i in 0..show.steps.len() {
        for round in [40, 1_000] {
            let at = show.steps[i].at / round * round;
            if at != show.steps[i].at {
                let mut earlier = show.clone();
                earlier.steps[i].at = at;
                out.push(earlier);
                break;
            }
        }
    }
    // Plainer rows.
    for &id in &all {
        for (tag, value) in SIMPLER {
            let mut plainer = show.clone();
            let row = row_mut(&mut plainer.rows, id).unwrap();
            if row.field(tag).is_some_and(|current| current != *value) {
                row.set(tag, value);
                out.push(plainer);
            }
        }
    }
    out
}

/// Whether each show still differs from the original (not merely parts on
/// a report of an earlier run). A try the oracle hangs or fails on does not
/// count: taking a row away can make a show the original cannot finish.
fn differs(oracle: &std::path::Path, shows: &[Show]) -> Vec<bool> {
    let cases: Vec<Case> = shows
        .iter()
        .enumerate()
        .map(|(i, show)| show.case(format!("shrink-{i}")))
        .collect();
    try_run_oracle(oracle, &cases)
        .into_iter()
        .zip(&cases)
        .map(|(transcript, case)| {
            let Ok(transcript) = transcript else {
                return false;
            };
            parse_transcripts(&transcript)
                .get(&case.name)
                .is_some_and(|transcript| {
                    matches!(compare(case, transcript), Some(Parted::Differs(_)))
                })
        })
        .collect()
}

/// Shrinks a show that differs from the original: takes the first simpler
/// show that still differs, again and again, until none does or `budget`
/// oracle runs are spent. Tries four at a time (the oracle's parallelism).
fn shrink(oracle: &std::path::Path, mut show: Show, budget: usize) -> (Show, usize) {
    let mut runs = 0;
    'outer: while runs < budget {
        let candidates = simpler(&show);
        for chunk in candidates.chunks(4) {
            if runs >= budget {
                break 'outer;
            }
            runs += chunk.len();
            if let Some(i) = differs(oracle, chunk).iter().position(|&d| d) {
                show = chunk[i].clone();
                continue 'outer;
            }
        }
        break;
    }
    (show, runs)
}

// ---------------------------------------------------------------------------
// The tests
// ---------------------------------------------------------------------------

/// The golden shows: this many, from this seed.
const GOLDEN_SEED: u64 = 348;
const GOLDEN_CASES: usize = 40;

fn golden_cases() -> Vec<Case> {
    random_shows(GOLDEN_SEED, GOLDEN_CASES)
        .iter()
        .enumerate()
        .map(|(i, show)| show.case(format!("show-{i}")))
        .collect()
}

#[test]
fn golden_shows_match_the_original() {
    let cases = parse_cases(&std::fs::read_to_string(golden("shows.cases")).unwrap());
    let transcripts =
        parse_transcripts(&std::fs::read_to_string(golden("shows.transcript")).unwrap());
    assert_eq!(cases.len(), GOLDEN_CASES);
    check_all(&cases, &transcripts, None);
}

#[test]
fn the_golden_shows_are_the_generator_s() {
    let mut text = String::new();
    for case in golden_cases() {
        case.write(&mut text);
    }
    assert_eq!(
        text,
        std::fs::read_to_string(golden("shows.cases")).unwrap(),
        "the show generator changed: run oracle/autoplay/build.sh"
    );
}

#[test]
fn shrinking_keeps_steps_on_their_rows() {
    // Taking rows away renumbers the paths; the steps follow their rows.
    let show = random_shows(7, 1).remove(0);
    let before = show.case("before".into());
    for simpler in simpler(&show) {
        let case = simpler.case("after".into());
        for (_, _, path) in &case.steps {
            let mut rundown = CommandRundown::new(TriggerBanks::default());
            rundown.open_xml(&case.xml).expect("the shrunk show opens");
            assert!(
                find_row(&rundown, path).is_some(),
                "{path} not in {}",
                case.xml
            );
        }
    }
    assert!(!before.steps.is_empty());
}

fn env_number(name: &str, default: usize) -> usize {
    std::env::var(name)
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(default)
}

#[test]
fn random_shows_match_the_oracle() {
    let Some(oracle) = oracle() else {
        eprintln!("AUTOPLAY_ORACLE not set: no random shows (see oracle/autoplay/README.md)");
        return;
    };
    let count = env_number("SHOW_CASES", 30);
    let seed = std::env::var("DIFF_SEED")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or_else(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos() as u64
        });
    eprintln!("DIFF_SEED={seed}");
    let shows = random_shows(seed, count);
    let cases: Vec<Case> = shows
        .iter()
        .enumerate()
        .map(|(i, show)| show.case(format!("show-{i}")))
        .collect();
    let transcripts = parse_transcripts(&run_oracle(&oracle, &cases));

    let mut failures = Vec::new();
    let mut earlier_run = 0;
    for (show, case) in shows.iter().zip(&cases) {
        match compare(case, &transcripts[&case.name]) {
            Some(Parted::Differs(report)) => failures.push((show, report)),
            Some(Parted::EarlierRun) => earlier_run += 1,
            None => {}
        }
    }
    eprintln!(
        "{} shows, {} differ, {earlier_run} part on a report of an earlier run (issue #194)",
        cases.len(),
        failures.len()
    );
    assert!(
        cases.len() < 20 || earlier_run * 5 <= cases.len(),
        "{earlier_run} of {} shows parted on a report of an earlier run",
        cases.len()
    );
    if failures.is_empty() {
        return;
    }

    let shrink_count = env_number("SHOW_SHRINK", 3);
    let budget = env_number("SHOW_SHRINK_RUNS", 400);
    let mut shrunk_cases = String::new();
    let mut reports = Vec::new();
    for (i, (show, report)) in failures.iter().enumerate() {
        if i >= shrink_count {
            reports.push(report.clone());
            continue;
        }
        let (small, runs) = shrink(&oracle, (*show).clone(), budget);
        let case = small.case(format!("shrunk-{i}"));
        let ran = try_run_oracle(&oracle, std::slice::from_ref(&case)).remove(0);
        let small_report = match ran.map(|text| parse_transcripts(&text)) {
            Ok(transcripts) => match transcripts
                .get(&case.name)
                .and_then(|transcript| compare(&case, transcript))
            {
                Some(Parted::Differs(report)) => report,
                _ => "(the shrunk case no longer differs: shrinking was flaky)".to_string(),
            },
            Err(error) => format!("({error})"),
        };
        case.write(&mut shrunk_cases);
        reports.push(format!(
            "shrunk in {runs} oracle runs to {} rows and {} steps:\n{small_report}\nfrom:\n{report}",
            small.row_count(),
            small.steps.len()
        ));
    }
    if let Some(file) = std::env::var_os("SHOW_FAILURES") {
        std::fs::write(file, &shrunk_cases).unwrap();
    }
    panic!(
        "{} of {} shows differ from the original (DIFF_SEED={seed}); replay a shrunk one \
         with AUTOPLAY_CASES=<file> and the random_timelines_match_the_oracle test:\n\n{}",
        failures.len(),
        cases.len(),
        reports.join("\n")
    );
}

/// Writes the golden shows and the oracle's transcript of them.
#[test]
#[ignore = "rewrites the golden files; run by oracle/autoplay/build.sh"]
fn regenerate_golden_shows() {
    let oracle = oracle().expect("AUTOPLAY_ORACLE names the compiled oracle");
    let cases = golden_cases();
    let mut text = String::new();
    for case in &cases {
        case.write(&mut text);
    }
    let transcript = run_oracle(&oracle, &cases);
    std::fs::write(golden("shows.cases"), text).unwrap();
    std::fs::write(golden("shows.transcript"), transcript).unwrap();
}

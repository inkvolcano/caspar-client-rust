//! Keeps an item's embedded transforms inside the item.
//!
//! The mixer's settings belong to a layer of the server, not to what plays on
//! it. Left alone, they stay behind for whatever plays there next, and they
//! change the outgoing picture as soon as they are sent, while the new clip
//! still needs a frame or two to appear. [`Takes`] sits between the items and
//! one server's connection and sees to three things (known issue 118; the C++
//! client's twin is `src/Caspar/LayerTakes.h`):
//!
//! * Every item starts on a clean layer: `MIXER c-l CLEAR` goes out ahead of
//!   its content. That takes away what the item before it left and what mixer
//!   rows set: a mixer row works on what is on air when it is played (nick,
//!   2026-12-22).
//! * When the settings change under a picture that is on air, the new content
//!   is loaded behind it first and taken a moment later, together with its
//!   settings.
//! * An AutoPlay item waits behind a running clip (`LOADBG ... AUTO`). Its
//!   settings wait with it until the clip runs out.
//!
//! Settings and `PLAY` are separate commands, and a frame drawn between them
//! shows the outgoing picture with the incoming settings. The server sends its
//! OSC report just before it draws the next frame, so what waits goes out as
//! soon as a report arrives ([`Takes::report`]): it then has nearly a whole
//! frame to itself. The report also names what is loaded behind each layer,
//! which tells when a clip has been opened. Without reports (OSC monitoring is
//! off, or blocked on the way) the times below are all there is.
//!
//! `BEGIN` ... `COMMIT` is no way out: up to 2.5.0 the server drops some short
//! batches and still answers 202 to every command in them.
//!
//! What it cannot do: during a MIX, PUSH, SLIDE or WIPE the server draws the
//! outgoing and the incoming picture as one layer, with one set of settings.

use std::collections::BTreeMap;

use caspar_amcp::commands as amcp;

/// How long content is loaded behind the picture on air before it is taken
/// when no reports arrive. The server needs one or two frames to open a clip
/// or a page, and most of one for a still or a colour, which is enough to tear
/// them from their settings.
pub const PRELOAD_MS: u64 = 100;

/// How long a clip takes to decode its first frame once a report shows it.
pub const CLIP_READY_MS: u64 = 40;

/// The longest wait for content that the reports do not show as loaded.
pub const LOADING_MS: u64 = 1000;

/// No report for this long: they have stopped.
const REPORT_MS: u64 = 100;

/// How long the item behind a clip waits for a report once it is due. Less
/// than [`END_LEAD_MS`], so that it is still ahead of the server's own AUTO.
const REPORT_AT_END_MS: u64 = 40;

/// How long before the end of a clip the item waiting behind it is taken, so
/// that the client is there before the server's own AUTO, which would show the
/// new clip with the old settings. About two frames.
pub const END_LEAD_MS: u64 = 60;

/// A clip whose time has not moved for this long is paused, or it has ended
/// when less than [`ENDED_MS`] of it is left.
const STILL_MS: u64 = 150;

/// A clip that ended holds its last frame, a frame or two short of its length.
const ENDED_MS: u64 = 100;

/// Reports of the same run differ by less than this.
const SAME_RUN_MS: u64 = 500;

/// What an item sends to one server when it is played.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Take {
    /// Channel on the server.
    pub channel: i32,
    /// Video layer on the channel.
    pub videolayer: i32,
    /// The mixer commands that go ahead of the content.
    pub before: Vec<String>,
    /// The content: `PLAY`, `LOADBG ... AUTO` or a `CG` command.
    pub content: String,
    /// The entrance animation, which goes after it.
    pub after: Vec<String>,
}

impl Take {
    /// An item with no transforms of its own.
    pub fn plain(channel: i32, videolayer: i32, content: String) -> Self {
        Take {
            channel,
            videolayer,
            before: Vec::new(),
            content,
            after: Vec::new(),
        }
    }

    /// Every command in the order the item sends them.
    pub fn lines(&self) -> impl Iterator<Item = &String> {
        self.before
            .iter()
            .chain(std::iter::once(&self.content))
            .chain(&self.after)
    }
}

/// When the clip on a layer runs out, as far as the server's reports tell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Clip {
    /// `None` while it loops or is paused.
    ends_at: Option<u64>,
    remaining_ms: u64,
    moved_at: u64,
}

/// Commands that wait for their moment.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Held {
    lines: Vec<String>,
    /// The mixer settings the layer has once they are sent, `None` when a
    /// mixer row's are among them.
    settings: Option<Vec<String>>,
    /// `None` until it is known when the clip in front ends.
    due: Option<u64>,
    /// When `due` was set.
    armed_at: u64,
    /// Waits for the end of the clip in front.
    behind_clip: bool,
    /// The reports tell when the content has been loaded.
    watched: bool,
    loaded_at: Option<u64>,
}

#[derive(Debug, Clone, Default)]
struct Layer {
    /// The mixer settings the last item set, `None` when something else has
    /// changed them since (or nothing is known).
    settings: Option<Vec<String>>,
    /// Whether an item is on air.
    on_air: bool,
    clip: Option<Clip>,
    held: Option<Held>,
    /// The producer behind the picture on air and when, by the last report.
    behind: String,
    reported_at: Option<u64>,
}

impl Layer {
    /// When what waits goes out even without a report.
    fn deadline(&self) -> Option<u64> {
        let held = self.held.as_ref()?;
        let due = held.due?;
        let Some(reported_at) = self.reported_at else {
            return Some(due);
        };
        let longest = if held.behind_clip {
            REPORT_AT_END_MS
        } else {
            LOADING_MS - PRELOAD_MS
        };
        Some((reported_at + REPORT_MS).clamp(due, due + longest))
    }

    /// The server is about to draw the next frame and has `producer` behind
    /// the picture. Returns whether what waits goes out now.
    fn report(&mut self, producer: &str, now_ms: u64) -> bool {
        if self.behind != producer {
            self.behind = producer.to_string();
        }
        self.reported_at = Some(now_ms);
        let Some(held) = &mut self.held else {
            return false;
        };
        let Some(due) = held.due else {
            return false;
        };
        if !held.watched {
            return due <= now_ms;
        }
        if !producer.is_empty() && held.loaded_at.is_none() {
            held.loaded_at = Some(now_ms);
        }
        held.loaded_at
            .is_some_and(|at| now_ms.saturating_sub(at) >= ready_after(producer))
    }

    /// What waited is sent now.
    fn release(&mut self) -> Vec<String> {
        let Some(held) = self.held.take() else {
            return Vec::new();
        };
        self.settings = held.settings;
        self.on_air = true;
        self.clip = None;
        held.lines
    }
}

/// How long after a report first shows it the content has a picture. A still
/// and a colour have one from the start; for a page, a route or an input
/// nothing tells.
fn ready_after(producer: &str) -> u64 {
    match producer {
        "image" | "color" => 0,
        "ffmpeg" => CLIP_READY_MS,
        _ => PRELOAD_MS,
    }
}

/// The layers of one server, see the module documentation. Every command for
/// the server goes through [`Takes::play`] or [`Takes::pass`].
#[derive(Debug, Clone, Default)]
pub struct Takes {
    layers: BTreeMap<(i32, i32), Layer>,
}

impl Takes {
    /// Plays an item: returns what to send now and keeps the rest for
    /// [`Takes::poll`].
    pub fn play(&mut self, take: &Take, now_ms: u64) -> Vec<String> {
        let (channel, videolayer) = (take.channel, take.videolayer);
        let layer = self.layers.entry((channel, videolayer)).or_default();
        layer.held = None;

        let block = take.before.iter().any(|line| line.ends_with(" DEFER"));
        let mut before = Vec::new();
        // A block sets every property it knows. Only mixer rows can have set
        // others (the chroma key), and they are gone with CLEAR.
        if !block || layer.settings.is_none() {
            before.push(amcp::clear_mixer_videolayer(channel, videolayer));
        }
        before.extend(take.before.iter().cloned());

        // An entrance leaves its property at its end value.
        let changes = !take.after.is_empty() || layer.settings.as_ref() != Some(&take.before);
        let mut settings = take.before.clone();
        settings.extend(take.after.iter().cloned());

        if take.content.trim_end().ends_with(" AUTO") {
            let waits = layer
                .clip
                .is_some_and(|clip| clip.ends_at.is_none_or(|at| at > now_ms));
            if waits && layer.on_air {
                if !changes {
                    return vec![take.content.clone()];
                }
                let mut lines = before;
                lines.push(amcp::play(channel, videolayer));
                lines.extend(take.after.iter().cloned());
                layer.held = Some(Held {
                    lines,
                    settings: Some(settings),
                    due: layer
                        .clip
                        .and_then(|clip| clip.ends_at)
                        .map(|at| at.saturating_sub(END_LEAD_MS).max(now_ms)),
                    armed_at: now_ms,
                    behind_clip: true,
                    watched: false,
                    loaded_at: None,
                });
                return vec![take.content.clone()];
            }
        } else if changes && layer.on_air {
            let address = format!("PLAY {channel}-{videolayer} ");
            if let Some(content) = take.content.strip_prefix(&address) {
                let mut lines = before;
                lines.push(amcp::play(channel, videolayer));
                lines.extend(take.after.iter().cloned());
                layer.held = Some(Held {
                    lines,
                    settings: Some(settings),
                    due: Some(now_ms + PRELOAD_MS),
                    armed_at: now_ms,
                    behind_clip: false,
                    // What is behind already would pass for the new content.
                    watched: layer.behind.is_empty(),
                    loaded_at: None,
                });
                return vec![format!("LOADBG {channel}-{videolayer} {content}")];
            }
        }

        let mut out = before;
        out.push(take.content.clone());
        out.extend(take.after.iter().cloned());
        layer.settings = Some(settings);
        layer.on_air = true;
        layer.clip = None;
        out
    }

    /// Any other command for the server: returns what to send now, which is
    /// the command itself with what has to go ahead of it, or nothing when it
    /// waits for the item it belongs to.
    pub fn pass(&mut self, line: &str) -> Vec<String> {
        let mut words = line.split_whitespace();
        let verb = words.next().unwrap_or_default().to_ascii_uppercase();
        let address = words.next().unwrap_or_default();
        let what = words.next().unwrap_or_default().to_ascii_uppercase();
        let (channel, videolayer) = match address.split_once('-') {
            Some((channel, videolayer)) => (channel.parse(), videolayer.parse().ok()),
            None => (address.parse(), None),
        };
        let Ok(channel): Result<i32, _> = channel else {
            return vec![line.to_string()];
        };
        let mut out = Vec::new();
        for (_, layer) in self.layers.iter_mut().filter(|((c, l), _)| {
            *c == channel && videolayer.is_none_or(|videolayer: i32| videolayer == *l)
        }) {
            let on_layer = videolayer.is_some();
            match verb.as_str() {
                "MIXER" => {
                    let sets = !matches!(what.as_str(), "COMMIT" | "MASTERVOLUME");
                    match &mut layer.held {
                        // A mixer row played with the item, just after it.
                        Some(held) if !held.behind_clip && sets && on_layer => {
                            held.lines.push(line.to_string());
                            held.settings = None;
                            return out;
                        }
                        _ => {}
                    }
                    if sets {
                        layer.settings = None;
                    }
                    // The rows that wait may be deferred.
                    if what == "COMMIT" {
                        let rows = layer.held.as_mut().filter(|held| held.settings.is_none());
                        if let Some(held) = rows {
                            held.lines.push(line.to_string());
                        }
                    }
                }
                "CLEAR" => {
                    layer.held = None;
                    layer.on_air = false;
                    layer.clip = None;
                }
                "STOP" | "PLAY" | "LOAD" | "LOADBG" if on_layer => {
                    // What waited comes first: a STOP brings on the item
                    // that is loaded with AUTO, and a load replaces it.
                    if let Some(held) = layer.held.take() {
                        if !(held.behind_clip && verb.starts_with("LOAD")) {
                            layer.settings = held.settings;
                            out.extend(held.lines);
                        }
                    }
                    if verb != "LOADBG" {
                        layer.on_air = verb != "STOP";
                        layer.clip = None;
                    }
                }
                "PAUSE" if on_layer => {
                    if let Some(clip) = &mut layer.clip {
                        clip.ends_at = None;
                    }
                    if let Some(held) = layer.held.as_mut().filter(|held| held.behind_clip) {
                        held.due = None;
                    }
                }
                _ => {}
            }
        }
        out.push(line.to_string());
        out
    }

    /// The server says how much of the clip on a layer is left; `looping`
    /// when it starts again at its end.
    pub fn clip(
        &mut self,
        channel: i32,
        videolayer: i32,
        remaining_ms: u64,
        looping: bool,
        now_ms: u64,
    ) {
        let Some(layer) = self.layers.get_mut(&(channel, videolayer)) else {
            return;
        };
        let last = layer.clip;
        let moved = last.is_none_or(|last| last.remaining_ms != remaining_ms);
        let moved_at = match last {
            Some(last) if !moved => last.moved_at,
            _ => now_ms,
        };
        let stands = now_ms.saturating_sub(moved_at) >= STILL_MS;
        let ends_at = if looping || (stands && remaining_ms > ENDED_MS) {
            None
        } else if moved {
            // Reports come late, never early: the earliest end is the truest.
            let at = now_ms + remaining_ms;
            match last.and_then(|last| last.ends_at) {
                Some(before) if before.abs_diff(at) < SAME_RUN_MS => Some(before.min(at)),
                _ => Some(at),
            }
        } else {
            last.and_then(|last| last.ends_at).or(Some(now_ms))
        };
        layer.clip = Some(Clip {
            ends_at,
            remaining_ms,
            moved_at,
        });
        if let Some(held) = layer.held.as_mut().filter(|held| held.behind_clip) {
            held.due = ends_at.map(|at| at.saturating_sub(END_LEAD_MS).max(now_ms));
            held.armed_at = now_ms;
        }
    }

    /// When [`Takes::poll`] has something to send.
    pub fn next_deadline(&self) -> Option<u64> {
        self.layers.values().filter_map(Layer::deadline).min()
    }

    /// What is due by `now_ms` and was set to be before `armed_before`, layer
    /// by layer. What becomes due at once goes behind the timers that are due
    /// in the same millisecond, as a `QTimer` started now does.
    pub fn poll(&mut self, now_ms: u64, armed_before: u64) -> Vec<String> {
        let mut out = Vec::new();
        for layer in self.layers.values_mut() {
            let armed = layer
                .held
                .as_ref()
                .is_some_and(|held| held.armed_at < armed_before);
            if armed && layer.deadline().is_some_and(|due| due <= now_ms) {
                out.extend(layer.release());
            }
        }
        out
    }

    /// The server is about to draw the next frame of a channel. `behind` has
    /// the producer that is loaded behind each layer, empty where there is
    /// none. Returns what to send now.
    pub fn report(
        &mut self,
        channel: i32,
        behind: &BTreeMap<i32, String>,
        now_ms: u64,
    ) -> Vec<String> {
        let mut out = Vec::new();
        for (videolayer, producer) in behind {
            let Some(layer) = self.layers.get_mut(&(channel, *videolayer)) else {
                continue;
            };
            if layer.report(producer, now_ms) {
                out.extend(layer.release());
            }
        }
        out
    }
}

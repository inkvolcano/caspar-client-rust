//! The large-show stress scenario (work item 149): bigger than anything in
//! the C++ client's `PERFORMANCE.md`, to see what degrades first in the
//! window.
//!
//! * [`TABS`] open rundowns of [`ITEMS_PER_TAB`] items each, with
//!   [`CLONES_PER_TAB`] linked clones and groups nested [`GROUP_DEPTH`] deep;
//! * [`LIBRARY_CLIPS`] clips in the Library, spread over [`SERVERS`] servers;
//! * every server sending OSC at full rate ([`OSC_RATE_HZ`] bundles a second,
//!   [`OSC_CHANNELS`] channels with [`OSC_LAYERS`] playing layers each).
//!
//! As in the rest of this crate nothing is random: the same show is built
//! every time, so runs compare.

use crate::Lcg;

/// Open rundown tabs.
pub const TABS: usize = 10;
/// Items in each tab, groups not counted.
pub const ITEMS_PER_TAB: usize = 2_000;
/// Clips in the Library, all servers together.
pub const LIBRARY_CLIPS: usize = 50_000;
/// Servers, each connected and sending OSC.
pub const SERVERS: usize = 8;
/// Linked clones in each tab: rows that share a clone group with at least one
/// other row.
pub const CLONES_PER_TAB: usize = 100;
/// Rows in one clone group.
pub const CLONE_GROUP_SIZE: usize = 5;
/// The deepest item in each tab: in a group in a group. That is as deep as
/// the original reads a rundown file (`RundownTreeBaseWidget::readRundown`
/// handles "inner groups (depth 2)" and no deeper).
pub const GROUP_DEPTH: usize = 2;
/// Rows of each block of 20 that sit in the block's inner group.
pub const INNER_GROUP_ITEMS: usize = 5;
/// OSC bundles a second from each server: one per frame at 50p.
pub const OSC_RATE_HZ: u32 = 50;
/// Channels per server in the OSC stream.
pub const OSC_CHANNELS: i32 = 4;
/// Playing layers per channel in the OSC stream.
pub const OSC_LAYERS: i32 = 4;
/// Audio channels in each `mixer/audio/volume` message.
pub const OSC_AUDIO_CHANNELS: usize = 16;

/// One row of a stress rundown, in tree order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// 0 for a top-level row.
    pub depth: usize,
    /// `GROUP` for a group; its children follow it one level deeper.
    pub kind: &'static str,
    /// What the row shows.
    pub label: String,
    /// The clip, template or still the row plays (empty for a group).
    pub name: String,
    /// Server name, `Server 1` to `Server 8`.
    pub device: String,
    /// The channel it plays on.
    pub channel: i32,
    /// The video layer it plays on.
    pub videolayer: i32,
    /// Milliseconds.
    pub duration: i32,
    /// The clone group, empty when the row is not a linked clone.
    pub clone_group: String,
}

impl Row {
    /// Whether the row is a group.
    pub fn is_group(&self) -> bool {
        self.kind == "GROUP"
    }
}

/// The server names the scenario uses, `Server 1` to `Server N`.
pub fn server_name(server: usize) -> String {
    format!("Server {}", server + 1)
}

/// The loopback address server `server` (0-based) listens and sends OSC on:
/// `127.0.0.(server + 2)`, so that each server is told apart by its address,
/// as on a real network.
pub fn server_address(server: usize) -> String {
    format!("127.0.0.{}", server + 2)
}

/// The rows of tab `tab`: [`ITEMS_PER_TAB`] playable items in blocks of 20
/// under a group, the first [`INNER_GROUP_ITEMS`] of each block in an inner
/// group (so items sit [`GROUP_DEPTH`] deep), and [`CLONES_PER_TAB`] of the
/// items in clone groups of [`CLONE_GROUP_SIZE`] spread through the tab.
/// Clone group ids are shared across tabs (`clone-<n>`), as linked clones
/// copied from tab to tab are.
pub fn rundown_rows(tab: usize) -> Vec<Row> {
    let mut rng = Lcg::new(0x5_7E55 + tab as u64);
    let mut rows = Vec::with_capacity(ITEMS_PER_TAB + ITEMS_PER_TAB / 10);
    let clone_every = ITEMS_PER_TAB / CLONES_PER_TAB;
    let mut clones = 0;
    let mut item = 0;
    let mut block = 0;
    while item < ITEMS_PER_TAB {
        rows.push(group_row(0, format!("BLOCK {block}")));
        for in_block in 0..20 {
            if item == ITEMS_PER_TAB {
                break;
            }
            if in_block == 0 {
                rows.push(group_row(1, format!("INNER {block}")));
            }
            let depth = if in_block < INNER_GROUP_ITEMS { 2 } else { 1 };
            let clone_group = if item.is_multiple_of(clone_every) && clones < CLONES_PER_TAB {
                clones += 1;
                format!("clone-{}", (clones - 1) / CLONE_GROUP_SIZE)
            } else {
                String::new()
            };
            rows.push(item_row(&mut rng, tab, item, depth, clone_group));
            item += 1;
        }
        block += 1;
    }
    rows
}

/// Tab `tab` as a rundown file the original opens (File > Open), with the
/// fields every item type reads and `<clonegroupid>` on the linked clones.
pub fn rundown_xml(tab: usize) -> String {
    let rows = rundown_rows(tab);
    let mut xml = String::from("<?xml version=\"1.0\"?>\n<items>\n");
    let mut open: Vec<usize> = Vec::new();
    for row in &rows {
        while open.last().is_some_and(|&d| d >= row.depth) {
            open.pop();
            xml.push_str(&format!(
                "{}</items>\n{}</item>\n",
                indent(open.len() * 2 + 2),
                indent(open.len() * 2 + 1)
            ));
        }
        let pad = indent(open.len() * 2 + 1);
        let field = indent(open.len() * 2 + 2);
        xml.push_str(&format!("{pad}<item>\n"));
        xml.push_str(&format!("{field}<type>{}</type>\n", row.kind));
        xml.push_str(&format!("{field}<devicename>{}</devicename>\n", row.device));
        xml.push_str(&format!("{field}<label>{}</label>\n", row.label));
        xml.push_str(&format!("{field}<name>{}</name>\n", row.name));
        xml.push_str(&format!("{field}<channel>{}</channel>\n", row.channel));
        xml.push_str(&format!(
            "{field}<videolayer>{}</videolayer>\n",
            row.videolayer
        ));
        xml.push_str(&format!(
            "{field}<delay>0</delay>\n{field}<duration>{}</duration>\n",
            row.duration
        ));
        xml.push_str(&format!("{field}<allowgpi>false</allowgpi>\n{field}<allowremotetriggering>false</allowremotetriggering>\n"));
        xml.push_str(&format!("{field}<remotetriggerid></remotetriggerid>\n{field}<storyid></storyid>\n{field}<notes></notes>\n"));
        if !row.clone_group.is_empty() {
            xml.push_str(&format!(
                "{field}<clonegroupid>{}</clonegroupid>\n",
                row.clone_group
            ));
        }
        if row.is_group() {
            xml.push_str(&format!(
                "{field}<expanded>true</expanded>\n{field}<items>\n"
            ));
            open.push(row.depth);
        } else {
            xml.push_str(&format!("{pad}</item>\n"));
        }
    }
    while !open.is_empty() {
        open.pop();
        xml.push_str(&format!(
            "{}</items>\n{}</item>\n",
            indent(open.len() * 2 + 2),
            indent(open.len() * 2 + 1)
        ));
    }
    xml.push_str("</items>\n");
    xml
}

fn indent(n: usize) -> String {
    "  ".repeat(n)
}

fn group_row(depth: usize, label: String) -> Row {
    Row {
        depth,
        kind: "GROUP",
        label,
        name: String::new(),
        device: String::new(),
        channel: 1,
        videolayer: 10,
        duration: 0,
        clone_group: String::new(),
    }
}

fn item_row(rng: &mut Lcg, tab: usize, item: usize, depth: usize, clone_group: String) -> Row {
    let kind = match rng.below(10) {
        0..=5 => "MOVIE",
        6..=8 => "TEMPLATE",
        _ => "STILL",
    };
    let word = crate::WORDS[rng.below(crate::WORDS.len() as u32) as usize];
    Row {
        depth,
        kind,
        label: format!("{word} {tab}.{item:04}"),
        name: format!("SHOW/{word} {item:05}"),
        device: server_name(rng.below(SERVERS as u32) as usize),
        channel: 1 + rng.below(OSC_CHANNELS as u32) as i32,
        videolayer: 10 * (1 + rng.below(OSC_LAYERS as u32) as i32),
        duration: (rng.below(9_000) * 40) as i32,
        clone_group,
    }
}

/// The `CLS` reply of server `server` (0-based): its share of
/// [`LIBRARY_CLIPS`], named so that every server's clips differ.
pub fn cls_reply(server: usize) -> Vec<u8> {
    let count = LIBRARY_CLIPS / SERVERS;
    let mut reply = String::from("200 CLS OK\r\n");
    for line in crate::cls_lines(count) {
        // `"SHOW/OPENER 00012"  MOVIE ...` -> `"S3/SHOW/OPENER 00012"  ...`
        reply.push_str(&format!("\"S{}/{}", server + 1, &line[1..]));
        reply.push_str("\r\n");
    }
    reply.push_str("\r\n");
    reply.into_bytes()
}

fn osc_string(out: &mut Vec<u8>, s: &str) {
    out.extend_from_slice(s.as_bytes());
    out.push(0);
    while !out.len().is_multiple_of(4) {
        out.push(0);
    }
}

/// An OSC argument.
pub enum Arg<'a> {
    /// `i`: a 32-bit integer.
    I(i32),
    /// `f`: a 32-bit float.
    F(f32),
    /// `s`: a string.
    S(&'a str),
    /// `T` or `F`: a boolean, no data.
    B(bool),
}

/// One OSC message.
pub fn osc_message(address: &str, args: &[Arg<'_>]) -> Vec<u8> {
    let mut out = Vec::with_capacity(64);
    osc_string(&mut out, address);
    let mut tags = String::from(",");
    for a in args {
        tags.push(match a {
            Arg::I(_) => 'i',
            Arg::F(_) => 'f',
            Arg::S(_) => 's',
            Arg::B(true) => 'T',
            Arg::B(false) => 'F',
        });
    }
    osc_string(&mut out, &tags);
    for a in args {
        match a {
            Arg::I(v) => out.extend_from_slice(&v.to_be_bytes()),
            Arg::F(v) => out.extend_from_slice(&v.to_be_bytes()),
            Arg::S(s) => osc_string(&mut out, s),
            Arg::B(_) => {}
        }
    }
    out
}

/// The bundles one server sends for one frame, one per channel, as CasparCG
/// 2.4 does: per playing layer the producer's file time, frame, name, path,
/// paused, loop and the layer's type and profiler, then the channel's
/// format, profiler and the audio volume of [`OSC_AUDIO_CHANNELS`] channels.
pub fn osc_frame(server: usize, frame: u32) -> Vec<Vec<u8>> {
    let mut bundles = Vec::with_capacity(OSC_CHANNELS as usize);
    for channel in 1..=OSC_CHANNELS {
        let mut messages: Vec<Vec<u8>> = Vec::new();
        for layer in 1..=OSC_LAYERS {
            let layer = layer * 10;
            let base = format!("/channel/{channel}/stage/layer/{layer}/foreground");
            let length = 30_000 + layer * 7;
            let at = (frame as i32 + layer * 13) % length;
            let name = format!("S{}/SHOW/OPENER {:05}", server + 1, layer);
            messages.push(osc_message(
                &format!("{base}/file/time"),
                &[Arg::F(at as f32 / 50.0), Arg::F(length as f32 / 50.0)],
            ));
            messages.push(osc_message(
                &format!("{base}/file/frame"),
                &[Arg::I(at), Arg::I(length)],
            ));
            messages.push(osc_message(&format!("{base}/file/name"), &[Arg::S(&name)]));
            messages.push(osc_message(&format!("{base}/file/path"), &[Arg::S(&name)]));
            messages.push(osc_message(&format!("{base}/paused"), &[Arg::B(false)]));
            messages.push(osc_message(&format!("{base}/loop"), &[Arg::B(false)]));
            messages.push(osc_message(
                &format!("/channel/{channel}/stage/layer/{layer}/type"),
                &[Arg::S("ffmpeg")],
            ));
            messages.push(osc_message(
                &format!("/channel/{channel}/stage/layer/{layer}/profiler/time"),
                &[Arg::F(0.004), Arg::F(0.02)],
            ));
        }
        messages.push(osc_message(
            &format!("/channel/{channel}/format"),
            &[Arg::S("1080p5000")],
        ));
        messages.push(osc_message(
            &format!("/channel/{channel}/profiler/time"),
            &[Arg::F(0.011), Arg::F(0.02)],
        ));
        let levels: Vec<Arg<'_>> = (0..OSC_AUDIO_CHANNELS)
            .map(|a| {
                let db = -40.0 + 2.0 * ((frame as usize + a) % 18) as f64;
                Arg::I(((i32::MAX as f64) * 10f64.powf(db / 20.0)) as i32)
            })
            .collect();
        messages.push(osc_message(
            &format!("/channel/{channel}/mixer/audio/volume"),
            &levels,
        ));
        let mut bundle = b"#bundle\0".to_vec();
        bundle.extend_from_slice(&1u64.to_be_bytes());
        for m in messages {
            bundle.extend_from_slice(&(m.len() as i32).to_be_bytes());
            bundle.extend_from_slice(&m);
        }
        bundles.push(bundle);
    }
    bundles
}

/// OSC messages a second from all servers together at full rate.
pub fn osc_messages_per_second() -> usize {
    SERVERS * OSC_RATE_HZ as usize * OSC_CHANNELS as usize * (OSC_LAYERS as usize * 8 + 3)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_show_is_as_big_as_it_says() {
        for tab in [0, TABS - 1] {
            let rows = rundown_rows(tab);
            let items = rows.iter().filter(|r| !r.is_group()).count();
            assert_eq!(items, ITEMS_PER_TAB);
            let clones = rows.iter().filter(|r| !r.clone_group.is_empty()).count();
            assert_eq!(clones, CLONES_PER_TAB);
            let deepest = rows.iter().map(|r| r.depth).max().unwrap();
            assert_eq!(deepest, GROUP_DEPTH);
            let xml = rundown_xml(tab);
            assert_eq!(xml.matches("<item>").count(), rows.len());
            assert_eq!(xml.matches("</item>").count(), rows.len());
            assert_eq!(xml.matches("<clonegroupid>").count(), CLONES_PER_TAB);
            // Every row's parent is the group just above it at depth - 1.
            for (i, row) in rows.iter().enumerate().filter(|(_, r)| r.depth > 0) {
                let parent = rows[..i]
                    .iter()
                    .rev()
                    .find(|r| r.depth < row.depth)
                    .unwrap();
                assert!(parent.is_group() && parent.depth == row.depth - 1);
            }
        }
        assert_eq!(rundown_rows(2), rundown_rows(2));
        let total: usize = (0..SERVERS)
            .map(|s| cls_reply(s).iter().filter(|&&b| b == b'\n').count() - 2)
            .sum();
        assert_eq!(total, LIBRARY_CLIPS);
        assert!(cls_reply(2).starts_with(b"200 CLS OK\r\n\"S3/"));
        let bundles = osc_frame(0, 7);
        assert_eq!(bundles.len(), OSC_CHANNELS as usize);
        assert!(bundles.iter().all(|b| b.starts_with(b"#bundle\0")));
        assert_eq!(osc_messages_per_second(), 8 * 50 * 4 * 35);
    }
}

//! The workloads `PERFORMANCE.md` of the C++ client measured, generated the
//! same way every time, so the Rust benches and the C++ timing oracle
//! (`oracle/perf/`) time exactly the same input.
//!
//! Nothing here is random: every value comes from a fixed 64-bit LCG, so a
//! fixture written by `perf-fixtures` on one machine is byte for byte the one
//! the benches build in memory on another.
#![deny(
    unsafe_code,
    unsafe_op_in_unsafe_fn,
    clippy::undocumented_unsafe_blocks
)]
#![deny(missing_docs)]

// The one place with unsafe code: see docs/unsafe.md.
#[allow(unsafe_code)]
pub mod counting_alloc;
pub mod stress;

/// Clips in the Library workloads (PERFORMANCE.md P4, P5: "10,000 clips").
pub const LIBRARY_CLIPS: usize = 10_000;

/// Lines in the AMCP reply workload (PERFORMANCE.md P20: "40,000 lines").
pub const AMCP_LINES: usize = 40_000;

/// The size of one socket read in the chunked AMCP workload. Qt's
/// `readAll` returns what the kernel has, which on a LAN is typically a
/// 64 KiB receive buffer's worth.
pub const SOCKET_READ: usize = 64 * 1024;

/// Knuth's MMIX LCG. Written out so the C++ side can do the same.
#[derive(Debug, Clone)]
pub struct Lcg(u64);

impl Lcg {
    /// A generator starting from `seed`.
    pub fn new(seed: u64) -> Self {
        Lcg(seed)
    }

    /// The next value: the high 32 bits of the next state.
    pub fn next_u32(&mut self) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as u32
    }

    /// A value in `0..n` (`next_u32() % n`).
    pub fn below(&mut self, n: u32) -> u32 {
        self.next_u32() % n
    }
}

const WORDS: &[&str] = &[
    "OPENER",
    "BUMPER",
    "LOWER THIRD",
    "STING",
    "LOOP",
    "BED",
    "PROMO",
    "IDENT",
    "PACKAGE",
    "VT",
    "Interview",
    "b-roll",
    "Café",
    "Übergang",
    "テロップ",
    "FINAL v2",
];

const FOLDERS: &[&str] = &["", "SHOW/", "SHOW/SEGMENT A/", "ARCHIVE/2025/", "SPONSOR/"];

const RATES: &[&str] = &["1/25", "1/50", "1001/30000", "1001/60000", "1/24"];

/// One `CLS` line per clip, in the order a server would list them (by name,
/// as the server's folder walk does), with every field the original parses:
/// stills have no frame count, one line in fifty is from an older server that
/// sends only name and type.
pub fn cls_lines(count: usize) -> Vec<String> {
    let mut rng = Lcg::new(0x00CA_5BA2);
    let mut lines = Vec::with_capacity(count);
    for i in 0..count {
        let folder = FOLDERS[rng.below(FOLDERS.len() as u32) as usize];
        let word = WORDS[rng.below(WORDS.len() as u32) as usize];
        let name = format!("{folder}{word} {i:05}");
        let kind = match rng.below(10) {
            0..=6 => "MOVIE",
            7 | 8 => "STILL",
            _ => "AUDIO",
        };
        let size = 1_000 + u64::from(rng.next_u32()) * 7;
        let stamp = format!(
            "20{:02}{:02}{:02}{:02}{:02}{:02}",
            15 + rng.below(12),
            1 + rng.below(12),
            1 + rng.below(28),
            rng.below(24),
            rng.below(60),
            rng.below(60)
        );
        let rate = RATES[rng.below(RATES.len() as u32) as usize];
        let frames = 1 + rng.below(90_000);
        let line = if i % 50 == 49 {
            format!("\"{name}\"  {kind}")
        } else if kind == "STILL" {
            format!("\"{name}\"  {kind}  {size} {stamp} 0 0/1")
        } else {
            format!("\"{name}\"  {kind}  {size} {stamp} {frames} {rate}")
        };
        lines.push(line);
    }
    lines
}

/// A complete `CLS` reply as the server sends it: header, one line per clip,
/// and the empty line that ends a 200 reply, every line ended by `\r\n`.
pub fn cls_reply(count: usize) -> Vec<u8> {
    let mut reply = String::from("200 CLS OK\r\n");
    for line in cls_lines(count) {
        reply.push_str(&line);
        reply.push_str("\r\n");
    }
    reply.push_str("\r\n");
    reply.into_bytes()
}

/// Timecodes as the Library stores them (`HH:MM:SS:FF`), for the sort's key
/// building (`MediaListing::msFromTimecode`).
pub fn library_timecodes(count: usize) -> Vec<String> {
    let mut rng = Lcg::new(0x7111_C0DE);
    (0..count)
        .map(|_| {
            format!(
                "{:02}:{:02}:{:02}:{:02}",
                rng.below(3),
                rng.below(60),
                rng.below(60),
                rng.below(25)
            )
        })
        .collect()
}

/// Items in the rundown workloads (item 37: "rundown with 2,000 items").
pub const RUNDOWN_ITEMS: usize = 2_000;

/// Reference pictures carried by the rundown workload: a rundown of lower
/// thirds, each with a 40 KB still, as UndoSnapshot.h describes.
pub const RUNDOWN_PICTURES: usize = 20;

/// A saved rundown of `items` rows in the client's XML: mostly movies, with
/// templates, stills and a group every 25 rows, `pictures` of the templates
/// carrying a base64 reference image, and a hard out at the end. Field names
/// and order follow the original's `MovieCommand::writeProperties` family.
pub fn rundown_xml(items: usize, pictures: usize) -> String {
    let mut rng = Lcg::new(0x00D0_0D1E);
    let mut xml = String::from("<?xml version=\"1.0\"?>\n<items>\n");
    let mut pictures_left = pictures;
    for i in 0..items {
        if i % 25 == 0 {
            xml.push_str(&format!(
                "  <item>\n    <type>GROUP</type>\n    <label>BLOCK {}</label>\n    <expanded>true</expanded>\n    <items>\n",
                i / 25
            ));
        }
        let word = WORDS[rng.below(WORDS.len() as u32) as usize];
        let channel = 1 + rng.below(4);
        let layer = 10 * (1 + rng.below(9));
        let (kind, extra) = match rng.below(10) {
            0..=5 => (
                "MOVIE",
                format!(
                    "      <transition>MIX</transition>\n      <transitionDuration>{}</transitionDuration>\n      <tween>Linear</tween>\n      <direction>RIGHT</direction>\n      <seek>0</seek>\n      <length>{}</length>\n      <loop>false</loop>\n      <freezeonload>false</freezeonload>\n      <triggeronnext>false</triggeronnext>\n      <autoplay>{}</autoplay>\n",
                    rng.below(25),
                    rng.below(90_000),
                    rng.below(2) == 1
                ),
            ),
            6..=8 => {
                let picture = if pictures_left > 0 && rng.below(4) == 0 {
                    pictures_left -= 1;
                    let mut p = String::from("data:image/jpeg;base64,");
                    for _ in 0..40_000 {
                        p.push(char::from(b'A' + rng.below(26) as u8));
                    }
                    format!("      <referenceimage>{p}</referenceimage>\n")
                } else {
                    String::new()
                };
                (
                    "TEMPLATE",
                    format!(
                        "      <flashlayer>1</flashlayer>\n      <invoke></invoke>\n      <usestoreddata>false</usestoreddata>\n      <useuppercasedata>false</useuppercasedata>\n      <triggeronnext>false</triggeronnext>\n      <sendasjson>true</sendasjson>\n      <templatedata>\n        <componentdata>\n          <id>f0</id>\n          <value>{word} &amp; guest {i}</value>\n        </componentdata>\n        <componentdata>\n          <id>f1</id>\n          <value>Caf\u{e9} \u{2014} {i}</value>\n        </componentdata>\n      </templatedata>\n{picture}"
                    ),
                )
            }
            _ => (
                "STILL",
                String::from("      <transition>CUT</transition>\n      <transitionDuration>1</transitionDuration>\n      <tween>Linear</tween>\n      <direction>RIGHT</direction>\n      <useauto>false</useauto>\n      <triggeronnext>false</triggeronnext>\n"),
            ),
        };
        xml.push_str(&format!(
            "      <item>\n      <type>{kind}</type>\n      <devicename>Server {}</devicename>\n      <label>{word} {i:04}</label>\n      <name>SHOW/{word} {i:04}</name>\n      <channel>{channel}</channel>\n      <videolayer>{layer}</videolayer>\n      <delay>{}</delay>\n      <duration>{}</duration>\n      <allowgpi>false</allowgpi>\n      <allowremotetriggering>false</allowremotetriggering>\n      <remotetriggerid></remotetriggerid>\n      <storyid></storyid>\n      <notes></notes>\n      <color>Transparent</color>\n{extra}      </item>\n",
            char::from(b'A' + rng.below(3) as u8),
            rng.below(5) * 40,
            rng.below(9_000),
        ));
        if i % 25 == 24 || i + 1 == items {
            xml.push_str("    </items>\n  </item>\n");
        }
    }
    xml.push_str("  <hardout>22:59:30</hardout>\n</items>\n");
    xml
}

/// A 1080p BGRA frame as an NDI receiver gets it (PERFORMANCE.md P11b).
pub fn frame_1080p() -> Vec<u8> {
    let mut rng = Lcg::new(0x00F1_A3E0);
    let mut frame = vec![0u8; 1920 * 1080 * 4];
    for (i, px) in frame.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = ((i % 1920) as u32, (i / 1920) as u32);
        px[0] = (x / 8) as u8;
        px[1] = (y / 5) as u8;
        px[2] = ((x + y) / 12) as u8 ^ (rng.next_u32() & 7) as u8;
        px[3] = 255;
    }
    frame
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixtures_are_stable() {
        // A change here changes what both sides time: regenerate the C++
        // numbers in docs/performance.md with it.
        assert_eq!(cls_lines(3).len(), 3);
        let reply = cls_reply(LIBRARY_CLIPS);
        assert!(reply.starts_with(b"200 CLS OK\r\n"));
        assert!(reply.ends_with(b"\r\n\r\n"));
        assert_eq!(
            reply.iter().filter(|&&b| b == b'\n').count(),
            LIBRARY_CLIPS + 2
        );
        let rundown = rundown_xml(RUNDOWN_ITEMS, RUNDOWN_PICTURES);
        assert_eq!(
            rundown.matches("<referenceimage>").count(),
            RUNDOWN_PICTURES
        );
        assert_eq!(
            rundown.matches("<type>").count(),
            RUNDOWN_ITEMS + RUNDOWN_ITEMS / 25
        );
    }
}

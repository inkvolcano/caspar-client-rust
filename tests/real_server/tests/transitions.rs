//! One item after another on the same layer of a real server: every
//! ordinary transition, and that the embedded transforms of an item stay
//! with it.
//!
//! Channel 1 is recorded without loss while the client's engine plays the
//! items, and every frame is looked at. A picture taken before and after
//! would not show an outgoing item that jumps for one frame.

mod common;

use std::time::Duration;

use caspar_commands::transform::{Anchor, Entrance, Fill};
use caspar_commands::xml_writer::XmlWriter;
use caspar_commands::TransformData;
use caspar_rundown::PlayoutType;
use common::stage::*;
use common::*;

const LAYER: i32 = 10;

// ---------------------------------------------------------------------------
// The items
// ---------------------------------------------------------------------------

/// The inside of an `<item>` on the layer.
fn item(kind: &str, name: &str, own: &str) -> String {
    format!(
        "<type>{kind}</type><devicename>{SERVER}</devicename><label>{name}</label>\
         <name>{name}</name><channel>1</channel><videolayer>{LAYER}</videolayer>{own}"
    )
}

fn still(own: &str) -> String {
    item("STILL", "CORNERS", own)
}

/// A still in one colour, red.
fn card(own: &str) -> String {
    item("STILL", "CARD", own)
}

fn movie(own: &str) -> String {
    item("MOVIE", "QUARTERS", own)
}

fn page(own: &str) -> String {
    let url = format!("<url>http://{HOST}:{PAGE_PORT}/</url>");
    item("HTML", "Page", &format!("{url}{own}"))
}

fn white(own: &str) -> String {
    let color = "<solidcolor>#FFFFFFFF</solidcolor>";
    item("SOLIDCOLOR", "White", &format!("{color}{own}"))
}

fn with(t: &TransformData) -> String {
    let mut writer = XmlWriter::to_string_target();
    t.write_properties(&mut writer);
    writer.into_string()
}

fn transition(name: &str, frames: i32, tween: &str, direction: &str) -> String {
    format!(
        "<transition>{name}</transition><transitionDuration>{frames}</transitionDuration>\
         <tween>{tween}</tween><direction>{direction}</direction>"
    )
}

// ---------------------------------------------------------------------------
// The transitions
// ---------------------------------------------------------------------------

const FRAMES: i32 = 40;

/// The frames of the other `items` coming on over `items[0]`, and what went
/// wrong on the way.
async fn hand_over(stage: &mut Stage, items: &[String], loaded: bool) -> (Vec<Frame>, Vec<String>) {
    stage.probe.reset().await;
    let mut show = Show::open(stage, items, LAYER);
    show.press(0, PlayoutType::Play);
    show.settle().await;
    if loaded {
        show.press(1, PlayoutType::Load);
        show.settle().await;
        tokio::time::sleep(Duration::from_millis(1000)).await;
    }
    let recording = stage.record().await;
    for index in 1..items.len() {
        show.press(index, PlayoutType::Play);
    }
    show.settle().await;
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let frames = stage.recorded(recording).await;
    let faults = show.refused.iter().map(|l| format!("refused: {l}"));
    (frames, faults.collect())
}

/// Where in a transition of this kind a point of the screen gets its colour,
/// `along` the way from 0 to 1: `(new picture, x)`.
fn source(kind: &str, direction: &str, along: f32, x: f32) -> (bool, f32) {
    // LEFT is RIGHT in a mirror.
    if direction == "LEFT" {
        let (new, x) = source(kind, "RIGHT", along, 1.0 - x);
        return (new, 1.0 - x);
    }
    match kind {
        "PUSH" if x < along => (true, x + 1.0 - along),
        "PUSH" => (false, x - along),
        "SLIDE" if x < along => (true, x + 1.0 - along),
        "SLIDE" => (false, x),
        // The server's wipe goes the other way round from its slide; nick
        // wants it left as it is (2026-12-22).
        "WIPE" => (x > 1.0 - along, x),
        _ => unreachable!("{kind}"),
    }
}

fn close(a: [f32; 3], b: [f32; 3], tolerance: f32) -> bool {
    a.iter().zip(&b).all(|(a, b)| (a - b).abs() <= tolerance)
}

/// Whether `frame` is what the transition shows `along` the way.
fn shows(frame: &Frame, old: &Frame, new: &Frame, kind: &str, direction: &str, along: f32) -> bool {
    const PIXEL: f32 = 1.0 / Frame::WIDTH as f32;
    let points =
        || (0..16).flat_map(|column| [0.2, 0.8].map(|y| ((column as f32 + 0.5) / 16.0, y)));
    if kind == "MIX" {
        // 2.4's mix is lighter half way than the sum of its halves, so
        // it is held to lie between the two, about as far as it should be.
        let (mut gone, mut all) = (0.0, 0.0);
        let between = points().all(|(x, y)| {
            let (seen, old, new) = (frame.at(x, y), old.at(x, y), new.at(x, y));
            (0..3).all(|i| {
                gone += (seen[i] - old[i]).abs();
                all += (new[i] - old[i]).abs();
                (old[i].min(new[i]) - 6.0..=old[i].max(new[i]) + 6.0).contains(&seen[i])
            })
        });
        return between && (gone / all - along).abs() < 0.12;
    }
    points().all(|(x, y)| {
        let seen = frame.at(x, y);
        let [left, here, right] = [-1.5, 0.0, 1.5].map(|aside| {
            let at = (x + aside * PIXEL).clamp(0.0, 0.999);
            let (is_new, from) = source(kind, direction, along, at);
            let picture = if is_new { new } else { old };
            picture.at(from.clamp(0.0, 0.999), y)
        });
        // An edge is a pixel of both colours.
        !close(left, right, 8.0) || close(seen, here, 8.0)
    })
}

fn transition_faults(frames: &[Frame], kind: &str, direction: &str) -> Vec<String> {
    let (Some(old), Some(new)) = (frames.first(), frames.last()) else {
        return vec!["nothing was recorded".into()];
    };
    if old.is_like(new, 12) {
        return vec!["the new item never came on".into()];
    }
    let first = frames.iter().position(|f| !f.is_like(old, 6)).unwrap();
    let after = frames.iter().rposition(|f| !f.is_like(new, 6)).unwrap() + 1;
    let run = &frames[first..after.max(first)];
    // 2.5.0 draws no wipe at all (CasparCG/server issue 1847): the new
    // picture is there at once.
    if kind == "CUT" || (kind == "WIPE" && server_version() == (2, 5)) {
        return match run.len() {
            0 => Vec::new(),
            n => vec![format!(
                "{n} frames are neither the old picture nor the new"
            )],
        };
    }
    let mut faults = Vec::new();
    // The first and last steps of a mix are too faint to tell.
    let expected = FRAMES as usize - 7..=FRAMES as usize + 2;
    if !expected.contains(&run.len()) {
        faults.push(format!("it took {} frames, not {FRAMES}", run.len()));
    }
    // One start for the whole run, each frame give or take one and a half.
    let is_on = |i: usize, frame: &Frame, start: i32| {
        (-6..=6).any(|quarter| {
            let along = (i as i32 + start) as f32 + quarter as f32 / 4.0;
            let along = (along / FRAMES as f32).clamp(0.0, 1.0);
            shows(frame, old, new, kind, direction, along)
        })
    };
    let off = |start: i32| {
        let frames = run.iter().enumerate();
        frames.filter(|(i, f)| !is_on(*i, f, start)).count()
    };
    let (off, start) = (0..=6).map(|start| (off(start), start)).min().unwrap();
    if off > 0 {
        let (i, frame) = run
            .iter()
            .enumerate()
            .find(|(i, f)| !is_on(*i, f, start))
            .unwrap();
        let row: Vec<_> = (0..8)
            .map(|c| frame.at((c as f32 + 0.5) / 8.0, 0.2))
            .collect();
        faults.push(format!(
            "{off} of {} frames are off; {i} shows {row:?}",
            run.len()
        ));
    }
    faults
}

/// Each transition in each direction, into each kind of item that has them.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs a CasparCG server; see tests/real_server/README.md"]
async fn every_transition_moves_as_it_should() {
    serve_the_page().await;
    type Make = fn(&str) -> String;
    let mut contents: Vec<(&str, String, Make)> = vec![
        ("still", white(""), still),
        ("colour", still(""), white),
        ("fade to black", still(""), |own| {
            item("FADETOBLACK", "Black", own)
        }),
    ];
    if plays_clips() {
        contents.push(("movie", white(""), movie));
    }
    if has_html() {
        contents.push(("web page", white(""), page));
    }
    let mut stage = Stage::set().await;
    let mut all = Vec::new();
    for (name, old, make) in contents {
        for kind in ["CUT", "MIX", "PUSH", "SLIDE", "WIPE"] {
            // Black is an empty colour: one that slides or wipes over the
            // picture is not seen until the picture is gone, at the end.
            if name == "fade to black" && matches!(kind, "SLIDE" | "WIPE") {
                continue;
            }
            for direction in ["RIGHT", "LEFT"] {
                // A CUT waits for as many frames as it is given.
                let frames = if kind == "CUT" { 1 } else { FRAMES };
                let new = make(&transition(kind, frames, "Linear", direction));
                // A page is empty until the browser has it, however long the
                // transition.
                let loaded = name == "web page";
                let (frames, mut faults) = hand_over(&mut stage, &[old.clone(), new], loaded).await;
                faults.extend(transition_faults(&frames, kind, direction));
                all.push((format!("{name}, {kind} {direction}"), faults));
            }
        }
    }
    stage.strike().await;
    report(all);
}

/// How far along a MIX with this curve is, frame by frame. A bar that wipes
/// in on the next layer at the same moment says when it started.
async fn curve(stage: &mut Stage, tween: &str) -> (Vec<f32>, Vec<String>) {
    let bar = only(|t| {
        t.fill = Some(Fill {
            y: 0.75,
            scale_y: 0.25,
            ..Fill::default()
        })
    });
    let push = transition("PUSH", FRAMES, "Linear", "RIGHT");
    let bar = card(&format!("{push}{}", with(&bar)));
    let bar = bar.replace(
        &format!("<videolayer>{LAYER}<"),
        &format!("<videolayer>{}<", LAYER + 1),
    );
    let new = still(&transition("MIX", FRAMES, tween, "RIGHT"));
    let (frames, mut faults) = hand_over(stage, &[white(""), new, bar], false).await;
    let bar_is_on = |f: &Frame| close(f.at(0.01, 0.9), [255.0, 0.0, 0.0], 12.0);
    let start = frames.iter().position(bar_is_on).unwrap_or(0).max(1);
    // How far, from the green of a red quarter.
    let green = |frame: &Frame| frame.at(0.2, 0.2)[1];
    let (old, new) = (green(&frames[0]), green(frames.last().unwrap()));
    if (old - new).abs() < 100.0 {
        faults.push("the new item never came on".into());
    }
    let run = frames[start - 1..][..FRAMES as usize + 2]
        .iter()
        .map(|frame| (old - green(frame)) / (old - new))
        .collect();
    (run, faults)
}

/// Every curve the Inspector offers is taken by the server (`EaseOutInBack`
/// was refused, and the item did not play at all) and bends its way.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs a CasparCG server; see tests/real_server/README.md"]
async fn every_transition_curve_bends_as_it_is_called() {
    let mut stage = Stage::set().await;
    let mut all = Vec::new();
    let (straight, faults) = curve(&mut stage, "Linear").await;
    assert!(faults.is_empty(), "{faults:?}");
    for (tween, first, second) in curves() {
        let (run, mut faults) = curve(&mut stage, &tween).await;
        let ends = [run.first(), run.last()].map(|v| *v.unwrap());
        if ends[0].abs() > 0.4 || (ends[1] - 1.0).abs() > 0.02 {
            faults.push(format!("it runs from {} to {}", ends[0], ends[1]));
        }
        let bend = |half: std::ops::Range<usize>| {
            let count = half.len() as f32;
            half.map(|i| run[i] - straight[i]).sum::<f32>() / count
        };
        // `run` starts a frame early and ends one late.
        let middle = FRAMES as usize / 2 + 1;
        for (name, bend, way) in [
            ("first", bend(1..middle), first),
            ("second", bend(middle..2 * middle - 1), second),
        ] {
            let right = if way == 0.0 {
                bend.abs() < 0.06
            } else {
                bend * way > 0.02
            };
            if !right {
                faults.push(format!("the {name} half is {bend:.3} from straight"));
            }
        }
        if !faults.is_empty() {
            faults.push(format!("{run:.2?}"));
        }
        all.push((tween, faults));
    }
    stage.strike().await;
    assert_eq!(all.len(), 42);
    report(all);
}

// ---------------------------------------------------------------------------
// The transforms stay with their item
// ---------------------------------------------------------------------------

fn small() -> TransformData {
    only(|t| {
        t.fill = Some(Fill {
            x: 0.05,
            y: 0.1,
            scale_x: 0.4,
            scale_y: 0.5,
            mipmap: false,
        })
    })
}

fn right_hand() -> TransformData {
    only(|t| {
        t.fill = Some(Fill {
            x: 0.5,
            y: 0.4,
            scale_x: 0.5,
            scale_y: 0.6,
            mipmap: false,
        });
        t.saturation = Some(0.5);
    })
}

fn turned_and_dim() -> TransformData {
    only(|t| {
        t.rotation = Some(30.0);
        t.anchor = Some(Anchor { x: 0.5, y: 0.5 });
        t.opacity = Some(0.6);
    })
}

/// Every frame is the old item as it was or the new one as it will be; a web
/// page is empty at first (`empty_first`).
fn torn(frames: &[Frame], empty_first: bool) -> Vec<String> {
    let (Some(old), Some(new)) = (frames.first(), frames.last()) else {
        return vec!["nothing was recorded".into()];
    };
    if old.is_like(new, 12) {
        return vec!["the new item never came on".into()];
    }
    let first_new = frames.iter().position(|f| f.is_like(new, 12)).unwrap();
    let torn = frames[..first_new]
        .iter()
        .filter(|f| !(f.is_like(old, 12) || empty_first && f.is_empty()));
    match torn.count() {
        0 => Vec::new(),
        n => vec![format!("{n} frames are neither the old item nor the new")],
    }
}

/// The item on air keeps its own settings to its last frame, and the next
/// one has its own from the first, nothing of the one before.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs a CasparCG server; see tests/real_server/README.md"]
async fn transforms_stay_with_their_item() {
    serve_the_page().await;
    let plain = TransformData::default;
    let pairs = [
        ("small to plain", small(), plain()),
        ("plain to small", plain(), small()),
        ("small to right hand", small(), right_hand()),
        ("turned to plain", turned_and_dim(), plain()),
        ("turned to small", turned_and_dim(), small()),
        ("plain to plain", plain(), plain()),
    ];
    type Make = fn(&str) -> String;
    let mut contents: Vec<(&str, Make, Make)> = vec![
        ("still to still", card, still),
        ("still to colour", still, white),
    ];
    if plays_clips() {
        contents.push(("still to movie", card, movie));
        contents.push(("movie to still", movie, card));
    }
    if has_html() {
        contents.push(("still to web page", card, page));
    }
    let mut stage = Stage::set().await;
    let mut all = Vec::new();
    for (contents, old, new) in contents {
        for (transforms, before, after) in &pairs {
            // A colour has no transforms of its own.
            if contents == "still to colour" && after.has_any_transform() {
                continue;
            }
            for loaded in [false, true] {
                let mut tries = 0;
                let faults = loop {
                    stage.probe.reset().await;
                    // Left over from whatever was there before the show.
                    stage.probe.ok("MIXER 1-10 BRIGHTNESS 0.5").await;
                    stage.probe.ok("MIXER 1-10 ROTATION 45").await;
                    let items = [old(&with(before)), new(&with(after))];
                    let mut show = Show::open(&stage, &items, LAYER);
                    show.press(0, PlayoutType::Play);
                    show.settle().await;
                    let mut faults: Vec<String> =
                        differences(&expected_mixer(before), &stage.mixer("1-10").await);
                    tokio::time::sleep(Duration::from_millis(300)).await;
                    let recording = stage.record().await;
                    if loaded {
                        show.press(1, PlayoutType::Load);
                        show.settle().await;
                    }
                    show.press(1, PlayoutType::Play);
                    show.settle().await;
                    tokio::time::sleep(Duration::from_millis(400)).await;
                    let frames = stage.recorded(recording).await;
                    let torn = torn(&frames, contents == "still to web page");
                    // The settings and the Play are commands of their own. They
                    // go out right after the server's report, but a machine that
                    // stalls just then can still draw a frame between them.
                    tries += 1;
                    if torn.len() == 1 && tries < 2 {
                        eprintln!("{contents}, {transforms}, loaded {loaded}: {torn:?}");
                        continue;
                    }
                    faults.extend(torn);
                    faults.extend(differences(
                        &expected_mixer(after),
                        &stage.mixer("1-10").await,
                    ));
                    faults.extend(show.refused.iter().map(|l| format!("refused: {l}")));
                    if !faults.is_empty() {
                        faults.push(format!("sent:\n      {}", show.sent.join("\n      ")));
                    }
                    break faults;
                };
                let how = if loaded { "loaded first" } else { "played" };
                all.push((format!("{contents}, {transforms}, {how}"), faults));
            }
        }
    }
    stage.strike().await;
    report(all);
}

/// Many hand-overs in a row. Sent at any moment, about one in fifty shows the
/// old picture with the new settings for a frame; sent right after the
/// server's report, none should.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs a CasparCG server; see tests/real_server/README.md"]
async fn many_hand_overs_show_no_mixed_frame() {
    type Make = fn(&str) -> String;
    let mut contents: Vec<(&str, Make, Make)> =
        vec![("stills", card, still), ("still and colour", card, white)];
    if plays_clips() {
        contents.push(("clips", movie, movie));
    }
    let mut stage = Stage::set().await;
    let mut all = Vec::new();
    for (name, one, other) in contents {
        stage.probe.reset().await;
        let after = if name == "still and colour" {
            TransformData::default()
        } else {
            right_hand()
        };
        let items = [one(&with(&small())), other(&with(&after))];
        let mut show = Show::open(&stage, &items, LAYER);
        show.press(0, PlayoutType::Play);
        show.settle().await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        let recording = stage.record().await;
        // An odd number, so that the recording ends with the other one.
        for turn in 1..=99 {
            show.press(turn % 2, PlayoutType::Play);
            tokio::time::sleep(Duration::from_millis(260 + turn as u64 % 20)).await;
        }
        show.settle().await;
        let frames = stage.recorded(recording).await;
        let (old, new) = (frames[0].clone(), frames.last().unwrap().clone());
        let mixed = frames
            .iter()
            .filter(|f| !f.is_like(&old, 24) && !f.is_like(&new, 24))
            .count();
        let turns = frames
            .windows(2)
            .filter(|two| !two[0].is_like(&two[1], 24))
            .count();
        eprintln!("{name}: {mixed} mixed frames, the picture changed {turns} times");
        let mut faults: Vec<String> = show.refused.clone();
        if old.is_like(&new, 24) || turns < 90 {
            faults.push(format!("the picture changed {turns} times"));
        }
        // One for a machine that stalls between two writes.
        if mixed > 1 {
            faults.push(format!("{mixed} frames are neither one nor the other"));
        }
        all.push((name.to_string(), faults));
    }
    stage.strike().await;
    report(all);
}

/// An AutoPlay clip waits on the server behind the one that runs. Its
/// settings wait with it until the clip in front has run out.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs a CasparCG server; see tests/real_server/README.md"]
async fn an_autoplay_chain_keeps_transforms_with_their_clips() {
    if skip_without_clips("an_autoplay_chain_keeps_transforms_with_their_clips") {
        return;
    }
    let mut stage = Stage::set().await;
    let mut all = Vec::new();
    let auto = "<autoplay>true</autoplay>";
    for (name, before, after) in [
        ("small to right hand", small(), right_hand()),
        ("small to plain", small(), TransformData::default()),
        ("turned to small", turned_and_dim(), small()),
    ] {
        let mut tries = 0;
        let faults = loop {
            stage.probe.reset().await;
            let items = [
                item("MOVIE", "AMB", &format!("{auto}{}", with(&before))),
                movie(&format!("{auto}{}", with(&after))),
            ];
            let mut show = Show::open(&stage, &items, LAYER);
            show.press_group();
            show.settle().await;
            let recording = stage.record().await;
            tokio::time::sleep(Duration::from_millis(5000)).await;
            show.settle().await;
            let frames = stage.recorded(recording).await;
            let new = frames.last().unwrap();
            let old = &frames[0];
            // The clip in front moves, so its frames are known by where it is
            // not: what was empty in the first of them stays empty.
            let empty: Vec<(f32, f32)> = (0..16)
                .flat_map(|x| {
                    (0..9).map(move |y| ((x as f32 + 0.5) / 16.0, (y as f32 + 0.5) / 9.0))
                })
                .filter(|&(x, y)| {
                    [-0.03, 0.0, 0.03].iter().all(|a| {
                        [-0.04, 0.0, 0.04].iter().all(|b| {
                            let at = |v: f32| v.clamp(0.0, 0.999);
                            close(old.at(at(x + a), at(y + b)), [0.0; 3], 8.0)
                        })
                    })
                })
                .collect();
            let mut faults = Vec::new();
            if empty.len() < 20 {
                faults.push(format!("only {} empty places to look at", empty.len()));
            }
            let first_new = frames.iter().position(|f| f.is_like(new, 12)).unwrap();
            // 4 s of 50 frames, less what ran before the recording.
            if !(120..=205).contains(&first_new) {
                faults.push(format!("the next clip came after {first_new} frames"));
            }
            let moved = frames[..first_new]
                .iter()
                .filter(|f| {
                    empty
                        .iter()
                        .any(|&(x, y)| !close(f.at(x, y), [0.0; 3], 24.0))
                })
                .count();
            // A machine that stalls can draw a frame between the settings and Play.
            tries += 1;
            if moved == 1 && tries < 2 {
                eprintln!("{name}: the clip in front moved for a frame");
                continue;
            }
            if moved > 0 {
                faults.push(format!("the clip in front moved for {moved} frames"));
            }
            faults.extend(differences(
                &expected_mixer(&after),
                &stage.mixer("1-10").await,
            ));
            faults.extend(show.refused.iter().map(|l| format!("refused: {l}")));
            if !faults.is_empty() {
                faults.push(format!("sent:\n      {}", show.sent.join("\n      ")));
            }
            break faults;
        };
        all.push((name.to_string(), faults));
    }
    stage.strike().await;
    report(all);
}

/// A mixer row works on what is on air when it is played. The next item
/// starts clean again.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs a CasparCG server; see tests/real_server/README.md"]
async fn a_mixer_row_works_on_the_item_on_air() {
    let mut stage = Stage::set().await;
    stage.probe.reset().await;
    let row = item("OPACITY", "Opacity", "<opacity>0.3</opacity>");
    let items = [row, still(""), white("")];
    let mut show = Show::open(&stage, &items, LAYER);
    let mut seen = Vec::new();
    // Before the item, on the item, on the next item, then a row on that.
    for index in [0, 1, 0, 2, 0] {
        show.press(index, PlayoutType::Play);
        show.settle().await;
        seen.push(stage.number("1-10", "OPACITY").await);
    }
    // An item with an entrance ends where that says, and leaves nothing.
    let entrance = only(|t| {
        t.entrance = Some(Entrance {
            property: "opacity".into(),
            from: 0.0,
            to: 0.5,
            duration: 10,
            tween: "Linear".into(),
        })
    });
    let mut show = Show::open(&stage, &[still(&with(&entrance)), white("")], LAYER);
    for index in [0, 1] {
        show.press(index, PlayoutType::Play);
        show.settle().await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        seen.push(stage.number("1-10", "OPACITY").await);
    }
    let left = differences(
        &expected_mixer(&TransformData::default()),
        &stage.mixer("1-10").await,
    );
    stage.strike().await;
    assert_eq!(seen, [0.3, 1.0, 0.3, 1.0, 0.3, 0.5, 1.0]);
    assert!(left.is_empty(), "{left:?}");
}

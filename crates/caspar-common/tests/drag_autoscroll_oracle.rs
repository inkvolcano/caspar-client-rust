//! `drag_look::AutoScroll` against Qt: the cases in
//! tests/golden/drag_autoscroll.cases replayed on the port and compared with
//! what a QTreeWidget set up like the C++ rundown tree did
//! (tests/golden/drag_autoscroll.golden, written by oracle/drag_look/build.sh).

use caspar_common::drag_look::{AutoScroll, ScrollBar, ScrollView};

fn field(words: &[&str], key: &str) -> i32 {
    words
        .iter()
        .find_map(|w| w.strip_prefix(&format!("{key}=")))
        .map(|v| v.parse().unwrap())
        .unwrap_or_else(|| panic!("{key} missing in {words:?}"))
}

#[test]
fn auto_scroll_matches_qt() {
    let golden = include_str!("golden/drag_autoscroll.golden");
    let mut out = String::new();
    let mut view = ScrollView::default();
    let mut auto = AutoScroll::new();
    let mut lines = golden.lines();
    while let Some(line) = lines.next() {
        let words: Vec<&str> = line.split_whitespace().collect();
        let (op, rest) = (words[0], &words[1..]);
        // The geometry comes from Qt's own line: the port is not asked to lay
        // out a tree, only to scroll one.
        let shown = match op {
            "case" => {
                let (w, h) = rest[1]
                    .strip_prefix("viewport=")
                    .and_then(|v| v.split_once('x'))
                    .map(|(w, h)| (w.parse().unwrap(), h.parse().unwrap()))
                    .unwrap();
                view = ScrollView {
                    width: w,
                    height: h,
                    vertical: ScrollBar {
                        value: field(rest, "value"),
                        max: field(rest, "max"),
                        page_step: field(rest, "page"),
                    },
                    horizontal: ScrollBar {
                        value: 0,
                        max: 0,
                        page_step: field(rest, "hpage"),
                    },
                };
                auto = AutoScroll::new();
                line.to_string()
            }
            "enter" | "move" | "drop" | "leave" => {
                match op {
                    "leave" => auto.stop(),
                    "drop" => auto.stop(),
                    _ => {
                        let pos = (rest[0].parse().unwrap(), rest[1].parse().unwrap());
                        auto.drag_move(0, pos, &view);
                    }
                }
                let head = line.split(" -> ").next().unwrap();
                format!(
                    "{head} -> {} value={}",
                    if auto.running() { "running" } else { "idle" },
                    view.vertical.value
                )
            }
            "ticks" => {
                // The golden line lists what happened; the count asked for
                // was large enough for every case to stop on its own or run
                // out, so replay as many ticks as Qt printed values.
                let mut s = String::from("ticks");
                let asked = rest.iter().filter(|w| **w != "stop").count();
                for _ in 0..asked {
                    if !auto.running() {
                        break;
                    }
                    auto.tick(&mut view);
                    s.push_str(&format!(" {}", view.vertical.value));
                    if !auto.running() {
                        s.push_str(" stop");
                        break;
                    }
                }
                s
            }
            other => panic!("unknown golden line {other}"),
        };
        out.push_str(&shown);
        out.push('\n');
    }
    pretty_assertions_eq(&out, golden);
}

fn pretty_assertions_eq(got: &str, want: &str) {
    for (i, (g, w)) in got.lines().zip(want.lines()).enumerate() {
        assert_eq!(g, w, "line {} differs", i + 1);
    }
    assert_eq!(got.lines().count(), want.lines().count());
}

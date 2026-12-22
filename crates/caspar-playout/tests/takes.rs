//! Embedded transforms stay inside their item: when each command of an item
//! goes out, on a counted clock (known issue 118).

use caspar_playout::{Take, Takes};

const CLEAR: &str = "MIXER 1-10 CLEAR";
const GO: &str = "PLAY 1-10";

fn play(name: &str) -> String {
    format!("PLAY 1-10 \"{name}\" CUT 1 Linear RIGHT")
}

fn load(name: &str) -> String {
    format!("LOADBG 1-10 \"{name}\" CUT 1 Linear RIGHT")
}

fn auto(name: &str) -> String {
    format!("LOADBG 1-10 \"{name}\" CUT 1 Linear RIGHT AUTO")
}

fn clip(name: &str) -> Take {
    Take::plain(1, 10, play(name))
}

/// The mixer commands of an item that is `opacity` opaque.
fn block(opacity: &str) -> Vec<String> {
    vec![
        format!("MIXER 1-10 OPACITY {opacity} DEFER"),
        "MIXER 1 COMMIT".to_string(),
    ]
}

fn see_through(name: &str, opacity: &str) -> Take {
    Take {
        before: block(opacity),
        ..clip(name)
    }
}

fn all(parts: &[&[String]]) -> Vec<String> {
    parts.concat()
}

fn lines(lines: &[&str]) -> Vec<String> {
    lines.iter().map(|line| line.to_string()).collect()
}

/// `takes` with an item on air whose settings are known.
fn with_on_air(take: &Take) -> Takes {
    let mut takes = Takes::default();
    takes.play(take, 0);
    takes
}

#[test]
fn a_plain_item_takes_away_what_was_set_before_it() {
    let mut takes = Takes::default();
    assert_eq!(
        takes.play(&clip("A"), 0),
        [CLEAR.to_string(), play("A")],
        "nothing is known of the layer"
    );
    assert_eq!(takes.next_deadline(), None);
    // The next one finds the layer as it needs it: no wait.
    assert_eq!(takes.play(&clip("B"), 1000), [CLEAR.to_string(), play("B")]);
    assert_eq!(takes.next_deadline(), None);
}

#[test]
fn new_settings_come_on_with_the_new_picture() {
    let mut takes = with_on_air(&clip("A"));
    assert_eq!(takes.play(&see_through("B", "0.5"), 1000), [load("B")]);
    assert_eq!(takes.next_deadline(), Some(1100));
    assert!(takes.poll(1099, u64::MAX).is_empty());
    assert_eq!(
        takes.poll(1100, u64::MAX),
        all(&[&block("0.5"), &lines(&[GO])])
    );
    assert_eq!(takes.next_deadline(), None);

    // The way back is the same: the item before must not lose its settings
    // while it is still on air.
    assert_eq!(takes.play(&clip("C"), 5000), [load("C")]);
    assert_eq!(takes.poll(5100, u64::MAX), lines(&[CLEAR, GO]));
}

#[test]
fn an_empty_layer_does_not_wait() {
    let mut takes = with_on_air(&see_through("A", "0.5"));
    takes.pass("STOP 1-10");
    let sent = takes.play(&clip("B"), 1000);
    assert_eq!(sent, [CLEAR.to_string(), play("B")]);
}

#[test]
fn an_entrance_starts_with_its_item() {
    let mut takes = with_on_air(&clip("A"));
    let entrance = "MIXER 1-10 OPACITY 1 25 Linear".to_string();
    let take = Take {
        after: vec![entrance.clone()],
        ..see_through("B", "0")
    };
    assert_eq!(takes.play(&take, 1000), [load("B")]);
    assert_eq!(
        takes.poll(1100, u64::MAX),
        all(&[&block("0"), &lines(&[GO]), &[entrance]])
    );
    // Played again it starts at its first value again, unseen by the old one.
    assert_eq!(takes.play(&take, 3000), [load("B")]);
}

#[test]
fn an_auto_item_keeps_its_settings_until_the_clip_ends() {
    let mut takes = with_on_air(&clip("A"));
    takes.clip(1, 10, 4000, false, 200);
    let next = Take {
        content: auto("B"),
        ..see_through("B", "0.5")
    };
    assert_eq!(takes.play(&next, 300), [auto("B")]);
    assert_eq!(takes.next_deadline(), Some(4140));

    // Paused: the end is no longer known. It goes on: the end moved.
    takes.pass("PAUSE 1-10");
    assert_eq!(takes.next_deadline(), None);
    takes.clip(1, 10, 3000, false, 3000);
    assert_eq!(takes.next_deadline(), Some(5940));
    assert_eq!(
        takes.poll(5940, u64::MAX),
        all(&[&block("0.5"), &lines(&[GO])])
    );
}

#[test]
fn an_auto_item_with_the_same_settings_is_left_to_the_server() {
    let mut takes = with_on_air(&clip("A"));
    takes.clip(1, 10, 4000, false, 200);
    let next = Take::plain(1, 10, auto("B"));
    assert_eq!(takes.play(&next, 300), [auto("B")]);
    assert_eq!(takes.next_deadline(), None);
}

#[test]
fn a_mixer_row_works_on_what_is_on_air() {
    let mut takes = with_on_air(&clip("A"));
    let row = "MIXER 1-10 OPACITY 0.3 1 Linear";
    assert_eq!(takes.pass(row), [row]);
    // The next item starts clean, and the picture on air keeps the row's
    // setting until then.
    assert_eq!(takes.play(&clip("B"), 1000), [load("B")]);
    // A row played with the item waits for it.
    assert!(takes.pass(row).is_empty());
    assert_eq!(takes.poll(1100, u64::MAX), lines(&[CLEAR, GO, row]));
    // Other layers are not held up.
    takes.play(&see_through("C", "0.5"), 2000);
    let other = "MIXER 1-11 OPACITY 0.3 1 Linear";
    assert_eq!(takes.pass(other), [other]);
}

#[test]
fn what_waits_is_not_lost_or_left_behind() {
    // Stop: the item that waited has its turn first, so the stop ends it.
    let waiting = || {
        let mut takes = with_on_air(&clip("A"));
        takes.play(&see_through("B", "0.5"), 1000);
        takes
    };
    let mut takes = waiting();
    assert_eq!(
        takes.pass("STOP 1-10"),
        all(&[&block("0.5"), &lines(&[GO, "STOP 1-10"])])
    );
    assert_eq!(takes.next_deadline(), None);

    // Clear, on the layer and on the channel: nothing comes on afterwards.
    for clear in ["CLEAR 1-10", "CLEAR 1"] {
        let mut takes = waiting();
        assert_eq!(takes.pass(clear), [clear]);
        assert_eq!(takes.next_deadline(), None);
    }

    // Another item: it replaces the one that waited.
    let mut takes = waiting();
    assert_eq!(takes.play(&see_through("C", "0.2"), 1050), [load("C")]);
    assert_eq!(
        takes.poll(2000, u64::MAX),
        all(&[&block("0.2"), &lines(&[GO])])
    );
}

/// The server's reports, one for each frame it is about to draw. The C++
/// client's `tools/test-layertakes.cpp` has the same cases.
mod reports {
    use std::collections::BTreeMap;

    use super::*;

    fn on_layer(videolayer: i32, producer: &str) -> BTreeMap<i32, String> {
        BTreeMap::from([(videolayer, producer.to_string())])
    }

    trait Report {
        /// Layer 1-10 has `producer` loaded behind it.
        fn says(&mut self, producer: &str, now_ms: u64) -> Vec<String>;
    }

    impl Report for Takes {
        fn says(&mut self, producer: &str, now_ms: u64) -> Vec<String> {
            self.report(1, &on_layer(10, producer), now_ms)
        }
    }

    fn waiting() -> Takes {
        let mut takes = with_on_air(&clip("A"));
        takes.play(&see_through("B", "0.5"), 1000);
        takes
    }

    fn taken() -> Vec<String> {
        all(&[&block("0.5"), &lines(&[GO])])
    }

    #[test]
    fn a_clip_is_taken_once_it_has_a_picture() {
        let mut takes = with_on_air(&clip("A"));
        assert!(takes.says("", 990).is_empty(), "nothing waits");
        takes.play(&see_through("B", "0.5"), 1000);
        assert!(takes.says("", 1010).is_empty(), "not loaded yet");
        assert!(takes.says("ffmpeg", 1030).is_empty());
        assert!(takes.says("ffmpeg", 1050).is_empty());
        assert!(takes.poll(1069, u64::MAX).is_empty());
        let other = takes.report(1, &on_layer(11, ""), 1070);
        assert!(other.is_empty(), "about another layer");
        assert_eq!(takes.says("ffmpeg", 1070), taken());
        assert_eq!(takes.next_deadline(), None);
    }

    #[test]
    fn a_still_and_a_colour_are_taken_as_soon_as_they_are_loaded() {
        for producer in ["image", "color"] {
            assert_eq!(waiting().says(producer, 1015), taken(), "{producer}");
        }
    }

    #[test]
    fn a_page_gets_the_whole_wait_from_when_it_was_loaded() {
        let mut takes = waiting();
        assert!(takes.says("html", 1015).is_empty());
        assert!(takes.says("html", 1114).is_empty());
        assert_eq!(takes.says("html", 1115), taken());
    }

    #[test]
    fn a_clip_that_opens_slowly_keeps_its_settings_back() {
        let mut takes = waiting();
        for now in (1010..1900).step_by(20) {
            assert!(takes.says("", now).is_empty(), "at {now}");
            assert!(takes.poll(now, u64::MAX).is_empty(), "at {now}");
        }
        assert!(takes.says("ffmpeg", 1910).is_empty());
        assert_eq!(takes.says("ffmpeg", 1950), taken());
    }

    #[test]
    fn neither_a_clip_that_never_loads_nor_reports_that_stop_hold_it_up() {
        let mut takes = waiting();
        takes.says("", 1950);
        assert_eq!(takes.next_deadline(), Some(2000));
        takes.play(&see_through("C", "0.2"), 3000);
        takes.says("", 3020);
        assert_eq!(takes.next_deadline(), Some(3120));
    }

    #[test]
    fn what_was_behind_before_does_not_pass_for_the_new_clip() {
        let mut takes = with_on_air(&clip("A"));
        takes.says("image", 990);
        takes.play(&see_through("B", "0.5"), 1000);
        assert!(takes.says("image", 1010).is_empty());
        assert_eq!(takes.says("ffmpeg", 1100), taken());
    }

    #[test]
    fn an_auto_item_goes_with_a_report_near_the_end_of_the_clip() {
        let mut takes = with_on_air(&clip("A"));
        takes.clip(1, 10, 4000, false, 200);
        let next = Take {
            content: auto("B"),
            ..see_through("B", "0.5")
        };
        takes.play(&next, 300);
        assert!(takes.says("ffmpeg", 4139).is_empty());
        assert_eq!(takes.next_deadline(), Some(4180), "a report is given 40 ms");
        assert_eq!(takes.says("ffmpeg", 4150), taken());
    }
}

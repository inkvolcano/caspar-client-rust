//! The engine's timers against the original's, on real `QTimer`s.
//!
//! `oracle/caspar-onair/timer_oracle.cpp` ran the C++ client's own
//! `ItemScheduler` and `AutoLoopController` through the scenarios in
//! `golden/timers.cases` and wrote what fired, in order, with the time
//! rounded to 50 ms, to `golden/timers.golden`. This runs the same scenarios
//! on the [`Engine`] with a counted clock and requires the same lines.
//!
//! The schedulers are compared exactly. The auto-loop is compared in order,
//! with its times within 5% and one rounding step: the original's 1 Hz timer
//! is a coarse `QTimer`, which Qt lets run up to 5% off, and the golden file
//! holds whatever it did on the day (see DIFFERENCES.md).
//!
//! Regenerate with `oracle/caspar-onair/build.sh /path/to/casparcg-client`.

mod common;

use std::collections::BTreeMap;

use caspar_onair::{Engine, Output, PlayItem};
use caspar_playout::control::custom_command::CustomCommandItem;
use caspar_playout::control::ItemBase;
use caspar_playout::media::movie::{Movie, MovieCommand};
use caspar_playout::PlayoutType;
use common::{is_reset, FakeEnv, SERVER};

const CASES: &str = include_str!("golden/timers.cases");
const GOLDEN: &str = include_str!("golden/timers.golden");

/// The oracle's `nominal()`.
fn nominal(ms: u64) -> u64 {
    (ms + 25) / 50 * 50
}

/// Schedulers and loops share the item numbers in the cases file.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Key {
    Scheduler(i32),
    Loop(i32),
}

/// The channel whose frame rate reaches the scheduler as `fps`.
fn channel_for(fps: i32) -> i32 {
    match fps {
        25 => 1,
        29 => 2,
        50 => 3,
        0 => 4,
        other => panic!("no channel with {other} fps in the test"),
    }
}

fn scheduler_item(n: i32, delay: i32, duration: i32, fps: i32) -> PlayItem {
    CustomCommandItem {
        base: ItemBase {
            channel: channel_for(fps),
            videolayer: 10,
            delay,
            duration,
            disabled: false,
        },
        play_command: format!("play {n}"),
        stop_command: format!("stop {n}"),
        update_command: format!("update {n}"),
        ..CustomCommandItem::default()
    }
    .into()
}

fn loop_item(n: i32, seconds: i32) -> PlayItem {
    Movie::new(MovieCommand {
        videolayer: n,
        video_name: "loop".into(),
        auto_loop: true,
        auto_loop_delay: seconds,
        ..MovieCommand::default()
    })
    .into()
}

fn write(lines: &mut Vec<String>, now: u64, outputs: Vec<Output<Key>>) {
    for output in outputs {
        let at = nominal(now);
        match output {
            Output::Send { command, .. } if is_reset(&command) => {}
            // A scheduler's slot sends its own name; a loop that fires
            // plays its movie.
            Output::Send { command, .. } if command.starts_with("PLAY ") => {
                let layer = command[5..]
                    .split(|c: char| !c.is_ascii_digit())
                    .nth(1)
                    .unwrap();
                lines.push(format!("{at} loopfire {layer}"));
            }
            Output::Send { command, .. } => lines.push(format!("{at} {command}")),
            Output::AutoLoopCountdown(event) if event.active => lines.push(format!(
                "{at} countdown {} {}",
                event.videolayer, event.remaining
            )),
            Output::AutoLoopCountdown(event) => {
                lines.push(format!("{at} loopend {}", event.videolayer))
            }
            _ => {}
        }
    }
}

fn run() -> String {
    let mut env = FakeEnv::new();
    env.fps = vec![25.0, 29.97, 50.0, 0.0];
    let mut lines = Vec::new();
    let mut engine: Engine<Key> = Engine::new();
    let mut steps: BTreeMap<u64, Vec<Vec<&str>>> = BTreeMap::new();

    for line in CASES.lines().map(str::trim) {
        let words: Vec<&str> = line.split_whitespace().collect();
        match words.first().copied() {
            None => {}
            Some(word) if word.starts_with('#') => {}
            Some("case") => {
                lines.push(line.to_string());
                engine = Engine::new();
                steps.clear();
            }
            Some("units") => {
                let mut settings = env.settings.borrow_mut();
                settings.delay_type = words[1].into();
                settings.duration_unit = words[2].into();
            }
            Some("at") => steps
                .entry(words[1].parse().unwrap())
                .or_default()
                .push(words[2..].to_vec()),
            Some("end") => {
                let end: u64 = words[1].parse().unwrap();
                let run_until = |engine: &mut Engine<Key>, lines: &mut Vec<String>, until: u64| {
                    while let Some(due) = engine.next_deadline().filter(|&due| due < until) {
                        let outputs = engine.poll(&env, due);
                        write(lines, due, outputs);
                    }
                };
                for (&at, batch) in &steps {
                    run_until(&mut engine, &mut lines, at);
                    for step in batch {
                        let n: i32 = step[1].parse().unwrap();
                        let number = |i: usize| step[i].parse::<i32>().unwrap();
                        let outputs = match step[0] {
                            "play" => engine.execute(
                                Key::Scheduler(n),
                                SERVER,
                                scheduler_item(n, number(2), number(3), number(4)),
                                PlayoutType::Play,
                                &env,
                                at,
                            ),
                            "update" => engine.execute(
                                Key::Scheduler(n),
                                SERVER,
                                scheduler_item(n, number(2), 0, number(3)),
                                PlayoutType::Update,
                                &env,
                                at,
                            ),
                            "cancel" => engine.clear_delayed_commands(Key::Scheduler(n), &env, at),
                            "loop" => {
                                engine.set_item(Key::Loop(n), SERVER, loop_item(n, number(2)));
                                engine.set_auto_loop(Key::Loop(n), true, &env, at)
                            }
                            "loopstop" => engine.set_auto_loop(Key::Loop(n), false, &env, at),
                            other => panic!("unknown step {other}"),
                        };
                        write(&mut lines, at, outputs);
                    }
                }
                run_until(&mut engine, &mut lines, end);
            }
            Some(other) => panic!("unknown line {other}"),
        }
    }
    lines.join("\n") + "\n"
}

fn is_loop_line(line: &str) -> bool {
    ["countdown", "loopfire", "loopend"]
        .iter()
        .any(|word| line.split(' ').nth(1) == Some(word))
}

// difference: onair/timers-due-same-moment-fire-order
// difference: onair/timer-started-another-timer-s-slot
#[test]
fn timers_fire_as_the_originals_do() {
    let ours = run();
    let ours: Vec<&str> = ours.lines().collect();
    let theirs: Vec<&str> = GOLDEN.lines().collect();
    let mut case = "";
    for (index, (mine, original)) in ours.iter().zip(&theirs).enumerate() {
        if mine.starts_with("case ") {
            case = mine;
        }
        if is_loop_line(mine) && is_loop_line(original) {
            // Same event, time within what a coarse QTimer is allowed.
            let (my_time, my_event) = mine.split_once(' ').unwrap();
            let (their_time, their_event) = original.split_once(' ').unwrap();
            assert_eq!(my_event, their_event, "line {} of {case}", index + 1);
            let my_time: f64 = my_time.parse().unwrap();
            let their_time: f64 = their_time.parse().unwrap();
            assert!(
                (my_time - their_time).abs() <= my_time * 0.05 + 50.0,
                "line {} of {case}: {mine} against the original's {original}",
                index + 1
            );
        } else {
            assert_eq!(mine, original, "line {} of {case}", index + 1);
        }
    }
    assert_eq!(ours.len(), theirs.len(), "\n{}", ours.join("\n"));
}

/// The exact times, which the golden file only holds to 50 ms.
// difference: onair/frames-converted-channel-s-rate-truncated
#[test]
fn frames_are_converted_at_the_truncated_rate() {
    let mut env = FakeEnv::new().frames();
    env.fps = vec![25.0, 29.97, 50.0, 0.0];
    let mut engine: Engine<Key> = Engine::new();
    engine.execute(
        Key::Scheduler(1),
        SERVER,
        scheduler_item(1, 30, 60, 29),
        PlayoutType::Play,
        &env,
        1000,
    );
    // 30 frames at 29 fps (29.97 through an int parameter), truncated.
    assert_eq!(engine.next_deadline(), Some(1000 + 1034));
    assert_eq!(engine.poll(&env, 2033), []);
    assert_eq!(engine.poll(&env, 2034).len(), 1);
    // The stop is delay + duration after the schedule: 1034 + 2068.
    assert_eq!(engine.next_deadline(), Some(1000 + 1034 + 2068));
}

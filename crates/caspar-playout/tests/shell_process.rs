//! `ShellProcess` never holds up the window: a program that leaves its
//! output pipe to a child of its own (`cmd /c start ...` on Windows,
//! `sh -c "x &"` here) is finished when it ends, as `QProcess` reports
//! `finished` when the program itself dies.
#![cfg(unix)]

use caspar_playout::control::shell_command::{self, ShellProcess, ShellRun, OUTPUT_GRACE};
use caspar_playout::control::ControlEffect;
use caspar_playout::Effect;
use std::time::{Duration, Instant};

fn run(script: &str, wait_seconds: Option<i32>) -> ShellRun {
    ShellRun {
        command_line: format!("sh -c \"{script}\""),
        program: "sh".into(),
        arguments: vec!["-c".into(), script.into()],
        working_directory: None,
        wait_seconds,
    }
}

fn logged(effects: &[Effect]) -> (i32, String) {
    effects
        .iter()
        .find_map(|e| match e {
            Effect::Control(ControlEffect::LogResponse { code, text, .. }) => {
                Some((*code, text.clone()))
            }
            _ => None,
        })
        .expect("the end is logged")
}

/// The grandchild sleeps with the pipe open; the program itself ends at
/// once after writing.
const LEAVES_PIPE_OPEN: &str = "sleep 20 & echo started-it";

#[test]
fn a_program_that_leaves_a_child_holding_its_output_still_finishes() {
    let mut process = ShellProcess::start(&run(LEAVES_PIPE_OPEN, None)).expect("starts");
    let started = Instant::now();
    let mut slowest = Duration::ZERO;
    let effects = loop {
        let before = Instant::now();
        let done = process.try_finish();
        slowest = slowest.max(before.elapsed());
        if let Some(effects) = done {
            break effects;
        }
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "never reported finished while the grandchild holds the pipe"
        );
        std::thread::sleep(Duration::from_millis(5));
    };
    assert!(
        slowest < Duration::from_millis(50),
        "try_finish blocked the caller for {slowest:?}"
    );
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "finished only after {:?}",
        started.elapsed()
    );
    assert_eq!(logged(&effects), (0, "started-it".to_string()));
}

#[test]
fn waiting_for_such_a_program_ends_with_the_program() {
    let started = Instant::now();
    let (effects, left) = shell_command::run(&run(LEAVES_PIPE_OPEN, Some(10)));
    assert!(left.is_none());
    assert!(
        started.elapsed() < OUTPUT_GRACE + Duration::from_secs(3),
        "waited {:?} for the grandchild",
        started.elapsed()
    );
    assert_eq!(logged(&effects), (0, "started-it".to_string()));
}

#[test]
fn output_written_just_before_the_end_is_kept() {
    for _ in 0..20 {
        let (effects, _) = shell_command::run(&run(
            "i=0; while [ $i -lt 200 ]; do echo line-$i; i=$((i+1)); done; exit 4",
            Some(10),
        ));
        let (code, text) = logged(&effects);
        assert_eq!(code, 4);
        assert_eq!(text.lines().count(), 200, "{text}");
        assert_eq!(text.lines().last(), Some("line-199"));
    }
}

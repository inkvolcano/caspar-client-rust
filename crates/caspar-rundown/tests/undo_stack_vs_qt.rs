//! `UndoStack` against Qt's own `QUndoStack` (item 354).
//!
//! Random scripts of push / undo / redo / setUndoLimit / clear run on
//! [`UndoStack`] and on a `QUndoStack` holding commands built like the
//! original's `TreeSnapshotCommand` (`oracle/undo_stack`). After every op the
//! state a restore went to, the count, the index, the limit, canUndo/canRedo
//! and the Undo/Redo texts must agree.
//!
//! CI replays `tests/golden/undo_stack_vs_qt.{script,transcript}`, which
//! `oracle/undo_stack/build.sh` writes with Qt; that script also runs the
//! ignored `live` test on fresh random scripts:
//!
//! ```text
//! UNDO_STACK_ORACLE=oracle/undo_stack/build/undo_stack_oracle \
//! UNDO_STACK_CASES=2000 UNDO_STACK_SEED=354 \
//!   cargo test -p caspar-rundown --test undo_stack_vs_qt live -- --ignored
//! ```

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use caspar_rundown::undo::{UndoStack, UndoStep};

const GOLDEN_SEED: u64 = 0x354_2026_1210;
const GOLDEN_CASES: usize = 60;

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

const LABELS: [&str; 8] = [
    "Add Item",
    "Remove Items",
    "Paste Items",
    "Move Up",
    "Group Items",
    "Edit Opening titles",
    "Edit",
    "Drag & Drop",
];

/// One case: a few hundred ops, starting from a fresh stack (`clear` and a
/// limit first, as each `RundownTreeBaseWidget` starts with its own stack).
fn script(rng: &mut Rng, cases: usize) -> String {
    let mut out = String::new();
    for _ in 0..cases {
        out.push_str("clear\n");
        let limit = match rng.below(4) {
            0 => 0i64,
            1 => -(rng.below(3) as i64) - 1,
            2 => 50,
            _ => rng.below(6) as i64 + 1,
        };
        out.push_str(&format!("limit {limit}\n"));
        for _ in 0..rng.below(60) {
            let line = match rng.below(10) {
                0..=3 => format!("push {}", LABELS[rng.below(LABELS.len() as u64) as usize]),
                4..=6 => "undo".to_string(),
                7..=8 => "redo".to_string(),
                _ => format!("limit {}", rng.below(8)),
            };
            out.push_str(&line);
            out.push('\n');
        }
    }
    out
}

/// The oracle's transcript format, from the Rust stack.
fn replay(script: &str) -> String {
    let mut stack: UndoStack<i32> = UndoStack::new();
    let mut state = 0;
    let mut next = 1;
    let mut out = String::new();
    for line in script.lines() {
        if line.is_empty() {
            continue;
        }
        let mut restored = None;
        if let Some(label) = line.strip_prefix("push ") {
            let before = state;
            state = next;
            next += 1;
            stack.push(UndoStep {
                description: label.to_string(),
                before,
                after: state,
                before_keys: Vec::new(),
                after_keys: Vec::new(),
            });
        } else if line == "undo" {
            restored = stack.undo().copied();
        } else if line == "redo" {
            restored = stack.redo().copied();
        } else if let Some(n) = line.strip_prefix("limit ") {
            // `undoLimitChanged` hands the stack `toInt` of the setting;
            // below zero is no limit, as in Qt.
            stack.set_limit(UndoStack::<i32>::limit_from_setting(n));
        } else if line == "clear" {
            stack.clear();
        }
        if let Some(r) = restored {
            state = r;
        }
        out.push_str(&format!(
            "{line} => {} state={state} count={} index={} limit={} can={}{} text={}|{}\n",
            restored.map_or("-".to_string(), |r| r.to_string()),
            stack.count(),
            stack.index(),
            stack.limit(),
            u8::from(stack.can_undo()),
            u8::from(stack.can_redo()),
            stack.undo_text().unwrap_or(""),
            stack.redo_text().unwrap_or(""),
        ));
    }
    out
}

fn compare(expected: &str, actual: &str) {
    for (n, (e, a)) in expected.lines().zip(actual.lines()).enumerate() {
        assert_eq!(a, e, "line {} differs from Qt", n + 1);
    }
    assert_eq!(actual.lines().count(), expected.lines().count());
}

fn golden(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(name)
}

#[test]
fn the_golden_script_replays_like_qt() {
    let script = std::fs::read_to_string(golden("undo_stack_vs_qt.script")).unwrap();
    // The committed script is the one the seed makes: regenerate both files
    // with oracle/undo_stack/build.sh when the generator changes.
    assert_eq!(script, self::script(&mut Rng(GOLDEN_SEED), GOLDEN_CASES));
    let transcript = std::fs::read_to_string(golden("undo_stack_vs_qt.transcript")).unwrap();
    compare(&transcript, &replay(&script));
}

#[test]
#[ignore = "writes the golden script; run by oracle/undo_stack/build.sh"]
fn write_script() {
    let path = std::env::var("UNDO_STACK_WRITE_SCRIPT").expect("UNDO_STACK_WRITE_SCRIPT");
    std::fs::write(path, script(&mut Rng(GOLDEN_SEED), GOLDEN_CASES)).unwrap();
}

#[test]
#[ignore = "needs the Qt oracle; run by oracle/undo_stack/build.sh"]
fn live() {
    let oracle = std::env::var("UNDO_STACK_ORACLE").expect("UNDO_STACK_ORACLE");
    let cases = std::env::var("UNDO_STACK_CASES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(2000);
    let seed = std::env::var("UNDO_STACK_SEED")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(354);
    let script = script(&mut Rng(seed), cases);
    let mut child = Command::new(oracle)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let input = script.clone();
    let writer = std::thread::spawn(move || stdin.write_all(input.as_bytes()));
    let output = child.wait_with_output().unwrap();
    writer.join().unwrap().unwrap();
    let transcript = String::from_utf8(output.stdout).unwrap();
    compare(&transcript, &replay(&script));
    println!("{cases} cases, seed {seed}: same as Qt");
}

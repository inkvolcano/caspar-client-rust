//! File > Open Rundown and File > New Rundown in the real window, a thousand
//! times, on a rundown with a row of every item type (137 rows).
//!
//! The window still hosts one rundown tab (`host::one_rundown`), where Close
//! Rundown leaves the last tab alone as the original does and New Rundown
//! closes the open rundown and starts an empty one. Opening and closing many
//! tabs is `tabs.rs`, on the tabs workspace itself.

use caspar_leaks::window::Window;
use caspar_leaks::{cycle, cycles, Limits, Scenario};
use caspar_ui::menu::Command;

const EVERY_TYPE: &str =
    include_str!("../../../crates/caspar-commands/tests/compat/rundowns/everything.xml");

struct OpenClose {
    window: Window,
    file: std::path::PathBuf,
}

impl OpenClose {
    fn rows(&mut self) -> usize {
        self.window
            .app()
            .hosted()
            .rundown
            .model
            .rundown()
            .tree()
            .len()
    }
}

impl Scenario for OpenClose {
    fn cycle(&mut self, n: usize) {
        self.window.answer_file_dialog(&self.file);
        self.window.command(Command::OpenRundown);
        self.window.frames(2);
        if n == 0 {
            assert!(
                self.rows() > 20,
                "the rundown opened with {} rows",
                self.rows()
            );
        }
        self.window.command(Command::NewRundown);
        self.window.frames(2);
        if n == 0 {
            assert_eq!(self.rows(), 0, "the rundown closed");
        }
    }

    fn settle(&mut self) -> Option<usize> {
        self.window.frames(2);
        Some(self.window.textures())
    }
}

#[test]
fn opening_and_closing_a_rundown_gives_everything_back() {
    let window = Window::open();
    assert!(window_has_database(&window));
    let file = window.write_file("every-type.xml", EVERY_TYPE);
    let mut scenario = OpenClose { window, file };
    cycle(
        "shell-open-close-rundown",
        cycles(),
        Limits::default(),
        &mut scenario,
    );
}

fn window_has_database(window: &Window) -> bool {
    window.home().join("Database.s3db").exists()
}

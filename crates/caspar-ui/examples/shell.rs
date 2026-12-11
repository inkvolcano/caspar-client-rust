//! Opens the shell with configuration rows given on the command line, on top
//! of the new-database defaults, to look at a layout or theme without a
//! database. The rundown starts with a few example rows:
//!
//! ```text
//! cargo run -p caspar-ui --example shell -- Theme=Light PanelSpan_Library=1
//! ```
//!
//! `--run=<Command>` runs a menu command once the window is up, as if it was
//! picked from the menu (`--run=Settings`, `--run=About`); the screenshot
//! sweep in tools/a11y/sweep.sh opens dialogs this way.

use caspar_ui::menu::{menu_bar, Command, Entry};

fn commands(entries: &[Entry], out: &mut Vec<Command>) {
    for entry in entries {
        match entry {
            Entry::Action { command, .. } => out.push(*command),
            Entry::Submenu { entries, .. } => commands(entries, out),
            _ => {}
        }
    }
}

fn main() -> Result<(), caspar_renderer::Error> {
    let mut config = caspar_ui::config::Config::schema_defaults();
    let mut all = Vec::new();
    for menu in menu_bar() {
        commands(&menu.entries, &mut all);
    }
    let mut start_commands = Vec::new();
    for arg in std::env::args().skip(1) {
        if let Some(name) = arg.strip_prefix("--run=") {
            match all.iter().find(|c| format!("{c:?}") == name) {
                Some(command) => start_commands.push(*command),
                None => eprintln!("no menu command {name}"),
            }
        } else if let Some((name, value)) = arg.split_once('=') {
            config.set(name, value);
        }
    }
    caspar_ui::run(caspar_ui::Options {
        config: Some(config),
        demo: true,
        start_commands,
        ..Default::default()
    })
}

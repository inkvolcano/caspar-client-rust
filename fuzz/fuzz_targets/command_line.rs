//! The client's command line (`parseCommandLine` with `QCommandLineParser`'s
//! rules, after `QApplication` took its own options out), on any arguments
//! the OS may hand over. The parser is included from caspar-client as it is;
//! that crate is a binary, and the file uses nothing outside std off
//! Windows.
//!
//! Besides "no panic": the result does not depend on arguments after a
//! `--version`/`--help` decision only, values come from the arguments, and
//! an argument list without dashes is a normal start.
#![no_main]

/// What caspar-client's main.rs imports from caspar-ui for the file below.
const APPLICATION_NAME: &str = "CasparCG Client";

#[allow(dead_code)]
#[path = "../../crates/caspar-client/src/command_line.rs"]
mod command_line;

use command_line::{parse, CommandLineArgs, Parsed};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let text = String::from_utf8_lossy(data);
    let args: Vec<String> = text.split('\0').map(str::to_string).collect();
    let stripped = command_line::strip_qt_arguments(&args);
    assert!(stripped.len() <= args.len(), "stripping added arguments");
    let _ = command_line::help_text("caspar-client");
    let _ = command_line::version_text("2.3.1.0");
    let parsed = parse(&args);
    assert_eq!(parse(&args), parsed);
    match &parsed {
        Parsed::Ok(found) => {
            for value in [&found.rundown, &found.sqlitepath].into_iter().flatten() {
                assert!(
                    args.iter().any(|a| a.contains(value.as_str())),
                    "{value:?} is in no argument"
                );
            }
        }
        Parsed::Error(message) => assert!(!message.is_empty()),
        Parsed::Version | Parsed::Help => {}
    }
    if args.iter().all(|a| !a.starts_with('-')) {
        assert_eq!(parsed, Parsed::Ok(CommandLineArgs::default()));
    }
});

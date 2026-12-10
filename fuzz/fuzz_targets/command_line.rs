//! The client's command line (`parseCommandLine` with `QCommandLineParser`'s
//! rules), on any arguments the OS may hand over. The parser is included from
//! caspar-client as it is; that crate is a binary.
//!
//! Besides "no panic": the result does not depend on arguments after a
//! `--version`/`--help` decision only, values come from the arguments, and
//! an argument list without dashes is a normal start.
#![no_main]

#[allow(dead_code)]
#[path = "../../crates/caspar-client/src/command_line.rs"]
mod command_line;

use command_line::{parse, CommandLineArgs, Parsed};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let text = String::from_utf8_lossy(data);
    let args: Vec<String> = text.split('\0').map(str::to_string).collect();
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

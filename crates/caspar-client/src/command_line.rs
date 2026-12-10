//! The command line of `src/Shell/Main.cpp` (`parseCommandLine`).
//!
//! Kept free of other crates so `fuzz/fuzz_targets/command_line.rs` can
//! include this file as it is.

/// `CommandLineArgs`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CommandLineArgs {
    pub rundown: Option<String>,
    pub sqlitepath: Option<String>,
    pub dbmemory: bool,
    pub fullscreen: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Parsed {
    Ok(CommandLineArgs),
    Error(String),
    Version,
    Help,
}

/// The options of `parseCommandLine`, in its order and wording.
pub const HELP: &str = "Options:
  -?, -h, --help               Displays help on commandline options.
  --help-all                   Displays help including Qt specific options.
  -v, --version                Displays version information.
  -f, --fullscreen             Start application in fullscreen.
  -m, --dbmemory               Use SQLite in memory database.
  -r, --rundown <rundown>      The rundown path.
  -t, --sqlitepath <sqlitepath>  The SQLite database path.
";

/// `parseCommandLine`, with `QCommandLineParser`'s rules: short options take
/// their value from the next argument or glued on (`-rfile`), long ones from
/// the next argument or after `=`; an unknown option is an error.
pub fn parse(args: &[String]) -> Parsed {
    let mut out = CommandLineArgs::default();
    let mut help = false;
    let mut version = false;
    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        i += 1;
        let (name, inline): (&str, Option<String>) = if let Some(long) = arg.strip_prefix("--") {
            match long.split_once('=') {
                Some((n, v)) => (n, Some(v.to_string())),
                None => (long, None),
            }
        } else if let Some(short) = arg.strip_prefix('-') {
            if short.is_empty() {
                continue;
            }
            let (head, rest) = short.split_at(short.chars().next().map_or(0, char::len_utf8));
            (head, (!rest.is_empty()).then(|| rest.to_string()))
        } else {
            // Positional arguments are not declared; Qt ignores them.
            continue;
        };
        let mut value = || -> Result<String, String> {
            if let Some(v) = inline.clone() {
                return Ok(v);
            }
            if i < args.len() {
                i += 1;
                return Ok(args[i - 1].clone());
            }
            Err(format!("Missing value after '{arg}'."))
        };
        match name {
            "f" | "fullscreen" => out.fullscreen = true,
            "m" | "dbmemory" => out.dbmemory = true,
            "r" | "rundown" => match value() {
                Ok(v) => out.rundown = Some(v),
                Err(e) => return Parsed::Error(e),
            },
            "t" | "sqlitepath" => match value() {
                Ok(v) => out.sqlitepath = Some(v),
                Err(e) => return Parsed::Error(e),
            },
            "h" | "?" | "help" | "help-all" => help = true,
            "v" | "version" => version = true,
            other => return Parsed::Error(format!("Unknown option '{other}'.")),
        }
    }
    // Qt checks version before help.
    if version {
        Parsed::Version
    } else if help {
        Parsed::Help
    } else {
        Parsed::Ok(out)
    }
}

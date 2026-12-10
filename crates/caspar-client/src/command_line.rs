//! The command line of `src/Shell/Main.cpp`: `parseCommandLine` over
//! `QCommandLineParser`, after `QApplication` has taken its own options out
//! of `argv`.
//!
//! Everything here is checked against the original by
//! `oracle/command_line/build.sh`, which runs Main.cpp's `parseCommandLine`
//! and the `switch` after it unchanged against Qt 6.4 and writes
//! `tests/golden/command_line.txt`; `tests/command_line.rs` runs the real
//! binary over the same cases.

/// `CommandLineArgs`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CommandLineArgs {
    pub rundown: Option<String>,
    pub sqlitepath: Option<String>,
    pub dbmemory: bool,
    pub fullscreen: bool,
}

/// `CommandLineParseResult`, with the error text of `parser.errorText()`.
#[derive(Debug, PartialEq, Eq)]
pub enum Parsed {
    Ok(CommandLineArgs),
    Error(String),
    Version,
    Help,
}

/// One `QCommandLineOption`: its names and value name.
struct OptionDef {
    names: &'static [&'static str],
    value_name: &'static str,
    description: &'static str,
}

/// `addHelpOption` (`-?` on Windows only), `addVersionOption` and the four
/// options of `parseCommandLine`, in that order.
const OPTIONS: &[OptionDef] = &[
    OptionDef {
        #[cfg(windows)]
        names: &["?", "h", "help"],
        #[cfg(not(windows))]
        names: &["h", "help"],
        value_name: "",
        description: "Displays help on commandline options.",
    },
    OptionDef {
        names: &["help-all"],
        value_name: "",
        description: "Displays help including Qt specific options.",
    },
    OptionDef {
        names: &["v", "version"],
        value_name: "",
        description: "Displays version information.",
    },
    OptionDef {
        names: &["f", "fullscreen"],
        value_name: "",
        description: "Start application in fullscreen.",
    },
    OptionDef {
        names: &["m", "dbmemory"],
        value_name: "",
        description: "Use SQLite in memory database.",
    },
    OptionDef {
        names: &["r", "rundown"],
        value_name: "rundown",
        description: "The rundown path.",
    },
    OptionDef {
        names: &["t", "sqlitepath"],
        value_name: "sqlitepath",
        description: "The SQLite database path.",
    },
];

fn find(name: &str) -> Option<usize> {
    OPTIONS.iter().position(|o| o.names.contains(&name))
}

/// What `QCommandLineParser::parse` found.
#[derive(Default)]
struct Found {
    /// Option offsets, in the order they were seen (`optionNames`).
    set: Vec<usize>,
    /// Values per option offset (`optionValuesHash`).
    values: Vec<(usize, String)>,
    unknown: Vec<String>,
    error_text: Option<String>,
}

impl Found {
    fn register(&mut self, name: &str) -> bool {
        match find(name) {
            Some(offset) => {
                self.set.push(offset);
                true
            }
            None => {
                self.unknown.push(name.to_string());
                false
            }
        }
    }

    fn is_set(&self, name: &str) -> bool {
        find(name).is_some_and(|offset| self.set.contains(&offset))
    }

    /// `QCommandLineParser::value`: the last value given.
    fn value(&self, name: &str) -> Option<String> {
        let offset = find(name)?;
        self.values
            .iter()
            .rev()
            .find(|(o, _)| *o == offset)
            .map(|(_, v)| v.clone())
    }

    /// `QCommandLineParser::errorText`.
    fn error_text(&self) -> String {
        if let Some(text) = &self.error_text {
            return text.clone();
        }
        match self.unknown.as_slice() {
            [] => String::new(),
            [one] => format!("Unknown option '{one}'."),
            many => format!("Unknown options: {}.", many.join(", ")),
        }
    }

    /// `QCommandLineParserPrivate::parseOptionValue`.
    fn parse_option_value(
        &mut self,
        name: &str,
        argument: &str,
        args: &[String],
        i: &mut usize,
    ) -> bool {
        let Some(offset) = find(name) else {
            return true;
        };
        let assign = argument.find('=');
        if !OPTIONS[offset].value_name.is_empty() {
            match assign {
                None => {
                    *i += 1;
                    match args.get(*i) {
                        Some(value) => self.values.push((offset, value.clone())),
                        None => {
                            self.error_text = Some(format!("Missing value after '{argument}'."));
                            return false;
                        }
                    }
                }
                Some(at) => self.values.push((offset, argument[at + 1..].to_string())),
            }
        } else if let Some(at) = assign {
            self.error_text = Some(format!("Unexpected value after '{}'.", &argument[..at]));
            return false;
        }
        true
    }
}

/// `QCommandLineParserPrivate::parse` in its defaults
/// (`ParseAsCompactedShortOptions`, `ParseAsOptions`). `args` leaves out the
/// program name. Returns whether there was no error.
fn qt_parse(args: &[String], found: &mut Found) -> bool {
    let mut error = false;
    let mut force_positional = false;
    let mut i = 0;
    while i < args.len() {
        let argument = &args[i];
        if force_positional {
            // Positional; this client declares none and reads none.
        } else if let Some(long) = argument.strip_prefix("--") {
            if !long.is_empty() {
                // QString::section('=', 0, 0)
                let name = long.split('=').next().unwrap_or("");
                if found.register(name) {
                    if !found.parse_option_value(name, argument, args, &mut i) {
                        error = true;
                    }
                } else {
                    error = true;
                }
            } else {
                force_positional = true;
            }
        } else if argument.starts_with('-') {
            // QString counts UTF-16 units; one option name per unit. A
            // character outside the BMP is never an option name, so
            // treating it as one unknown name only changes how an already
            // failing error message spells it.
            let chars: Vec<char> = argument.chars().collect();
            if chars.len() == 1 {
                // A single dash ("stdin") is positional.
                i += 1;
                continue;
            }
            let mut option_name = String::new();
            let mut value_found = false;
            let mut pos = 1;
            while pos < chars.len() {
                option_name = chars[pos].to_string();
                if !found.register(&option_name) {
                    error = true;
                } else {
                    let offset = find(&option_name).expect("registered");
                    if !OPTIONS[offset].value_name.is_empty() {
                        if pos + 1 < chars.len() {
                            if chars[pos + 1] == '=' {
                                pos += 1;
                            }
                            found
                                .values
                                .push((offset, chars[pos + 1..].iter().collect()));
                            value_found = true;
                        }
                        break;
                    }
                    if pos + 1 < chars.len() && chars[pos + 1] == '=' {
                        break;
                    }
                }
                pos += 1;
            }
            if !value_found && !found.parse_option_value(&option_name, argument, args, &mut i) {
                error = true;
            }
        }
        // Anything else is a positional argument, which is ignored.
        i += 1;
    }
    !error
}

/// `parseCommandLine`. `args` are the arguments after the program name, as
/// `QApplication` left them ([`strip_qt_arguments`]).
pub fn parse(args: &[String]) -> Parsed {
    let mut found = Found::default();
    if !qt_parse(args, &mut found) {
        return Parsed::Error(found.error_text());
    }
    if found.is_set("version") {
        return Parsed::Version;
    }
    // Only "help": --help-all is a different option, and parse() (unlike
    // process()) does nothing with it, so the client starts normally.
    if found.is_set("help") {
        return Parsed::Help;
    }
    let mut out = CommandLineArgs::default();
    if found.is_set("rundown") {
        out.rundown = found.value("rundown");
    }
    out.fullscreen = found.is_set("fullscreen");
    out.dbmemory = found.is_set("dbmemory");
    if found.is_set("sqlitepath") {
        out.sqlitepath = found.value("sqlitepath");
    }
    Parsed::Ok(out)
}

/// `QCommandLineParserPrivate::helpText(false)`. `program` is the first
/// argument as given.
pub fn help_text(program: &str) -> String {
    let names: Vec<String> = OPTIONS
        .iter()
        .map(|o| {
            let mut s = o
                .names
                .iter()
                .map(|n| {
                    let dashes = if n.chars().count() == 1 { "-" } else { "--" };
                    format!("{dashes}{n}")
                })
                .collect::<Vec<_>>()
                .join(", ");
            if !o.value_name.is_empty() {
                s.push_str(&format!(" <{}>", o.value_name));
            }
            s
        })
        .collect();
    let width = names
        .iter()
        .map(|n| n.chars().count())
        .max()
        .unwrap_or(0)
        .saturating_add(1)
        .min(50);
    let mut text = format!("Usage: {program} [options]\n\nOptions:\n");
    for (name, option) in names.iter().zip(OPTIONS) {
        // Every description is shorter than one line (wrapText's 79
        // columns less the name column), so none is wrapped.
        text.push_str(&format!("  {name:<width$} {}\n", option.description));
    }
    text
}

/// `QCommandLineParser::showVersion`'s text: application name and version.
pub fn version_text(application_version: &str) -> String {
    format!(
        "{} {application_version}\n",
        caspar_ui::shell::APPLICATION_NAME
    )
}

/// The options `QApplication` takes out of `argv` before anything else sees
/// them (`QCoreApplicationPrivate::processCommandLineArguments`,
/// `QGuiApplicationPrivate::createPlatformIntegration`, the xcb platform
/// plugin, `QGuiApplicationPrivate::init` and
/// `QApplicationPrivate::process_cmdline`, in that order). They are dropped
/// here, so a start script written for the C++ client (`-style fusion`,
/// `-platform xcb`, ...) still starts this one; what they did to Qt has no
/// counterpart here.
pub fn strip_qt_arguments(args: &[String]) -> Vec<String> {
    strip_qt_arguments_on(args, &std::env::var("QT_QPA_PLATFORM").unwrap_or_default())
}

/// [`strip_qt_arguments`] with `QT_QPA_PLATFORM` given: which platform
/// plugin Qt would load decides whether -geometry, -title, -icon and the
/// xcb plugin's own options are Qt's.
pub fn strip_qt_arguments_on(args: &[String], qpa_platform: &str) -> Vec<String> {
    let mut platform = qpa_platform.to_string();
    if platform.is_empty() && cfg!(all(unix, not(target_os = "macos"))) {
        platform = "xcb".into();
    }

    // QCoreApplicationPrivate::processCommandLineArguments
    let args = filter(args, |arg, next| {
        if arg.starts_with("-qmljsdebugger=") {
            Take::One
        } else if arg == "-qmljsdebugger" && next {
            Take::Two
        } else {
            Take::Keep
        }
    });

    // QGuiApplicationPrivate::createPlatformIntegration. These take the
    // next argument even when there is none.
    let mut out = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let raw = &args[i];
        let Some(arg) = dashed(raw) else {
            out.push(raw.clone());
            i += 1;
            continue;
        };
        let xcb = platform.starts_with("xcb");
        match arg {
            "-platform" => {
                i += 1;
                if let Some(name) = args.get(i) {
                    platform = name.clone();
                }
            }
            "-platformpluginpath"
            | "-platformtheme"
            | "-qwindowgeometry"
            | "-qwindowtitle"
            | "-qwindowicon" => i += 1,
            "-geometry" | "-title" | "-icon" if xcb => i += 1,
            _ => out.push(raw.clone()),
        }
        i += 1;
    }

    // QXcbIntegration's own options, when the platform is xcb.
    let args = if cfg!(all(unix, not(target_os = "macos"))) && platform.starts_with("xcb") {
        filter(&out, |arg, next| match arg {
            "-display" | "-name" | "-visual" if next => Take::Two,
            "-nograb" | "-dograb" => Take::One,
            _ => Take::Keep,
        })
    } else {
        out
    };

    // QGuiApplicationPrivate::init
    let args = {
        let mut out = Vec::new();
        let mut i = 0;
        while i < args.len() {
            let raw = &args[i];
            let Some(arg) = dashed(raw) else {
                out.push(raw.clone());
                i += 1;
                continue;
            };
            let next = i + 1 < args.len();
            match arg {
                "-plugin" => i += 1,
                "-reverse" | "-testability" => {}
                "-session" | "-style" if next => i += 1,
                a if a.starts_with("-style=") => {}
                a if cfg!(target_os = "macos") && a.starts_with("-psn_") => {}
                _ => out.push(raw.clone()),
            }
            i += 1;
        }
        out
    };

    // QApplicationPrivate::process_cmdline
    filter(&args, |arg, next| {
        if arg == "-qdevel" || arg == "-qdebug" || arg == "-widgetcount" {
            Take::One
        } else if arg == "-stylesheet" && next {
            Take::Two
        } else if arg.starts_with("-stylesheet=") {
            Take::One
        } else {
            Take::Keep
        }
    })
}

enum Take {
    Keep,
    One,
    Two,
}

/// An argument Qt's loops look at: it starts with '-', and "--x" reads as
/// "-x".
fn dashed(raw: &str) -> Option<&str> {
    if !raw.starts_with('-') {
        return None;
    }
    Some(if raw.starts_with("--") {
        &raw[1..]
    } else {
        raw
    })
}

/// One of Qt's `argv` loops: `rule(arg, has_next)` keeps the argument,
/// drops it, or drops it and the one after.
fn filter(args: &[String], rule: impl Fn(&str, bool) -> Take) -> Vec<String> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let raw = &args[i];
        let take = match dashed(raw) {
            Some(arg) => rule(arg, i + 1 < args.len()),
            None => Take::Keep,
        };
        match take {
            Take::Keep => out.push(raw.clone()),
            Take::One => {}
            Take::Two => i += 1,
        }
        i += 1;
    }
    out
}

/// `showParserMessage`: standard output for help and version, standard
/// error otherwise. On Windows the client has no console, and Qt then shows
/// the text in a message box (unless the standard handles were handed to it,
/// as a script redirecting the output does).
pub fn show_message(text: &str, usage: bool) {
    #[cfg(windows)]
    if windows::display_message_box() {
        windows::message_box(text, usage);
        return;
    }
    use std::io::Write;
    if usage {
        let mut out = std::io::stdout();
        let _ = out.write_all(text.as_bytes());
        let _ = out.flush();
    } else {
        let mut err = std::io::stderr();
        let _ = err.write_all(text.as_bytes());
    }
}

#[cfg(windows)]
mod windows {
    use windows_sys::Win32::System::Console::GetConsoleWindow;
    use windows_sys::Win32::System::Threading::{
        GetStartupInfoW, STARTF_USESTDHANDLES, STARTUPINFOW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, MB_ICONERROR, MB_ICONINFORMATION, MB_OK, MB_SETFOREGROUND, MB_TOPMOST,
    };

    /// `displayMessageBox`.
    pub fn display_message_box() -> bool {
        // SAFETY: plain Win32 queries; STARTUPINFOW is zeroed and sized.
        unsafe {
            if !GetConsoleWindow().is_null() {
                return false;
            }
            let mut info: STARTUPINFOW = std::mem::zeroed();
            info.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
            GetStartupInfoW(&mut info);
            info.dwFlags & STARTF_USESTDHANDLES == 0
        }
    }

    pub fn message_box(text: &str, usage: bool) {
        let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
        let text = wide(text);
        let title = wide(caspar_ui::shell::APPLICATION_NAME);
        let flags = MB_OK
            | MB_TOPMOST
            | MB_SETFOREGROUND
            | if usage {
                MB_ICONINFORMATION
            } else {
                MB_ICONERROR
            };
        // SAFETY: both strings are NUL-terminated UTF-16 that outlive the call.
        unsafe {
            MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), flags);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(args: &[&str]) -> Parsed {
        parse(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>())
    }

    fn s(args: &[&str]) -> Vec<String> {
        strip_qt_arguments(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn compacted_short_options() {
        let Parsed::Ok(args) = p(&["-fmr", "x.xml"]) else {
            panic!()
        };
        assert!(args.fullscreen && args.dbmemory);
        assert_eq!(args.rundown.as_deref(), Some("x.xml"));
        assert_eq!(
            p(&["-fullscreen"]),
            Parsed::Error("Unknown options: u, l, l, s, c.".into())
        );
    }

    #[test]
    fn help_all_starts_normally() {
        assert_eq!(p(&["--help-all"]), Parsed::Ok(CommandLineArgs::default()));
    }

    #[test]
    fn help_is_aligned_like_qt() {
        let text = help_text("caspar-client");
        assert!(text.contains("\n  -t, --sqlitepath <sqlitepath>  The SQLite database path.\n"));
        assert!(text.contains("\n  -v, --version                  Displays version information.\n"));
    }

    #[test]
    fn qt_options_are_taken_out() {
        assert_eq!(
            s(&[
                "-style",
                "fusion",
                "-f",
                "--reverse",
                "-stylesheet=a.qss",
                "-platform"
            ]),
            vec!["-f".to_string()]
        );
        // -style with nothing after it is left for the parser.
        assert_eq!(s(&["-style"]), vec!["-style".to_string()]);
    }
}

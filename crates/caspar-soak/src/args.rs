//! The command line.

use std::path::PathBuf;
use std::time::Duration;

use crate::soak::Config;

/// The `--help` text.
pub const USAGE: &str = "\
caspar-soak: run the client against a fake CasparCG server and check that
memory, threads, handles and AMCP latency do not grow.

Usage:
  caspar-soak [options]
  caspar-soak fake-server --osc-port <port> [--stats <file>]
  caspar-soak window --client <caspar-client> [window options]  (see README.md)

Options:
  --duration <d>   how long to run (default 1h)
  --warmup <d>     left out of the growth checks (default 5m, at most a quarter of the run)
  --sample <d>     how often to sample (default 10s)
  --probe <d>      how often to time an AMCP round trip (default 250ms)
  --gpi <d>        how often the GPI box toggles an input (default 2s)
  --refresh <d>    how often the Library is refreshed (default 30s)
  --csv <file>     write every sample to a CSV file
  --summary <file> write the verdict as Markdown (for $GITHUB_STEP_SUMMARY)
  --quiet          no line per sample

Durations are a number and a unit: 250ms, 90s, 10m, 8h.
";

/// What the command line asks for.
#[derive(Debug)]
pub enum Action {
    /// Run a soak with this set-up.
    Soak(Box<Config>),
    /// `fake-server`: be the fake CasparCG server the soak starts.
    FakeServer {
        /// Where the fake server sends its OSC.
        osc_port: u16,
        /// Where it writes its command counts every 2 s.
        stats: Option<PathBuf>,
    },
    /// `window`: soak the whole window (see [`crate::window`]).
    Window(Box<crate::window::WindowConfig>),
    /// `--help`: print [`USAGE`].
    Help,
}

/// The longest duration [`parse_duration`] takes: a year.
const MAX_DURATION_S: f64 = 365.0 * 24.0 * 3600.0;

/// `90s`, `10m`, `8h`, `250ms`, or parts of them one after another:
/// `5h30m`, `1m30s`. A bare number is seconds.
pub fn parse_duration(text: &str) -> Result<Duration, String> {
    let text = text.trim();
    let mut rest = text;
    let mut seconds = 0.0;
    while !rest.is_empty() {
        let split = rest
            .find(|c: char| !c.is_ascii_digit() && c != '.')
            .unwrap_or(rest.len());
        let (number, after) = rest.split_at(split);
        let number: f64 = number
            .parse()
            .map_err(|_| format!("not a duration: {text:?}"))?;
        let unit_len = after
            .find(|c: char| c.is_ascii_digit() || c == '.')
            .unwrap_or(after.len());
        let (unit, next) = after.split_at(unit_len);
        // A bare number only on its own: "5h30" is a typo, not 5 h 30 s.
        if unit.is_empty() && rest.len() != text.len() {
            return Err(format!("a unit is missing in {text:?}: use ms, s, m or h"));
        }
        seconds += match unit {
            "ms" => number / 1000.0,
            "s" | "" => number,
            "m" => number * 60.0,
            "h" => number * 3600.0,
            _ => return Err(format!("unknown unit in {text:?}: use ms, s, m or h")),
        };
        rest = next;
    }
    if seconds.is_nan() || seconds <= 0.0 {
        return Err(format!("a duration must be more than zero: {text:?}"));
    }
    // A year at most: a longer one may not fit an `Instant` once added to
    // now (signed seconds), and no soak runs that long.
    if seconds > MAX_DURATION_S {
        return Err(format!("a duration of at most a year (8760h): {text:?}"));
    }
    Ok(Duration::from_secs_f64(seconds))
}

/// Reads the command line (without the program name). `program` is this
/// executable, started again as the fake server.
pub fn parse(arguments: &[String], program: PathBuf) -> Result<Action, String> {
    let mut rest = arguments.iter();
    if arguments.first().map(String::as_str) == Some("fake-server") {
        rest.next();
        let mut osc_port = None;
        let mut stats = None;
        while let Some(flag) = rest.next() {
            match flag.as_str() {
                "--stats" => {
                    stats = Some(PathBuf::from(rest.next().ok_or("--stats needs a file")?))
                }
                "--osc-port" => {
                    osc_port = Some(
                        rest.next()
                            .and_then(|p| p.parse().ok())
                            .ok_or("--osc-port needs a port")?,
                    )
                }
                other => return Err(format!("unknown option {other}")),
            }
        }
        return Ok(Action::FakeServer {
            osc_port: osc_port.ok_or("--osc-port is required")?,
            stats,
        });
    }
    if arguments.first().map(String::as_str) == Some("window") {
        rest.next();
        return crate::window::parse_args(rest.as_slice(), program)
            .map(|c| Action::Window(Box::new(c)));
    }

    let mut config = Config::new(Duration::from_secs(3600), program);
    let mut warmup = None;
    while let Some(flag) = rest.next() {
        let mut value = || rest.next().ok_or(format!("{flag} needs a value"));
        match flag.as_str() {
            "-h" | "--help" => return Ok(Action::Help),
            "--duration" => config.duration = parse_duration(value()?)?,
            "--warmup" => warmup = Some(parse_duration(value()?)?),
            "--sample" => config.sample_every = parse_duration(value()?)?,
            "--probe" => config.probe_every = parse_duration(value()?)?,
            "--gpi" => config.gpi_every = parse_duration(value()?)?,
            "--refresh" => config.refresh_every = parse_duration(value()?)?,
            "--csv" => config.csv = Some(PathBuf::from(value()?)),
            "--summary" => config.summary = Some(PathBuf::from(value()?)),
            "--quiet" => config.verbose = false,
            other => return Err(format!("unknown option {other}\n\n{USAGE}")),
        }
    }
    let default_warmup = Duration::from_secs_f64(config.limits.warmup_s);
    let warmup = warmup.unwrap_or(default_warmup).min(config.duration / 4);
    config.limits.warmup_s = warmup.as_secs_f64();
    Ok(Action::Soak(Box::new(config)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn durations() {
        assert_eq!(parse_duration("250ms"), Ok(Duration::from_millis(250)));
        assert_eq!(parse_duration("90s"), Ok(Duration::from_secs(90)));
        assert_eq!(parse_duration("10m"), Ok(Duration::from_secs(600)));
        assert_eq!(parse_duration("8h"), Ok(Duration::from_secs(8 * 3600)));
        assert_eq!(parse_duration("1.5h"), Ok(Duration::from_secs(5400)));
        assert!(parse_duration("0s").is_err());
        assert!(parse_duration("ten").is_err());
        assert!(parse_duration("5d").is_err());
        // The window soak workflow's default.
        assert_eq!(
            parse_duration("5h30m"),
            Ok(Duration::from_secs(5 * 3600 + 1800))
        );
        assert_eq!(parse_duration("1m30s"), Ok(Duration::from_secs(90)));
        assert_eq!(parse_duration("90"), Ok(Duration::from_secs(90)));
        assert!(parse_duration("5h30").is_err());
        assert!(parse_duration("").is_err());
        assert!(parse_duration("99999999999999999999").is_err());
        assert!(parse_duration("99999999999999999999h1s").is_err());
        // Fits a Duration but not an Instant once added to now.
        assert!(parse_duration("9999999999999999999").is_err());
        assert!(parse_duration("2600000000000000h").is_err());
        assert!(parse_duration("8761h").is_err());
        assert_eq!(
            parse_duration("8760h"),
            Ok(Duration::from_secs(8760 * 3600))
        );
    }

    #[test]
    fn the_warmup_is_at_most_a_quarter_of_the_run() {
        let Ok(Action::Soak(config)) = parse(&strings(&["--duration", "2m"]), "x".into()) else {
            panic!()
        };
        assert_eq!(config.limits.warmup_s, 30.0);
        let Ok(Action::Soak(config)) = parse(&strings(&["--duration", "8h"]), "x".into()) else {
            panic!()
        };
        assert_eq!(config.limits.warmup_s, 300.0);
        assert_eq!(config.duration, Duration::from_secs(8 * 3600));
    }

    #[test]
    fn the_fake_server_needs_its_port() {
        assert!(matches!(
            parse(&strings(&["fake-server", "--osc-port", "6250"]), "x".into()),
            Ok(Action::FakeServer {
                osc_port: 6250,
                stats: None
            })
        ));
        assert!(parse(&strings(&["fake-server"]), "x".into()).is_err());
        assert!(parse(&strings(&["--bogus"]), "x".into()).is_err());
    }
}

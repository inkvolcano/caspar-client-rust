//! `Common/ReferenceCaptureRules.h`: where "From Preview" takes an item's
//! reference picture from (build 298).
//!
//! Stands in for `caspar_common::reference_capture_rules` (wave-1 item 2).
//!
//! Two ways to get a frame of a server's preview channel: the channel's NDI
//! output, read with this client's own NDI receiver, or a still the server
//! writes into its media folder (`ADD <channel> IMAGE`), which this client
//! reads back. Automatic: NDI when the server's config declares an NDI output
//! on that channel, else the server still when the media folder is set, else
//! nothing - and say why.

use regex::Regex;
use std::cmp::Ordering;
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Setting {
    Automatic,
    Ndi,
    Server,
}

pub fn setting_from(text: &str) -> Setting {
    match text {
        "ndi" => Setting::Ndi,
        "server" => Setting::Server,
        _ => Setting::Automatic,
    }
}

pub fn setting_text(setting: Setting) -> &'static str {
    match setting {
        Setting::Ndi => "ndi",
        Setting::Server => "server",
        Setting::Automatic => "auto",
    }
}

/// What is known about one channel when the button is pressed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Situation {
    pub channel: i32,
    pub server: String,
    /// The server's casparcg.config could be read.
    pub config_read: bool,
    /// It has an `<ndi>` output on this channel.
    pub ndi_declared: bool,
    /// That output's `<name>`, empty when not set.
    pub ndi_name: String,
    /// NDI runtime here, and not a safe start.
    pub ndi_available: bool,
    /// The discovered NDI source it is, empty if not found.
    pub ndi_source: String,
    /// The server's media path, reachable from here.
    pub media_folder_set: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    None,
    Ndi,
    Server,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub route: Route,
    /// When `Route::None`: what is missing.
    pub why: String,
}

pub fn ndi_problem(s: &Situation) -> String {
    if !s.config_read {
        return format!(
            "the casparcg.config of {} cannot be read from here, so it is not known whether channel {} has an NDI output",
            s.server, s.channel
        );
    }
    if !s.ndi_declared {
        return format!(
            "channel {} of {} has no NDI output in its casparcg.config",
            s.channel, s.server
        );
    }
    if !s.ndi_available {
        return "NDI is not available here (no NDI runtime, or a safe start)".to_string();
    }
    if s.ndi_source.is_empty() {
        return if s.ndi_name.is_empty() {
            format!("channel {}'s NDI output has no name, so its source cannot be told apart from others", s.channel)
        } else {
            format!("no NDI source called {} is on the network", s.ndi_name)
        };
    }
    String::new()
}

pub fn server_problem(s: &Situation) -> String {
    if s.media_folder_set {
        String::new()
    } else {
        format!("no media folder is set for {} (Settings > Servers), so a still it writes cannot be read back", s.server)
    }
}

pub fn plan(setting: Setting, s: &Situation) -> Plan {
    let ndi = ndi_problem(s);
    let server = server_problem(s);
    let go = |route| Plan {
        route,
        why: String::new(),
    };
    let none = |why| Plan {
        route: Route::None,
        why,
    };

    match setting {
        Setting::Ndi => {
            if ndi.is_empty() {
                go(Route::Ndi)
            } else {
                none(ndi)
            }
        }
        Setting::Server => {
            if server.is_empty() {
                go(Route::Server)
            } else {
                none(server)
            }
        }
        Setting::Automatic => {
            if ndi.is_empty() {
                go(Route::Ndi)
            } else if server.is_empty() {
                go(Route::Server)
            } else {
                none(format!("{ndi}, and {server}."))
            }
        }
    }
}

/// The discovered source that is a channel's NDI output. NDI names a source
/// "MACHINE (name)"; the output's `<name>` is the part in brackets. An output
/// without a name is called "CasparCG" or "CasparCG <n>" by the server, which
/// is only used when exactly one such source is out there.
pub fn find_source(sources: &[String], ndi_name: &str) -> String {
    static BRACKET: OnceLock<Regex> = OnceLock::new();
    static UNNAMED: OnceLock<Regex> = OnceLock::new();
    // \s and \d as PCRE reads them without its Unicode option: ASCII only.
    let bracket = BRACKET
        .get_or_init(|| Regex::new(r"\(([^()]*)\)[ \t\n\x0B\x0C\r]*$").expect("a valid pattern"));
    let unnamed_pattern =
        UNNAMED.get_or_init(|| Regex::new(r"^CasparCG( [0-9]+)?$").expect("a valid pattern"));

    let mut unnamed: Vec<&String> = Vec::new();
    for source in sources {
        let inside = match bracket.captures(source) {
            Some(captures) => captures.get(1).map_or("", |m| m.as_str()).trim(),
            None => source.trim(),
        };
        if !ndi_name.is_empty()
            && qtcompat::compare_case_insensitive(inside, ndi_name.trim()) == Ordering::Equal
        {
            return source.clone();
        }
        if ndi_name.is_empty() && unnamed_pattern.is_match(inside) {
            unnamed.push(source);
        }
    }
    if ndi_name.is_empty() && unnamed.len() == 1 {
        unnamed[0].clone()
    } else {
        String::new()
    }
}

/// The still the server writes: a name nobody else would pick. CasparCG's
/// image consumer adds `.png`.
pub fn still_name(stamp: i64) -> String {
    format!("casparcg-client-reference-{stamp}")
}

pub fn still_command(channel: i32, name: &str) -> String {
    format!("ADD {channel} IMAGE {name}")
}

#[cfg(test)]
mod tests {
    //! Ported from `tools/test-referencecapture.cpp`.
    use super::*;

    fn list(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn reference_capture() {
        assert!(
            setting_from("") == Setting::Automatic
                && setting_from("ndi") == Setting::Ndi
                && setting_from("server") == Setting::Server,
            "the setting reads back, Automatic when unset"
        );
        assert!(
            setting_from(setting_text(Setting::Server)) == Setting::Server,
            "and round-trips"
        );

        let ndi = Situation {
            channel: 2,
            server: "Main".to_string(),
            config_read: true,
            ndi_declared: true,
            ndi_name: "Channel 2".to_string(),
            ndi_available: true,
            ndi_source: "PLAYOUT-1 (Channel 2)".to_string(),
            media_folder_set: true,
        };
        assert!(
            plan(Setting::Automatic, &ndi).route == Route::Ndi,
            "Automatic takes NDI when the channel has an output and it is found"
        );

        let mut no_ndi = ndi.clone();
        no_ndi.ndi_declared = false;
        no_ndi.ndi_source.clear();
        assert!(
            plan(Setting::Automatic, &no_ndi).route == Route::Server,
            "no NDI output in the config: the server still"
        );

        let mut remote = no_ndi.clone();
        remote.config_read = false;
        assert!(
            plan(Setting::Automatic, &remote).route == Route::Server,
            "a config that cannot be read counts as no NDI output"
        );

        let mut nothing = no_ndi.clone();
        nothing.media_folder_set = false;
        let none = plan(Setting::Automatic, &nothing);
        assert!(
            none.route == Route::None
                && none.why.contains("no NDI output")
                && none.why.contains("no media folder"),
            "neither: nothing, and both reasons said: {}",
            none.why
        );

        let mut safe = ndi.clone();
        safe.ndi_available = false;
        assert!(
            plan(Setting::Ndi, &safe).route == Route::None
                && plan(Setting::Ndi, &safe)
                    .why
                    .contains("NDI is not available"),
            "NDI only, with NDI off: nothing, and why"
        );
        assert!(
            plan(Setting::Automatic, &safe).route == Route::Server,
            "Automatic then uses the server still"
        );

        assert!(
            plan(Setting::Server, &ndi).route == Route::Server,
            "Server only uses the still even with NDI there"
        );
        assert!(
            plan(Setting::Server, &nothing).route == Route::None,
            "and does nothing without a media folder"
        );

        let sources = list(&[
            "PLAYOUT-1 (Channel 1)",
            "PLAYOUT-1 (channel 2)",
            "CAMERA-PC (Cam 1)",
        ]);
        assert!(
            find_source(&sources, "Channel 2") == "PLAYOUT-1 (channel 2)",
            "the source is found by its name in brackets, any case"
        );
        assert!(
            find_source(&sources, "Channel 3").is_empty(),
            "and not when it is not there"
        );
        assert!(
            find_source(&list(&["PLAYOUT-1 (CasparCG 1)", "CAMERA-PC (Cam 1)"]), "")
                == "PLAYOUT-1 (CasparCG 1)",
            "an unnamed output is used when it is the only CasparCG one"
        );
        assert!(
            find_source(
                &list(&["PLAYOUT-1 (CasparCG 1)", "PLAYOUT-2 (CasparCG)"]),
                ""
            )
            .is_empty(),
            "but not when there are two to choose from"
        );

        assert!(
            still_command(2, &still_name(42)) == "ADD 2 IMAGE casparcg-client-reference-42",
            "the server is asked for a still"
        );
    }
}

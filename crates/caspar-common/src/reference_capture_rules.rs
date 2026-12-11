//! `Common/ReferenceCaptureRules.h`: where "From Preview" takes an item's
//! reference picture from (build 298).
//!
//! Two ways to get a frame of a server's preview channel:
//!
//! - NDI: the frame of the channel's NDI output, read with this client's own
//!   NDI receiver - works for a server anywhere on the network, and needs the
//!   channel to have an NDI output in the server's casparcg.config;
//! - server: the server writes a still of the channel into its media folder
//!   (`ADD <channel> IMAGE`), which this client reads back - needs the server's
//!   media folder to be reachable from here.
//!
//! The setting is Automatic, NDI only or Server only. Automatic: NDI when the
//! server's config declares an NDI output on that channel, else the server
//! still when the media folder is set, else nothing - and say why.

use std::cmp::Ordering;

use qtcompat::string::trimmed;

/// Where reference stills are captured from, as set in the settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Setting {
    /// NDI when it can be used, the server otherwise.
    #[default]
    Automatic,
    /// Always from the channel's NDI output.
    Ndi,
    /// Always a still the server writes to its media folder.
    Server,
}

/// The setting stored as `text` (`ndi`, `server`, anything else is automatic).
pub fn setting_from(text: &str) -> Setting {
    match text {
        "ndi" => Setting::Ndi,
        "server" => Setting::Server,
        _ => Setting::Automatic,
    }
}

/// The text a setting is stored as.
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
    /// Channel on the server.
    pub channel: i32,
    /// Server name.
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

/// How a capture is made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Route {
    /// It cannot be made.
    #[default]
    None,
    /// From the channel's NDI output.
    Ndi,
    /// By the server, as a still in its media folder.
    Server,
}

/// How a capture will be made, or why it cannot.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plan {
    /// The route taken.
    pub route: Route,
    /// When `Route::None`: what is missing.
    pub why: String,
}

/// Why the NDI route cannot be used, or empty when it can.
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
            format!(
                "channel {}'s NDI output has no name, so its source cannot be told apart from others",
                s.channel
            )
        } else {
            format!("no NDI source called {} is on the network", s.ndi_name)
        };
    }
    String::new()
}

/// Why the server route cannot be used, or empty when it can.
pub fn server_problem(s: &Situation) -> String {
    if s.media_folder_set {
        String::new()
    } else {
        format!(
            "no media folder is set for {} (Settings > Servers), so a still it writes cannot be read back",
            s.server
        )
    }
}

/// The route for `setting` in situation `s`.
pub fn plan(setting: Setting, s: &Situation) -> Plan {
    let ndi = ndi_problem(s);
    let server = server_problem(s);
    let take = |route: Route| Plan {
        route,
        why: String::new(),
    };
    let refuse = |why: String| Plan {
        route: Route::None,
        why,
    };

    match setting {
        Setting::Ndi => {
            if ndi.is_empty() {
                take(Route::Ndi)
            } else {
                refuse(ndi)
            }
        }
        Setting::Server => {
            if server.is_empty() {
                take(Route::Server)
            } else {
                refuse(server)
            }
        }
        Setting::Automatic => {
            if ndi.is_empty() {
                take(Route::Ndi)
            } else if server.is_empty() {
                take(Route::Server)
            } else {
                refuse(format!("{ndi}, and {server}."))
            }
        }
    }
}

/// `\s` as Qt's regular expressions read it by default (no Unicode
/// properties): ASCII whitespace.
fn is_regex_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\x0B' | '\x0C' | '\r')
}

/// The text inside the last brackets, when they end the name:
/// `\(([^()]*)\)\s*$`.
fn bracketed(source: &str) -> Option<&str> {
    let body = source.trim_end_matches(is_regex_space).strip_suffix(')')?;
    let open = body.rfind(['(', ')'])?;
    if body.as_bytes()[open] != b'(' {
        return None;
    }
    Some(&body[open + 1..])
}

/// `^CasparCG( \d+)?$`
fn is_unnamed_output(inside: &str) -> bool {
    match inside.strip_prefix("CasparCG") {
        Some("") => true,
        Some(rest) => rest
            .strip_prefix(' ')
            .is_some_and(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())),
        None => false,
    }
}

/// The discovered source that is a channel's NDI output. NDI names a source
/// "MACHINE (name)"; the output's `<name>` is the part in brackets. An output
/// without a name is called `CasparCG` or `CasparCG <n>` by the server, which
/// is only used when exactly one such source is out there.
pub fn find_source(sources: &[String], ndi_name: &str) -> String {
    let mut unnamed: Vec<&String> = Vec::new();
    for source in sources {
        let inside = trimmed(bracketed(source).unwrap_or(source));
        if !ndi_name.is_empty()
            && qtcompat::compare_case_insensitive(inside, trimmed(ndi_name)) == Ordering::Equal
        {
            return source.clone();
        }
        if ndi_name.is_empty() && is_unnamed_output(inside) {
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
/// image consumer adds .png.
pub fn still_name(stamp: i64) -> String {
    format!("casparcg-client-reference-{stamp}")
}

/// The AMCP still command line.
pub fn still_command(channel: i32, name: &str) -> String {
    format!("ADD {channel} IMAGE {name}")
}

#[cfg(test)]
mod tests;

//! `Common/NdiInputRules.h`: the NDI Input item - what it sends the server,
//! and how the server's list of NDI sources is read.
//!
//! Measured against CasparCG Server 2.5 (build 321):
//!
//! ```text
//! PLAY 2-10 [NDI] "MACHINE (Source)"           plays the source
//! ... LOW_BANDWIDTH                            the source's low-bandwidth stream
//! NDI LIST                                     200 NDI LIST OK, then one line per
//!                                              source: 1 "MACHINE (Source)" 10.0.0.5:5961
//!                                              and an empty line to end it.
//! ```
//!
//! A source that does not exist is accepted (202) and stays black until it
//! appears, so the item cannot tell a typo from a source that is not up yet.

use qtcompat::string::trimmed;

use crate::tween_names::server_name;

/// AMCP strings are quoted; a quote or backslash inside the name is escaped.
pub fn quoted(source: &str) -> String {
    let escaped = source.replace('\\', "\\\\").replace('"', "\\\"");
    format!("\"{escaped}\"")
}

/// `verb` is PLAY or LOADBG. The transition words are the ones every other
/// item sends (`MIX 20 Linear RIGHT`); CUT with any duration is a plain cut.
#[allow(clippy::too_many_arguments)]
pub fn command(
    verb: &str,
    channel: i32,
    videolayer: i32,
    source: &str,
    transition: &str,
    duration: i32,
    tween: &str,
    direction: &str,
    low_bandwidth: bool,
) -> String {
    let mut text = format!(
        "{verb} {channel}-{videolayer} [NDI] {}",
        quoted(trimmed(source))
    );
    if !transition.is_empty() {
        text += &format!(
            " {transition} {duration} {} {direction}",
            server_name(tween)
        );
    }
    if low_bandwidth {
        text += " LOW_BANDWIDTH";
    }
    trimmed(&text).to_string()
}

/// The names out of an NDI LIST reply, in the server's order, without
/// duplicates. Lines that are not `<number> "<name>" <address>` are skipped,
/// so the status line, the empty end line and anything unexpected fall out.
pub fn parse_list(reply: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for line in reply.split('\n') {
        let line = trimmed(line);
        let (Some(open), Some(close)) = (line.find('"'), line.rfind('"')) else {
            continue;
        };
        if open == 0 || close <= open + 1 {
            continue;
        }
        if qtcompat::to_int(trimmed(&line[..open])).is_none() {
            continue;
        }
        let name = trimmed(&line[open + 1..close]);
        if !name.is_empty() && !names.iter().any(|n| n == name) {
            names.push(name.to_string());
        }
    }
    names
}

/// Whether a reply has come in whole: the status line and then the empty line
/// the server ends a list with. A failed list is one line.
pub fn reply_complete(reply: &str) -> bool {
    if reply.starts_with("501") || reply.starts_with("400") || reply.starts_with("404") {
        return reply.contains('\n');
    }
    reply.contains("\r\n\r\n") || reply.contains("\n\n")
}

#[cfg(test)]
mod tests;

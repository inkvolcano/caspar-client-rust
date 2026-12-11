//! `Common/PresenterOutputRules.h`: the presenter view on a channel (build
//! 308) - the live run sheet's presenter view played by the server's own HTML
//! producer, so a confidence monitor fed from a server output shows what is on
//! air, its countdown and what is next.
//!
//! The server fetches the page from this machine, so the address in the URL is
//! the one the server reaches the client on - the local end of the client's
//! own AMCP connection to that server.

use qtcompat::percent::to_percent_encoding_str as to_percent_encoding;
use qtcompat::string::trimmed;

/// The address as it goes in a URL: an IPv4 address seen through an IPv6
/// socket loses its `::ffff:` prefix, a scope id is dropped, IPv6 is
/// bracketed. Empty when there is no address the server could reach.
pub fn host_for_url(address: &str) -> String {
    let mut address = trimmed(address);
    if let Some(scope) = address.find('%') {
        address = &address[..scope];
    }
    if address.len() >= 7
        && address.is_char_boundary(7)
        && address[..7].eq_ignore_ascii_case("::ffff:")
        && address.matches('.').count() == 3
    {
        address = &address[7..];
    }
    if address.is_empty() || address == "0.0.0.0" || address == "::" {
        return String::new();
    }
    if address.contains(':') {
        return format!("[{address}]");
    }
    address.to_string()
}

/// The page the server plays: the presenter view, in its output form (no
/// links, nothing to tap). With a run sheet token set (build 314) the link
/// carries it.
pub fn page_url(client_address: &str, port: i32, token: &str) -> String {
    let host = host_for_url(client_address);
    if host.is_empty() || port <= 0 || port > 65535 {
        return String::new();
    }
    let mut url = format!("http://{host}:{port}/runsheet?view=presenter&output=1");
    let token = trimmed(token);
    if !token.is_empty() {
        url += "&token=";
        url += &to_percent_encoding(token);
    }
    url
}

/// Whether `channel` and `layer` are a place the presenter output can play on.
pub fn valid_place(channel: i32, layer: i32, channel_count: i32) -> bool {
    channel >= 1 && (channel_count <= 0 || channel <= channel_count) && (0..=9999).contains(&layer)
}

/// The AMCP play command line.
pub fn play_command(channel: i32, layer: i32, url: &str) -> String {
    format!("PLAY {channel}-{layer} [HTML] \"{url}\"")
}

/// The AMCP clear command line.
pub fn clear_command(channel: i32, layer: i32) -> String {
    format!("CLEAR {channel}-{layer}")
}

#[cfg(test)]
mod tests;

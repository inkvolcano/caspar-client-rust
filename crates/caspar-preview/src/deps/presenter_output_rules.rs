//! `Common/PresenterOutputRules.h`: the presenter view on a channel (build 308).
//!
//! Stands in for `caspar_common::presenter_output_rules` (wave-1 item 2).
//!
//! The server fetches the page from this machine, so the address in the URL is
//! the one the server reaches the client on - the local end of the client's
//! own AMCP connection to that server.

use crate::qt;

/// The address as it goes in a URL: an IPv4 address seen through an IPv6
/// socket loses its `::ffff:` prefix, a scope id is dropped, IPv6 is bracketed.
/// Empty when there is no address the server could reach.
pub fn host_for_url(address: &str) -> String {
    let mut address = address.trim();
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
    if !token.trim().is_empty() {
        url.push_str("&token=");
        url.push_str(&qt::percent_encode(token.trim()));
    }
    url
}

pub fn valid_place(channel: i32, layer: i32, channel_count: i32) -> bool {
    channel >= 1 && (channel_count <= 0 || channel <= channel_count) && (0..=9999).contains(&layer)
}

pub fn play_command(channel: i32, layer: i32, url: &str) -> String {
    format!("PLAY {channel}-{layer} [HTML] \"{url}\"")
}

pub fn clear_command(channel: i32, layer: i32) -> String {
    format!("CLEAR {channel}-{layer}")
}

#[cfg(test)]
mod tests {
    //! Ported from `tools/test-presenteroutput.cpp`.
    use super::*;

    #[test]
    fn presenter_view_on_a_channel() {
        assert_eq!(
            host_for_url("192.168.1.20"),
            "192.168.1.20",
            "an IPv4 address as it is"
        );
        assert_eq!(
            host_for_url("::ffff:192.168.1.20"),
            "192.168.1.20",
            "IPv4 seen through an IPv6 socket loses its prefix"
        );
        assert_eq!(
            host_for_url("fe80::1%12"),
            "[fe80::1]",
            "IPv6: scope dropped, bracketed"
        );
        assert_eq!(
            host_for_url("2001:db8::5"),
            "[2001:db8::5]",
            "IPv6 bracketed"
        );
        assert_eq!(
            host_for_url("127.0.0.1"),
            "127.0.0.1",
            "a server on this machine reaches it on loopback"
        );
        assert_eq!(host_for_url(""), "", "not connected: no address");
        assert_eq!(
            host_for_url("0.0.0.0"),
            "",
            "the any-address is not one the server can reach"
        );
        assert_eq!(host_for_url("::"), "", "nor is the IPv6 any-address");

        assert_eq!(
            page_url("192.168.1.20", 3000, ""),
            "http://192.168.1.20:3000/runsheet?view=presenter&output=1",
            "the page: presenter view, output form, on the run sheet's port"
        );
        assert_eq!(
            page_url("::ffff:10.0.0.4", 8080, ""),
            "http://10.0.0.4:8080/runsheet?view=presenter&output=1",
            "another port"
        );
        assert_eq!(
            page_url("fe80::1", 3000, ""),
            "http://[fe80::1]:3000/runsheet?view=presenter&output=1",
            "IPv6 in a URL"
        );
        assert_eq!(page_url("", 3000, ""), "", "no address: no page");
        assert_eq!(
            page_url("10.0.0.4", 3000, "abc 1&2"),
            "http://10.0.0.4:3000/runsheet?view=presenter&output=1&token=abc%201%262",
            "a run sheet token rides along, encoded"
        );
        assert_eq!(
            page_url("10.0.0.4", 3000, "  "),
            "http://10.0.0.4:3000/runsheet?view=presenter&output=1",
            "a blank token is no token"
        );
        assert_eq!(page_url("192.168.1.20", 0, ""), "", "no port: no page");
        assert_eq!(
            page_url("192.168.1.20", 70000, ""),
            "",
            "a port that cannot be: no page"
        );

        assert_eq!(
            play_command(
                3,
                999,
                "http://192.168.1.20:3000/runsheet?view=presenter&output=1"
            ),
            "PLAY 3-999 [HTML] \"http://192.168.1.20:3000/runsheet?view=presenter&output=1\"",
            "on: the HTML producer, the URL quoted"
        );
        assert_eq!(
            clear_command(3, 999),
            "CLEAR 3-999",
            "off: that layer cleared, nothing else"
        );

        assert!(valid_place(2, 999, 4), "channel 2 of 4, layer 999");
        assert!(!valid_place(5, 10, 4), "a channel the server does not have");
        assert!(!valid_place(0, 10, 4), "channel 0 is not a channel");
        assert!(!valid_place(1, 10000, 4), "a layer past 9999");
        assert!(
            valid_place(6, 10, 0),
            "channel count not known yet: any channel from 1"
        );
    }
}

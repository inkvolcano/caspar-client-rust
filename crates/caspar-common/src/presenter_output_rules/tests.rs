//! Ported from `tools/test-presenteroutput.cpp`, check for check, with its
//! wording: the address the server is given, and the commands that put the
//! page on and take it off.

use super::*;

#[test]
fn host_for_url_checks() {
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
}

#[test]
fn page_url_checks() {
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
}

#[test]
fn commands_and_places() {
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

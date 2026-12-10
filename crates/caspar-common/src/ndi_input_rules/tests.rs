//! Ported from `tools/test-ndiinput.cpp`, check for check, with its wording.
//! The command shapes were checked against a CasparCG 2.5 server in build 321
//! (INFO showed the source, MIX 50 and low_bandwidth as sent).

use super::*;

#[test]
fn commands() {
    assert_eq!(
        command(
            "PLAY",
            2,
            10,
            "STUDIO-PC (Camera 1)",
            "MIX",
            20,
            "Linear",
            "RIGHT",
            false
        ),
        "PLAY 2-10 [NDI] \"STUDIO-PC (Camera 1)\" MIX 20 Linear RIGHT",
        "play with a mix"
    );
    assert_eq!(
        command(
            "LOADBG",
            1,
            20,
            "STUDIO-PC (Camera 1)",
            "CUT",
            1,
            "Linear",
            "RIGHT",
            true
        ),
        "LOADBG 1-20 [NDI] \"STUDIO-PC (Camera 1)\" CUT 1 Linear RIGHT LOW_BANDWIDTH",
        "load, low bandwidth last"
    );
    assert_eq!(
        command("PLAY", 1, 10, "  PC (Cam)  ", "", 0, "", "", false),
        "PLAY 1-10 [NDI] \"PC (Cam)\"",
        "no transition: nothing after the name; spaces around the name dropped"
    );
    assert_eq!(
        command("PLAY", 1, 10, "PC (say \"hi\")", "", 0, "", "", false),
        "PLAY 1-10 [NDI] \"PC (say \\\"hi\\\")\"",
        "a quote inside the name is escaped"
    );
    assert_eq!(
        quoted("A\\B"),
        "\"A\\\\B\"",
        "a backslash inside the name is escaped"
    );
}

#[test]
fn list_reply() {
    // The reply exactly as the 2.5 server sent it.
    let reply = "200 NDI LIST OK\r\n\
                 1 \"DESKTOP-16SHA93 (GFX channel 1)\" 169.254.157.11:5961\r\n\
                 2 \"DESKTOP-16SHA93 (GFX channel 2)\" 169.254.157.11:5962\r\n\
                 3 \"DESKTOP-16SHA93 (Remote Connection 1)\" ndi-app:DESKTOP-16SHA93%20(Remote%20Connection%201)\r\n\
                 \r\n";
    let names = parse_list(reply);
    assert!(names.len() == 3, "three sources");
    assert_eq!(
        names[0], "DESKTOP-16SHA93 (GFX channel 1)",
        "first source, without number or address"
    );
    assert_eq!(
        names[2], "DESKTOP-16SHA93 (Remote Connection 1)",
        "an app source without an IP address"
    );
    assert!(reply_complete(reply), "a list ends with an empty line");
    assert!(
        !reply_complete("200 NDI LIST OK\r\n1 \"A (B)\" 1.2.3.4:5\r\n"),
        "not complete before the empty line"
    );
    assert!(
        reply_complete("501 NDI LIST FAILED\r\n"),
        "a refusal is one line"
    );
    assert!(
        parse_list("501 NDI LIST FAILED\r\n").is_empty(),
        "a refusal lists nothing"
    );
    assert!(
        parse_list("200 NDI LIST OK\r\n\r\n").is_empty(),
        "no sources on the network"
    );
    assert!(
        parse_list("200 NDI LIST OK\r\n1 \"A (B)\" x\r\n2 \"A (B)\" y\r\n\r\n").len() == 1,
        "a name listed twice is offered once"
    );
    assert!(
        parse_list("200 NDI LIST OK\r\nnoise \"A (B)\" x\r\n\r\n").is_empty(),
        "a line without a number is not a source"
    );
    assert!(
        parse_list("200 NDI LIST OK\r\n1 \"\" x\r\n\r\n").is_empty(),
        "an empty name is not a source"
    );
}

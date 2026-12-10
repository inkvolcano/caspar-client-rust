//! `Common/NdiInputRules.h`, the part the NDI source query reads replies with.
//!
//! Stands in for `caspar_common::ndi_input_rules` (wave-1 item 2). The command
//! builder in that header belongs to the NDI Input item and is not needed here.
//!
//! Measured against CasparCG Server 2.5 (build 321): `NDI LIST` answers
//! `200 NDI LIST OK`, then one line per source -
//! `1 "MACHINE (Source)" 10.0.0.5:5961` - and an empty line to end it.

/// The names out of an NDI LIST reply, in the server's order, without
/// duplicates. Lines that are not `<number> "<name>" <address>` are skipped, so
/// the status line, the empty end line and anything unexpected fall out.
pub fn parse_list(reply: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for line in reply.split('\n') {
        let line = line.trim();
        let (Some(open), Some(close)) = (line.find('"'), line.rfind('"')) else {
            continue;
        };
        if open == 0 || close <= open + 1 {
            continue;
        }
        if qtcompat::to_int(line[..open].trim()).is_none() {
            continue;
        }
        let name = line[open + 1..close].trim();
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
mod tests {
    //! The list-reading checks of `tools/test-ndiinput.cpp`.
    use super::*;

    #[test]
    fn the_servers_list_is_read() {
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
}

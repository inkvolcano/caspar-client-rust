//! `casparcg.config` as the config editor opens it: `server_config_xml::parse`
//! (on the `xml_stream` reader), `write`, and the path lookups.
//!
//! Besides "no panic": what `write` produces parses again, and writing that
//! gives the same text (the editor must not change a file further each time
//! it saves it).
#![no_main]

use caspar_common::server_config_xml::{self as config};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let text = String::from_utf8_lossy(data);
    let document = config::parse(&text);
    if !document.ok {
        return;
    }
    let root = document.root.clone();
    for path in [
        "paths/media-path",
        "channels/channel/video-mode",
        "amcp/media-server/port",
        "@name",
    ] {
        let _ = config::value(root.as_ref(), path);
        let _ = config::find(root.as_ref(), path);
    }

    let written = config::write(&document);
    let again = config::parse(&written);
    assert!(
        again.ok,
        "written config does not parse: {} (line {})\n{written}",
        again.error, again.error_line
    );
    let rewritten = config::write(&again);
    assert_eq!(written, rewritten, "write(parse(write(x))) != write(x)");
});

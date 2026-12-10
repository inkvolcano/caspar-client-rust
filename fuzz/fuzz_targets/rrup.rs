//! The repository (RRUP) socket: bytes in reads of any size ->
//! `RrupParser` -> `notification`.
//!
//! Besides "no panic": for valid UTF-8 the messages do not depend on how the
//! stream was cut. Invalid UTF-8 may: the port keeps Qt's streaming decoder,
//! which drops a byte after a sequence cut off at the end of a read.
#![no_main]

use caspar_repository::protocol::{notification, RrupParser};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Some((&chunk, rest)) = data.split_first() else {
        return;
    };
    let chunk = usize::from(chunk).max(1);

    let mut whole = RrupParser::new();
    let expected = whole.feed(rest);

    let mut parser = RrupParser::new();
    let mut messages = Vec::new();
    for piece in rest.chunks(chunk) {
        messages.extend(parser.feed(piece));
    }
    if std::str::from_utf8(rest).is_ok() {
        assert_eq!(messages, expected);
    }

    for message in &messages {
        let _ = notification(message);
    }
});

//! The repository (RRUP) socket: bytes in reads of any size ->
//! `RrupParser` -> `notification`.
//!
//! Besides "no panic": the messages do not depend on how the stream was cut.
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
    assert_eq!(messages, expected);

    for message in &messages {
        let _ = notification(message);
    }
});

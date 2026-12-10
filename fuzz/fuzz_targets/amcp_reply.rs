//! What a server (or anything that answers on port 5250) sends, end to end:
//! socket bytes in chunks -> `LineDecoder` -> `ReplyParser` -> `interpret`.
//!
//! The first byte picks the chunk size, so the fuzzer also explores UTF-8
//! sequences and `\r\n` split across reads.
#![no_main]

use caspar_amcp::notify::interpret;
use caspar_amcp::{LineDecoder, ReplyParser};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Some((&chunk, rest)) = data.split_first() else {
        return;
    };
    let chunk = usize::from(chunk).max(1);

    let mut lines = LineDecoder::new();
    let mut parser = ReplyParser::new();
    for piece in rest.chunks(chunk) {
        for line in lines.push(piece) {
            if let Some(reply) = parser.feed_line(&line) {
                assert!(!parser.is_mid_reply(), "every reply ends with a reset");
                let _ = interpret(&reply);
            }
        }
    }
});

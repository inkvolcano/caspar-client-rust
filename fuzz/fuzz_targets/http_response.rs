//! An HTTP response from a web device: `http::ResponseParser` fed in reads
//! of any size, then the body decoding (`decompress`, `body_text`).
//!
//! Besides "no panic": the head and body do not depend on how the stream was
//! cut.
#![no_main]

use caspar_web::http::{body_text, decompress, ResponseParser};
use libfuzzer_sys::fuzz_target;

fn run(data: &[u8], chunk: usize) -> (Result<(), String>, Option<String>, bool, Vec<u8>) {
    let mut parser = ResponseParser::new();
    let mut result = Ok(());
    for piece in data.chunks(chunk) {
        if let Err(error) = parser.feed(piece) {
            result = Err(format!("{error:?}"));
            break;
        }
    }
    if result.is_ok() {
        parser.finish_on_close();
    }
    let head = parser.head().map(|h| format!("{h:?}"));
    let done = parser.is_done();
    (result, head, done, parser.into_body())
}

fuzz_target!(|data: &[u8]| {
    let Some((&chunk, rest)) = data.split_first() else {
        return;
    };
    let chunk = usize::from(chunk).max(1);

    let whole = run(rest, rest.len().max(1));
    let pieces = run(rest, chunk);
    if whole.0.is_ok() && pieces.0.is_ok() {
        assert_eq!(whole, pieces, "result depends on how the stream was cut");
    }

    let mut parser = ResponseParser::new();
    if parser.feed(rest).is_ok() {
        parser.finish_on_close();
        let encoding = parser
            .head()
            .and_then(|h| h.header("content-encoding").map(str::to_owned))
            .unwrap_or_default();
        let body = parser.into_body();
        if let Some(decoded) = decompress(&encoding, &body) {
            let _ = body_text(&decoded);
        }
    }
    for encoding in ["gzip", "deflate"] {
        let _ = decompress(encoding, rest);
    }
});

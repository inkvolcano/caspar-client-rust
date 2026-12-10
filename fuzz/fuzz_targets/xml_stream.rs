//! `QXmlStreamReader` as `caspar_common`'s `xml_stream` ports it (the server
//! config editor reads `casparcg.config` with it), token by token.
//!
//! Besides "no panic" and "it ends": a document read without error has every
//! element closed, and an error's line lies inside the text.
#![no_main]

use caspar_common::fuzzing::xml_stream_tokens;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let text = String::from_utf8_lossy(data);
    let lines = text.matches(['\n', '\r']).count() + 1;
    match xml_stream_tokens(&text) {
        Ok(tokens) => {
            let mut depth = 0usize;
            for token in &tokens {
                if token.starts_with('<') {
                    depth += 1;
                } else if token == ">" {
                    depth = depth.checked_sub(1).expect("an end element with none open");
                }
            }
            assert_eq!(depth, 0, "document ended with elements open: {tokens:?}");
            assert!(
                tokens.iter().any(|t| t.starts_with('<')),
                "a document without a root element read as fine"
            );
        }
        Err((message, line)) => {
            assert!(!message.is_empty());
            assert!(
                line >= 1 && line <= lines,
                "error line {line} of {lines}: {message}"
            );
        }
    }
    // The same text twice reads the same.
    assert_eq!(xml_stream_tokens(&text), xml_stream_tokens(&text));
});

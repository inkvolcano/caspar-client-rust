//! A text frame on the OSC WebSocket: Qt's JSON reader
//! (`caspar_common::qt_json`) and `websocket::parse_text_message`.
#![no_main]

use caspar_common::qt_json;
use caspar_osc::websocket::parse_text_message;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = qt_json::parse_as_utf8(data);
    let text = String::from_utf8_lossy(data);
    if let Some(event) = parse_text_message(&text) {
        assert!(!event.path.is_empty());
        assert!(!event.arguments.is_empty());
    }
});

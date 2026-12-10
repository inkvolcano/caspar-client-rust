//! caspar-osc against the original, through the golden files that
//! oracle/osc/osc_oracle.cpp writes from oscpack, src/Osc/OscSender.cpp and
//! Qt 6's JSON parser. Inputs and goldens are in tests/data/; see
//! oracle/osc/build.sh to regenerate them.

use std::net::Ipv4Addr;

use caspar_osc::listener::listen_packet;
use caspar_osc::sender::encode;
use caspar_osc::websocket::parse_text_message;
use caspar_osc::OscValue;

fn lines(name: &str) -> Vec<String> {
    let path = format!("{}/tests/data/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{path}: {e}"))
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(str::to_owned)
        .collect()
}

fn unhex(text: &str) -> Vec<u8> {
    if text == "-" {
        return Vec::new();
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

fn hex(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        "-".to_owned()
    } else {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }
}

fn describe(value: &OscValue) -> String {
    match value {
        OscValue::Bool(b) => format!("b:{}", u8::from(*b)),
        OscValue::Int(i) => format!("i:{i}"),
        OscValue::LongLong(l) => format!("l:{l}"),
        OscValue::Float(f) => format!("f:{:08x}", f.to_bits()),
        OscValue::Double(d) => format!("d:{:016x}", d.to_bits()),
        OscValue::String(s) => format!("s:{}", hex(s.as_bytes())),
    }
}

fn describe_all(values: &[OscValue]) -> String {
    if values.is_empty() {
        "-".to_owned()
    } else {
        values.iter().map(describe).collect::<Vec<_>>().join(",")
    }
}

#[test]
fn every_datagram_parses_as_oscpack_parses_it() {
    let inputs = lines("packets.txt");
    let golden = lines("packets.golden");
    assert_eq!(inputs.len(), golden.len());
    let from = Ipv4Addr::new(10, 0, 0, 7);
    let mut hangs = 0;
    for (n, (input, expected)) in inputs.iter().zip(&golden).enumerate() {
        let packet = unhex(input);
        let (messages, result) = listen_packet(&packet, from);
        if expected == "HANG" {
            // Deliberate difference: oscpack spins for ever on a bundle element
            // size of 0xFFFFFFFC. Dropped here instead.
            assert_eq!(
                result.unwrap_err().0,
                "packet too short for bundle element",
                "packet {n}"
            );
            hangs += 1;
            continue;
        }
        let mut parts: Vec<String> = messages
            .iter()
            .map(|m| {
                format!(
                    "M {} {} {}",
                    hex(m.message.as_bytes()),
                    hex(m.event.path.as_bytes()),
                    describe_all(&m.event.arguments)
                )
            })
            .collect();
        parts.push(match result {
            Ok(()) => "OK".to_owned(),
            Err(e) => format!("E {e}"),
        });
        assert_eq!(&parts.join(" ; "), expected, "packet {n}: {input}");
    }
    assert!(hangs > 0, "the corpus covers the oscpack hang");
}

#[test]
fn every_send_is_the_datagram_oscsender_sent() {
    let inputs = lines("sends.txt");
    let golden = lines("sends.golden");
    assert_eq!(inputs.len(), golden.len());
    for (n, (input, expected)) in inputs.iter().zip(&golden).enumerate() {
        let fields: Vec<&str> = input.split(' ').collect();
        let use_bundle = fields[0] == "1";
        let path = String::from_utf8(unhex(fields[2])).unwrap();
        let text = String::from_utf8(unhex(fields[3])).unwrap();
        // The oracle builds the QVariant the same way: QString::toDouble etc.
        let value = match fields[1] {
            "b" => OscValue::Bool(text == "1"),
            "d" => OscValue::Double(text.parse().unwrap()),
            "f" => OscValue::Float(text.parse().unwrap()),
            "i" => OscValue::Int(text.parse().unwrap()),
            "s" => OscValue::String(text),
            "l" => OscValue::LongLong(text.parse().unwrap()),
            other => panic!("unknown type {other}"),
        };
        let actual = match encode(&path, &value, use_bundle) {
            Ok(bytes) => format!("SENT {}", hex(&bytes)),
            // Deliberate difference: the original's uncaught exception is an
            // error here, at the same sizes.
            Err(e) => format!("THROW {e}"),
        };
        assert_eq!(&actual, expected, "send {n}: {input}");
    }
}

#[test]
fn every_websocket_frame_is_read_as_qt_reads_it() {
    let inputs = lines("websocket.txt");
    let golden = lines("websocket.golden");
    assert_eq!(inputs.len(), golden.len());
    for (n, (input, expected)) in inputs.iter().zip(&golden).enumerate() {
        // The oracle made its QString with QString::fromUtf8, which drops one
        // leading BOM, as the WebSocket decoder does; parse_text_message
        // drops it itself.
        let bytes = unhex(input);
        let text = std::str::from_utf8(&bytes).unwrap();
        let actual = match parse_text_message(text) {
            Some(event) => format!(
                "D {} {}",
                hex(event.path.as_bytes()),
                describe_all(&event.arguments)
            ),
            None => "NONE".to_owned(),
        };
        assert_eq!(&actual, expected, "frame {n}: {text:?}");
    }
}

//! Receiving OSC: a port of oscpack's `ReceivedPacket`, `ReceivedBundle`,
//! `ReceivedMessage` and `OscPacketListener::ProcessPacket`.
//!
//! oscpack (CasparCG/oscpack at the commit the client pins) is the reference,
//! not the OSC 1.0 specification, where the two disagree: a datagram the client
//! accepted is accepted here and one it dropped is dropped, with oscpack's own
//! reason. `tests/oracle.rs` holds this to ~1,600 datagrams run through oscpack.
//!
//! The parse is streaming, as oscpack's is: a bundle is checked as a whole,
//! then its elements are parsed and handed over one at a time, so a bad element
//! halfway through a bundle stops the bundle after the messages before it were
//! already delivered.

use std::fmt;

/// Why a datagram was dropped. The text is oscpack's exception message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MalformedPacket(pub &'static str);

impl fmt::Display for MalformedPacket {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for MalformedPacket {}

/// One message argument, by OSC type tag.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Argument<'a> {
    /// `T`
    True,
    /// `F`
    False,
    /// `N`
    Nil,
    /// `I`
    Infinitum,
    /// `i`
    Int32(i32),
    /// `f`
    Float(f32),
    /// `c`, sent as an int32; oscpack keeps the low byte.
    Char(u8),
    /// `r`
    RgbaColor(u32),
    /// `m`
    MidiMessage(u32),
    /// `h`
    Int64(i64),
    /// `t`
    TimeTag(u64),
    /// `d`
    Double(f64),
    /// `s`: the bytes up to the first NUL, as oscpack's `AsString()` gives them.
    String(&'a [u8]),
    /// `S`
    Symbol(&'a [u8]),
    /// `b`. `None` when the declared size runs past the end of the message:
    /// oscpack builds the exception for that but never throws it, so the
    /// message is accepted (see [`parse_message`]).
    Blob(Option<&'a [u8]>),
    /// `[`
    ArrayBegin,
    /// `]`
    ArrayEnd,
}

/// A parsed message: its address pattern (bytes up to the first NUL) and its
/// arguments in type tag order, array markers included.
#[derive(Debug, Clone, PartialEq)]
pub struct ReceivedMessage<'a> {
    /// The OSC address pattern, such as `/channel/1/stage/layer/10`.
    pub address_pattern: &'a [u8],
    /// Arguments.
    pub arguments: Vec<Argument<'a>>,
}

fn round_up4(x: u32) -> u32 {
    x.wrapping_add(3) & !3
}

fn u32_at(data: &[u8], at: usize) -> u32 {
    u32::from_be_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]])
}

fn u64_at(data: &[u8], at: usize) -> u64 {
    (u64::from(u32_at(data, at)) << 32) | u64::from(u32_at(data, at + 4))
}

/// oscpack's bounded `FindStr4End(p, end)`: the first four byte boundary after
/// the string at `p`, or `None` when it is not terminated before `end`.
///
/// Only the last byte of each four byte group is tested for NUL, exactly as
/// oscpack does, so `"a\0bc" "\0\0\0\0"` is one string slot of eight bytes. A
/// first byte of NUL is SuperCollider's integer address and is four bytes.
fn find_str4_end(data: &[u8], p: usize, end: usize) -> Option<usize> {
    if p >= end {
        return None;
    }
    if data[p] == 0 {
        return Some(p + 4);
    }
    let last = end - 1;
    let mut q = p + 3;
    while q < last && data[q] != 0 {
        q += 4;
    }
    // `end - p` is a multiple of four wherever this is called, so q lands on
    // `last` at the latest.
    if data[q] != 0 {
        None
    } else {
        Some(q + 1)
    }
}

fn c_string(data: &[u8]) -> &[u8] {
    match data.iter().position(|&b| b == 0) {
        Some(nul) => &data[..nul],
        None => data,
    }
}

/// Parses a whole datagram, calling `on_message` for each message in order,
/// as `OscPacketListener::ProcessPacket` does.
///
/// The receive loop never calls this for an empty datagram (oscpack's
/// `size > 0` check); [`crate::listener`] keeps that.
pub fn process_packet<'a>(
    data: &'a [u8],
    on_message: &mut dyn FnMut(ReceivedMessage<'a>),
) -> Result<(), MalformedPacket> {
    // ReceivedPacket::ValidateSize
    if data.len() > 0x7FFF_FFFF {
        return Err(MalformedPacket("invalid packet size"));
    }
    if data.is_empty() {
        return Err(MalformedPacket("zero length elements not permitted"));
    }
    if !data.len().is_multiple_of(4) {
        return Err(MalformedPacket("element size must be multiple of four"));
    }
    if data[0] == b'#' {
        process_bundle(data, on_message)
    } else {
        on_message(parse_message(data)?);
        Ok(())
    }
}

/// `ReceivedBundle::Init` followed by `OscPacketListener::ProcessBundle`.
fn process_bundle<'a>(
    bundle: &'a [u8],
    on_message: &mut dyn FnMut(ReceivedMessage<'a>),
) -> Result<(), MalformedPacket> {
    let elements = bundle_elements(bundle)?;
    // The time tag is ignored, as the original ignores it.
    for element in elements {
        if !element.is_empty() && element[0] == b'#' {
            process_bundle(element, on_message)?;
        } else {
            on_message(parse_message(element)?);
        }
    }
    Ok(())
}

/// `ReceivedBundle::Init`: validates the whole bundle and returns its elements.
fn bundle_elements(bundle: &[u8]) -> Result<Vec<&[u8]>, MalformedPacket> {
    let size = bundle.len();
    if size > 0x7FFF_FFFF {
        return Err(MalformedPacket("invalid bundle size"));
    }
    if size < 16 {
        return Err(MalformedPacket("packet too short for bundle"));
    }
    if !size.is_multiple_of(4) {
        return Err(MalformedPacket("bundle size must be multiple of four"));
    }
    if &bundle[..8] != b"#bundle\0" {
        return Err(MalformedPacket("bad bundle address pattern"));
    }

    let mut elements = Vec::new();
    let mut p = 16usize;
    while p < size {
        if p + 4 > size {
            return Err(MalformedPacket("packet too short for elementSize"));
        }
        let element_size = u32_at(bundle, p);
        if element_size & 3 != 0 {
            return Err(MalformedPacket(
                "bundle element size must be multiple of four",
            ));
        }
        // Deliberate difference: oscpack computes `p += 4 + elementSize` in 32
        // bits, so a size of 0xFFFFFFFC adds nothing and the receive thread
        // spins on the same element for ever (all OSC input stops, one core
        // at 100%). The oracle records that input as HANG. Here it is dropped
        // with the error oscpack gives for any other size past the end.
        let next = p as u64 + 4 + u64::from(element_size);
        if next > size as u64 {
            return Err(MalformedPacket("packet too short for bundle element"));
        }
        elements.push(&bundle[p + 4..next as usize]);
        p = next as usize;
    }
    // `p != end` cannot happen: every step is a multiple of four.
    Ok(elements)
}

/// `ReceivedMessage::Init` plus the argument walk `ProcessMessage` does.
pub fn parse_message(message: &[u8]) -> Result<ReceivedMessage<'_>, MalformedPacket> {
    let size = message.len();
    if size > 0x7FFF_FFFF {
        return Err(MalformedPacket("invalid message size"));
    }
    if size == 0 {
        return Err(MalformedPacket("zero length messages not permitted"));
    }
    if !size.is_multiple_of(4) {
        return Err(MalformedPacket("message size must be multiple of four"));
    }
    let end = size;
    let address_pattern = c_string(message);

    let type_tags_begin =
        find_str4_end(message, 0, end).ok_or(MalformedPacket("unterminated address pattern"))?;

    if type_tags_begin == end {
        // Only an address pattern: no type tags, no arguments.
        return Ok(ReceivedMessage {
            address_pattern,
            arguments: Vec::new(),
        });
    }
    if message[type_tags_begin] != b',' {
        return Err(MalformedPacket("type tags not present"));
    }
    if message[type_tags_begin + 1] == 0 {
        return Ok(ReceivedMessage {
            address_pattern,
            arguments: Vec::new(),
        });
    }

    let arguments_begin = find_str4_end(message, type_tags_begin, end).ok_or(MalformedPacket(
        "type tags were not terminated before end of message",
    ))?;
    let tags = c_string(&message[type_tags_begin + 1..]);

    // Pass one, ReceivedMessage::Init: every tag known, every argument inside
    // the message. `argument` may pass `end` after a blob (see below), so it
    // is 64-bit and compared, never indexed, until pass two.
    let mut argument = arguments_begin as u64;
    let end64 = end as u64;
    let mut array_level: i64 = 0;
    for &tag in tags {
        match tag {
            b'T' | b'F' | b'N' | b'I' => {}
            b'[' => array_level += 1,
            b']' => array_level -= 1,
            b'i' | b'f' | b'c' | b'r' | b'm' => {
                if argument == end64 || argument + 4 > end64 {
                    return Err(MalformedPacket("arguments exceed message size"));
                }
                argument += 4;
            }
            b'h' | b't' | b'd' => {
                if argument == end64 || argument + 8 > end64 {
                    return Err(MalformedPacket("arguments exceed message size"));
                }
                argument += 8;
            }
            b's' | b'S' => {
                if argument == end64 {
                    return Err(MalformedPacket("arguments exceed message size"));
                }
                let next = if argument < end64 {
                    find_str4_end(message, argument as usize, end)
                } else {
                    None
                };
                argument = next.ok_or(MalformedPacket("unterminated string argument"))? as u64;
            }
            b'b' => {
                // oscpack constructs MalformedMessageException("arguments exceed
                // message size") twice here and throws neither. Kept: a message
                // whose blob runs past the end is accepted. Only zero-length tags
                // can follow it; any argument with data fails the checks above,
                // since `argument` is now past `end`.
                let blob_size = if argument + 4 <= end64 {
                    u32_at(message, argument as usize)
                } else {
                    // oscpack reads past the buffer here: a few bytes when the
                    // size field is at `end`, up to 4 GB when an earlier blob
                    // ran past it, which crashes the C++ client (known issue
                    // 49). Whatever it reads, `argument` ends up past `end`,
                    // which is all that matters.
                    0
                };
                argument = argument + 4 + u64::from(round_up4(blob_size));
            }
            _ => return Err(MalformedPacket("unknown type tag")),
        }
    }
    if array_level != 0 {
        return Err(MalformedPacket(
            "array was not terminated before end of message (expected ']' end of array tag)",
        ));
    }

    // Pass two, the ReceivedMessageArgumentIterator walk.
    let mut arguments = Vec::with_capacity(tags.len());
    let mut at = arguments_begin;
    for &tag in tags {
        let value = match tag {
            b'T' => Argument::True,
            b'F' => Argument::False,
            b'N' => Argument::Nil,
            b'I' => Argument::Infinitum,
            b'[' => Argument::ArrayBegin,
            b']' => Argument::ArrayEnd,
            b'i' => Argument::Int32(u32_at(message, at) as i32),
            b'f' => Argument::Float(f32::from_bits(u32_at(message, at))),
            b'c' => Argument::Char(u32_at(message, at) as u8),
            b'r' => Argument::RgbaColor(u32_at(message, at)),
            b'm' => Argument::MidiMessage(u32_at(message, at)),
            b'h' => Argument::Int64(u64_at(message, at) as i64),
            b't' => Argument::TimeTag(u64_at(message, at)),
            b'd' => Argument::Double(f64::from_bits(u64_at(message, at))),
            b's' => Argument::String(c_string(&message[at..])),
            b'S' => Argument::Symbol(c_string(&message[at..])),
            b'b' => {
                let declared = if at + 4 <= end {
                    Some(u32_at(message, at) as usize)
                } else {
                    None
                };
                match declared {
                    Some(n) if at + 4 + n <= end => {
                        Argument::Blob(Some(&message[at + 4..at + 4 + n]))
                    }
                    _ => Argument::Blob(None),
                }
            }
            _ => unreachable!("rejected in pass one"),
        };
        at = match tag {
            b'i' | b'f' | b'c' | b'r' | b'm' => at + 4,
            b'h' | b't' | b'd' => at + 8,
            b's' | b'S' => find_str4_end(message, at, end).unwrap_or(end),
            b'b' => {
                if at + 4 <= end {
                    let n = round_up4(u32_at(message, at)) as usize;
                    (at + 4).saturating_add(n).min(end)
                } else {
                    end
                }
            }
            _ => at,
        };
        arguments.push(value);
    }

    Ok(ReceivedMessage {
        address_pattern,
        arguments,
    })
}

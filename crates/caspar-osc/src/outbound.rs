//! Sending OSC: a port of oscpack's `OutboundPacketStream`.
//!
//! The stream writes into a buffer of fixed capacity and refuses anything that
//! would not fit, with the same arithmetic as oscpack, so the client's 256 byte
//! sender refuses exactly the messages the original refused.

use std::fmt;

/// oscpack's stream exceptions, with their messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamError {
    /// The packet does not fit the buffer.
    OutOfBufferMemory,
    /// A bundle was closed when none was open.
    BundleNotInProgress,
    /// A bundle or message was opened or closed while a message was open.
    MessageInProgress,
    /// A message was closed when none was open.
    MessageNotInProgress,
}

impl fmt::Display for StreamError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            StreamError::OutOfBufferMemory => "out of buffer memory",
            StreamError::BundleNotInProgress => "call to EndBundle when bundle is not in progress",
            StreamError::MessageInProgress => {
                "opening or closing bundle or message while message is in progress"
            }
            StreamError::MessageNotInProgress => {
                "call to EndMessage when message is not in progress"
            }
        })
    }
}

impl std::error::Error for StreamError {}

/// The time tag `osc::BeginBundleImmediate` uses.
pub const IMMEDIATE: u64 = 1;

fn round_up4(x: usize) -> usize {
    (x + 3) & !3
}

/// Builds one OSC packet (a message, or a bundle of them) in a buffer of
/// fixed capacity.
#[derive(Debug, Clone)]
pub struct OutboundPacketStream {
    data: Vec<u8>,
    /// Type tags of the message in progress, in order. oscpack keeps them at
    /// the far end of the buffer, growing down; only their count matters for
    /// the space checks.
    type_tags: Vec<u8>,
    message_cursor: usize,
    argument_current: usize,
    /// Open elements, innermost last. The outermost element has no size slot
    /// and is recorded as `None` (oscpack's `elementSizePtr_ == data_`).
    element_size_slots: Vec<Option<usize>>,
    message_in_progress: bool,
}

impl OutboundPacketStream {
    /// Creates an `OutboundPacketStream` from the given parts.
    pub fn new(capacity: usize) -> Self {
        Self {
            data: vec![0; capacity],
            type_tags: Vec::new(),
            message_cursor: 0,
            argument_current: 0,
            element_size_slots: Vec::new(),
            message_in_progress: false,
        }
    }

    /// The capacity.
    pub fn capacity(&self) -> usize {
        self.data.len()
    }

    /// Bytes written so far, counting the type tag string of a message in
    /// progress.
    pub fn size(&self) -> usize {
        let mut result = self.argument_current;
        if self.message_in_progress {
            result += round_up4(self.type_tags.len() + 2);
        }
        result
    }

    /// The packet. Only complete once no bundle or message is in progress.
    pub fn data(&self) -> &[u8] {
        &self.data[..self.size()]
    }

    /// Whether it is ready.
    pub fn is_ready(&self) -> bool {
        !self.message_in_progress && !self.is_bundle_in_progress()
    }

    /// Whether it is bundle in progress.
    pub fn is_bundle_in_progress(&self) -> bool {
        !self.element_size_slots.is_empty()
    }

    fn element_size_slot_required(&self) -> usize {
        if self.element_size_slots.is_empty() {
            0
        } else {
            4
        }
    }

    fn begin_element(&mut self, begin: usize) -> usize {
        if self.element_size_slots.is_empty() {
            self.element_size_slots.push(None);
            begin
        } else {
            self.element_size_slots.push(Some(begin));
            begin + 4
        }
    }

    fn end_element(&mut self, end: usize) {
        if let Some(Some(slot)) = self.element_size_slots.pop() {
            let size = (end - slot - 4) as u32;
            self.data[slot..slot + 4].copy_from_slice(&size.to_be_bytes());
        }
    }

    fn check_argument_space(&self, argument_length: usize) -> Result<(), StreamError> {
        // plus three for the new tag, the comma and the terminating NUL
        let required =
            self.argument_current + argument_length + round_up4(self.type_tags.len() + 3);
        if required > self.capacity() {
            Err(StreamError::OutOfBufferMemory)
        } else {
            Ok(())
        }
    }

    /// `stream << osc::BeginBundle(timeTag)`.
    pub fn begin_bundle(&mut self, time_tag: u64) -> Result<(), StreamError> {
        if self.message_in_progress {
            return Err(StreamError::MessageInProgress);
        }
        if self.size() + self.element_size_slot_required() + 16 > self.capacity() {
            return Err(StreamError::OutOfBufferMemory);
        }
        let at = self.begin_element(self.message_cursor);
        self.data[at..at + 8].copy_from_slice(b"#bundle\0");
        self.data[at + 8..at + 16].copy_from_slice(&time_tag.to_be_bytes());
        self.message_cursor = at + 16;
        self.argument_current = self.message_cursor;
        Ok(())
    }

    /// `stream << osc::EndBundle`.
    pub fn end_bundle(&mut self) -> Result<(), StreamError> {
        if !self.is_bundle_in_progress() {
            return Err(StreamError::BundleNotInProgress);
        }
        if self.message_in_progress {
            return Err(StreamError::MessageInProgress);
        }
        self.end_element(self.message_cursor);
        Ok(())
    }

    /// `stream << osc::BeginMessage(addressPattern)`. The pattern is used up
    /// to its first NUL, as the C string it was.
    pub fn begin_message(&mut self, address_pattern: &[u8]) -> Result<(), StreamError> {
        if self.message_in_progress {
            return Err(StreamError::MessageInProgress);
        }
        let address = c_string(address_pattern);
        // plus four for at least four bytes of type tag
        let required =
            self.size() + self.element_size_slot_required() + round_up4(address.len() + 1) + 4;
        if required > self.capacity() {
            return Err(StreamError::OutOfBufferMemory);
        }
        let at = self.begin_element(self.message_cursor);
        let padded = round_up4(address.len() + 1);
        self.data[at..at + address.len()].copy_from_slice(address);
        self.data[at + address.len()..at + padded].fill(0);
        self.message_cursor = at + padded;
        self.argument_current = self.message_cursor;
        self.type_tags.clear();
        self.message_in_progress = true;
        Ok(())
    }

    /// `stream << osc::EndMessage`.
    pub fn end_message(&mut self) -> Result<(), StreamError> {
        if !self.message_in_progress {
            return Err(StreamError::MessageNotInProgress);
        }
        let cursor = self.message_cursor;
        if self.type_tags.is_empty() {
            self.data[cursor..cursor + 4].copy_from_slice(b",\0\0\0");
            self.message_cursor += 4;
        } else {
            let count = self.type_tags.len();
            let slot = round_up4(count + 2);
            let arguments = self.argument_current - cursor;
            self.data
                .copy_within(cursor..cursor + arguments, cursor + slot);
            self.data[cursor] = b',';
            self.data[cursor + 1..cursor + 1 + count].copy_from_slice(&self.type_tags);
            self.data[cursor + 1 + count..cursor + slot].fill(0);
            self.type_tags.clear();
            self.message_cursor += slot + arguments;
        }
        self.argument_current = self.message_cursor;
        self.end_element(self.message_cursor);
        self.message_in_progress = false;
        Ok(())
    }

    fn push_fixed(&mut self, tag: u8, bytes: &[u8]) -> Result<(), StreamError> {
        self.check_argument_space(bytes.len())?;
        self.type_tags.push(tag);
        let at = self.argument_current;
        self.data[at..at + bytes.len()].copy_from_slice(bytes);
        self.argument_current += bytes.len();
        Ok(())
    }

    fn push_string(&mut self, tag: u8, text: &[u8]) -> Result<(), StreamError> {
        let text = c_string(text);
        let padded = round_up4(text.len() + 1);
        self.check_argument_space(padded)?;
        self.type_tags.push(tag);
        let at = self.argument_current;
        self.data[at..at + text.len()].copy_from_slice(text);
        self.data[at + text.len()..at + padded].fill(0);
        self.argument_current += padded;
        Ok(())
    }

    /// `T` or `F`.
    pub fn bool(&mut self, value: bool) -> Result<(), StreamError> {
        self.push_fixed(if value { b'T' } else { b'F' }, &[])
    }

    /// The nil.
    pub fn nil(&mut self) -> Result<(), StreamError> {
        self.push_fixed(b'N', &[])
    }

    /// The infinitum.
    pub fn infinitum(&mut self) -> Result<(), StreamError> {
        self.push_fixed(b'I', &[])
    }

    /// Adds an int32 argument (OSC type `i`) to the open message.
    pub fn int32(&mut self, value: i32) -> Result<(), StreamError> {
        self.push_fixed(b'i', &value.to_be_bytes())
    }

    /// Adds a float32 argument (OSC type `f`) to the open message.
    pub fn float(&mut self, value: f32) -> Result<(), StreamError> {
        self.push_fixed(b'f', &value.to_bits().to_be_bytes())
    }

    /// `c`: oscpack sends a `char` as a sign-extended int32.
    pub fn char(&mut self, value: i8) -> Result<(), StreamError> {
        self.push_fixed(b'c', &i32::from(value).to_be_bytes())
    }

    /// Adds an RGBA colour argument (OSC type `r`) to the open message.
    pub fn rgba_color(&mut self, value: u32) -> Result<(), StreamError> {
        self.push_fixed(b'r', &value.to_be_bytes())
    }

    /// Adds a MIDI message argument (OSC type `m`) to the open message.
    pub fn midi_message(&mut self, value: u32) -> Result<(), StreamError> {
        self.push_fixed(b'm', &value.to_be_bytes())
    }

    /// Adds an int64 argument (OSC type `h`) to the open message.
    pub fn int64(&mut self, value: i64) -> Result<(), StreamError> {
        self.push_fixed(b'h', &value.to_be_bytes())
    }

    /// Adds a time tag argument (OSC type `t`) to the open message.
    pub fn time_tag(&mut self, value: u64) -> Result<(), StreamError> {
        self.push_fixed(b't', &value.to_be_bytes())
    }

    /// Adds a float64 argument (OSC type `d`) to the open message.
    pub fn double(&mut self, value: f64) -> Result<(), StreamError> {
        self.push_fixed(b'd', &value.to_bits().to_be_bytes())
    }

    /// `s`, up to the first NUL.
    pub fn string(&mut self, value: &[u8]) -> Result<(), StreamError> {
        self.push_string(b's', value)
    }

    /// `S`, up to the first NUL.
    pub fn symbol(&mut self, value: &[u8]) -> Result<(), StreamError> {
        self.push_string(b'S', value)
    }

    /// Adds a blob argument (OSC type `b`) to the open message.
    pub fn blob(&mut self, value: &[u8]) -> Result<(), StreamError> {
        let padded = round_up4(value.len());
        self.check_argument_space(4 + padded)?;
        self.type_tags.push(b'b');
        let at = self.argument_current;
        self.data[at..at + 4].copy_from_slice(&(value.len() as u32).to_be_bytes());
        self.data[at + 4..at + 4 + value.len()].copy_from_slice(value);
        self.data[at + 4 + value.len()..at + 4 + padded].fill(0);
        self.argument_current += 4 + padded;
        Ok(())
    }

    /// The array begin.
    pub fn array_begin(&mut self) -> Result<(), StreamError> {
        self.push_fixed(b'[', &[])
    }

    /// The array end.
    pub fn array_end(&mut self) -> Result<(), StreamError> {
        self.push_fixed(b']', &[])
    }
}

fn c_string(data: &[u8]) -> &[u8] {
    match data.iter().position(|&b| b == 0) {
        Some(nul) => &data[..nul],
        None => data,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::packet::{parse_message, Argument};

    #[test]
    fn a_message_round_trips_through_the_parser() {
        let mut stream = OutboundPacketStream::new(1024);
        stream.begin_message(b"/round/trip").unwrap();
        stream.int32(-3).unwrap();
        stream.string(b"hello").unwrap();
        stream.blob(b"\x01\x02\x03").unwrap();
        stream.array_begin().unwrap();
        stream.double(0.25).unwrap();
        stream.array_end().unwrap();
        stream.bool(true).unwrap();
        stream.int64(1 << 40).unwrap();
        stream.end_message().unwrap();
        assert!(stream.is_ready());

        let message = parse_message(stream.data()).unwrap();
        assert_eq!(message.address_pattern, b"/round/trip");
        assert_eq!(
            message.arguments,
            vec![
                Argument::Int32(-3),
                Argument::String(b"hello"),
                Argument::Blob(Some(b"\x01\x02\x03")),
                Argument::ArrayBegin,
                Argument::Double(0.25),
                Argument::ArrayEnd,
                Argument::True,
                Argument::Int64(1 << 40),
            ]
        );
    }

    #[test]
    fn nested_bundles_carry_element_sizes() {
        let mut stream = OutboundPacketStream::new(1024);
        stream.begin_bundle(IMMEDIATE).unwrap();
        stream.begin_message(b"/a").unwrap();
        stream.end_message().unwrap();
        stream.begin_bundle(7).unwrap();
        stream.begin_message(b"/b").unwrap();
        stream.int32(1).unwrap();
        stream.end_message().unwrap();
        stream.end_bundle().unwrap();
        stream.end_bundle().unwrap();
        assert!(stream.is_ready());

        let mut seen = Vec::new();
        crate::packet::process_packet(stream.data(), &mut |m| {
            seen.push(m.address_pattern.to_vec())
        })
        .unwrap();
        assert_eq!(seen, vec![b"/a".to_vec(), b"/b".to_vec()]);
    }

    #[test]
    fn misuse_is_refused_as_oscpack_refuses_it() {
        let mut stream = OutboundPacketStream::new(64);
        assert_eq!(stream.end_message(), Err(StreamError::MessageNotInProgress));
        assert_eq!(stream.end_bundle(), Err(StreamError::BundleNotInProgress));
        stream.begin_message(b"/a").unwrap();
        assert_eq!(
            stream.begin_bundle(IMMEDIATE),
            Err(StreamError::MessageInProgress)
        );
        assert_eq!(
            stream.begin_message(b"/b"),
            Err(StreamError::MessageInProgress)
        );
        assert_eq!(stream.blob(&[0; 64]), Err(StreamError::OutOfBufferMemory));
    }
}
